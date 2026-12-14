//! The quality setting and its per-add override
//! (docs/specs/youtube-quality.md, AC-01 to AC-03, AC-06 to AC-08, and the
//! server side of AC-13).

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use krake_core::config::{Config, MediaQuality};
use krake_core::protocol::{
    MediaOptions, Protocol, ResolveError, ResolvedDownload, ResolvedPackage, UrlResolver,
};

/// Claims `https://example.com/v/...`, records the media options of every resolve
/// and names the stream after them (so every add queues a new download).
/// `https://example.com/v/album` stands for two items it claims and resolves again.
#[derive(Default)]
struct Recorder {
    seen: Mutex<Vec<(String, MediaOptions)>>,
    /// Set by tests that change the global setting in the middle of an add:
    /// resolving `.../flip` switches it to Best.
    coordinator: Mutex<Option<Arc<krake_core::coordinator::Coordinator>>>,
}

fn entry(url: String) -> ResolvedDownload {
    ResolvedDownload {
        url,
        filename: Some("f.bin".into()),
        filesize: None,
        protocol: Protocol::Http,
        headers: Default::default(),
    }
}

#[async_trait::async_trait]
impl UrlResolver for Recorder {
    async fn resolve(&self, url: &str) -> Result<Option<ResolvedPackage>, ResolveError> {
        self.resolve_with(url, &MediaOptions::default()).await
    }

    async fn resolve_with(
        &self,
        url: &str,
        options: &MediaOptions,
    ) -> Result<Option<ResolvedPackage>, ResolveError> {
        if !url.starts_with("https://example.com/v/") {
            return Ok(None);
        }
        if url.ends_with("/fail") {
            return Err(ResolveError {
                resolver: "Rec".into(),
                message: "no format with sound".into(),
            });
        }
        if url.ends_with("/flip") {
            let coordinator = self.coordinator.lock().unwrap().clone().unwrap();
            let mut changed = coordinator.config().await;
            changed.media.quality = MediaQuality::Best;
            coordinator.update_config(changed).await;
        }
        let n = {
            let mut seen = self.seen.lock().unwrap();
            seen.push((url.to_string(), *options));
            seen.len()
        };
        let downloads = if url == "https://example.com/v/album" {
            vec![
                entry("https://example.com/v/item/1".into()),
                entry("https://example.com/v/item/2".into()),
            ]
        } else {
            vec![entry(format!("https://cdn.test/{n}"))]
        };
        Ok(Some(ResolvedPackage {
            resolver: "rec".into(),
            name: "x".into(),
            downloads,
        }))
    }

    async fn claimant(&self, url: &str) -> Option<String> {
        url.starts_with("https://example.com/v/")
            .then(|| "rec".to_string())
    }
}

struct Server {
    addr: SocketAddr,
    state: krake_server::api::AppState,
    recorder: Arc<Recorder>,
}

async fn spawn(config: Config) -> Server {
    let recorder = Arc::new(Recorder::default());
    let config = Config {
        max_concurrent_downloads: 0,
        ..config
    };
    let state = krake_server::build_test_state_with_resolvers(config, vec![recorder.clone()]);
    let app = krake_server::build_test_router(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    Server {
        addr,
        state,
        recorder,
    }
}

fn client() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

impl Server {
    fn url(&self, path: &str) -> String {
        format!("http://{}/api/v1{path}", self.addr)
    }

    async fn post(&self, path: &str, body: serde_json::Value) -> reqwest::Response {
        client()
            .post(self.url(path))
            .json(&body)
            .send()
            .await
            .unwrap()
    }

    async fn get_json(&self, path: &str) -> serde_json::Value {
        client()
            .get(self.url(path))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    }

    fn seen(&self) -> Vec<(String, MediaOptions)> {
        std::mem::take(&mut *self.recorder.seen.lock().unwrap())
    }

    async fn queued(&self) -> usize {
        self.state
            .coordinator
            .storage()
            .list_downloads()
            .await
            .unwrap()
            .len()
    }
}

const BEST: MediaOptions = MediaOptions {
    max_resolution: None,
    audio_only: false,
};
const P480: MediaOptions = MediaOptions {
    max_resolution: Some(480),
    audio_only: false,
};
const P360: MediaOptions = MediaOptions {
    max_resolution: Some(360),
    audio_only: false,
};
const AUDIO: MediaOptions = MediaOptions {
    max_resolution: None,
    audio_only: true,
};

// ── AC-01 ────────────────────────────────────────────────────────────────

#[test]
fn ac01_quality_defaults_to_best_also_for_an_old_config_file() {
    assert_eq!(Config::default().media.quality, MediaQuality::Best);

    // A file written before the setting existed has no [media] section.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    Config::default().save(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let mut in_media = false;
    let old: Vec<&str> = text
        .lines()
        .filter(|line| {
            if line.starts_with('[') {
                in_media = line.trim() == "[media]";
            }
            !in_media
        })
        .collect();
    assert!(
        old.len() < text.lines().count(),
        "the file had a [media] section"
    );
    std::fs::write(&path, old.join("\n")).unwrap();
    assert_eq!(
        Config::load(&path).unwrap().media.quality,
        MediaQuality::Best
    );

    let names: Vec<&str> = [
        MediaQuality::Best,
        MediaQuality::P720,
        MediaQuality::P480,
        MediaQuality::P360,
        MediaQuality::Audio,
    ]
    .iter()
    .map(|q| q.name())
    .collect();
    assert_eq!(names, ["best", "720p", "480p", "360p", "audio"]);
}

// ── AC-02 ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn ac02_a_saved_quality_is_returned_and_survives_a_restart() {
    let server = spawn(Config::default()).await;
    let mut config = server.get_json("/config").await;
    assert_eq!(config["media"]["quality"], "best");

    config["media"]["quality"] = "480p".into();
    // The test server runs with 0, which a saved config may not have.
    config["max_concurrent_downloads"] = 1.into();
    let resp = client()
        .put(server.url("/config"))
        .json(&config)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200, "{}", resp.text().await.unwrap());
    assert_eq!(server.get_json("/config").await["media"]["quality"], "480p");

    // What a restarted server reads.
    let saved = Config::load(&server.state.config_path).unwrap();
    assert_eq!(saved.media.quality, MediaQuality::P480);
}

// ── AC-03 ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn ac03_an_unknown_quality_in_the_config_is_refused() {
    let server = spawn(Config::default()).await;
    let before = server.get_json("/config").await;
    for bad in [
        serde_json::json!("Best"),
        serde_json::json!("1080p"),
        serde_json::json!(""),
        serde_json::json!(720),
    ] {
        let mut config = before.clone();
        config["media"]["quality"] = bad.clone();
        let resp = client()
            .put(server.url("/config"))
            .json(&config)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 400, "{bad}");
    }
    assert_eq!(server.get_json("/config").await, before);
}

// ── AC-06 ────────────────────────────────────────────────────────────────

fn write_plugin(dir: &std::path::Path, id: &str, declaration: &str) -> std::path::PathBuf {
    let path = dir.join(format!("{id}.js"));
    std::fs::write(
        &path,
        format!(
            r#"module.exports = {{
    id: "{id}", name: "{id}", version: "1.0.0", apiVersion: 1,
    pluginType: "hoster",
    {declaration}
    permissions: {{ domains: ["{id}.test"] }},
    urlPattern: "https?://{id}\\.test/.+",
    resolve(url) {{ return {{ name: "x", downloads: [] }}; }},
}};
"#
        ),
    )
    .unwrap();
    path
}

#[tokio::test]
async fn ac06_the_plugin_list_reports_media_option_support() {
    let server = spawn(Config::default()).await;
    let dir = tempfile::tempdir().unwrap();
    for (id, declaration) in [("vid", "mediaOptions: true,"), ("plain", "")] {
        server
            .state
            .plugins
            .load_plugin(&write_plugin(dir.path(), id, declaration))
            .await
            .unwrap();
    }
    let plugins = server.get_json("/plugins").await;
    let support = |id: &str| {
        plugins
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == id)
            .unwrap()["media_options"]
            .clone()
    };
    assert_eq!(support("vid"), true);
    assert_eq!(support("plain"), false);

    // AC-13, server side: the suggestion answer for the add dialog says
    // whether a link's plugin supports the options.
    let ask = |urls: serde_json::Value| {
        let server = &server;
        async move {
            server
                .post("/plugins/suggest", serde_json::json!({ "urls": urls }))
                .await
                .json::<serde_json::Value>()
                .await
                .unwrap()["media_options"]
                .clone()
        }
    };
    assert_eq!(
        ask(serde_json::json!([
            "https://plain.test/a",
            "https://vid.test/v"
        ]))
        .await,
        true
    );
    assert_eq!(
        ask(serde_json::json!(["https://plain.test/a"])).await,
        false
    );
    assert_eq!(ask(serde_json::json!([])).await, false);
}

// ── AC-07 ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn ac07_an_add_with_a_quality_resolves_every_link_with_it() {
    let server = spawn(Config::default()).await;

    let resp = server
        .post(
            "/downloads",
            serde_json::json!({ "url": "https://example.com/v/one", "quality": "480p" }),
        )
        .await;
    assert_eq!(resp.status(), 201);
    assert_eq!(server.seen(), [("https://example.com/v/one".into(), P480)]);

    let resp = server
        .post(
            "/downloads/batch",
            serde_json::json!({
                "urls": ["https://example.com/v/a", "https://example.com/v/album"],
                "quality": "audio",
            }),
        )
        .await;
    assert_eq!(resp.status(), 201);
    // The album's entries are resolved again, with the same options.
    assert_eq!(
        server.seen(),
        [
            ("https://example.com/v/a".into(), AUDIO),
            ("https://example.com/v/album".into(), AUDIO),
            ("https://example.com/v/item/1".into(), AUDIO),
            ("https://example.com/v/item/2".into(), AUDIO),
        ]
    );
}

#[tokio::test]
async fn ac07_an_add_without_a_quality_uses_the_global_setting_of_that_moment() {
    let mut config = Config::default();
    config.media.quality = MediaQuality::P360;
    let server = spawn(config).await;

    server
        .post(
            "/downloads",
            serde_json::json!({ "url": "https://example.com/v/1" }),
        )
        .await;
    server
        .post(
            "/downloads",
            serde_json::json!({ "url": "https://example.com/v/2", "quality": null }),
        )
        .await;
    server
        .post(
            "/downloads/batch",
            serde_json::json!({ "urls": ["https://example.com/v/3"] }),
        )
        .await;
    // Every other add path (CLI, Click'n'Load, RSS, DLC, deep links) queues
    // through the coordinator without a quality.
    server
        .state
        .coordinator
        .add_download("https://example.com/v/4", None)
        .await
        .unwrap();
    let seen = server.seen();
    assert_eq!(seen.len(), 4, "{seen:?}");
    assert!(seen.iter().all(|(_, o)| *o == P360), "{seen:?}");

    let mut changed = server.state.coordinator.config().await;
    changed.media.quality = MediaQuality::Best;
    server.state.coordinator.update_config(changed).await;
    server
        .state
        .coordinator
        .add_download("https://example.com/v/5", None)
        .await
        .unwrap();
    assert_eq!(server.seen(), [("https://example.com/v/5".into(), BEST)]);
}

// ── AC-08 ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn ac08_an_add_with_an_unknown_quality_is_refused_and_queues_nothing() {
    let server = spawn(Config::default()).await;
    for bad in [
        serde_json::json!("Best"),
        serde_json::json!("720P"),
        serde_json::json!(""),
        serde_json::json!(480),
        serde_json::json!("1080p"),
    ] {
        let resp = server
            .post(
                "/downloads",
                serde_json::json!({ "url": "https://example.com/v/x", "quality": bad }),
            )
            .await;
        assert_eq!(resp.status(), 400, "{bad}");
        let resp = server
            .post(
                "/downloads/batch",
                serde_json::json!({ "urls": ["https://example.com/v/y", "https://example.com/v/z"], "quality": bad }),
            )
            .await;
        assert_eq!(resp.status(), 400, "{bad}");
    }
    assert!(server.seen().is_empty());
    assert_eq!(server.queued().await, 0);
}

#[tokio::test]
async fn ac07_a_batch_keeps_the_setting_it_was_received_with() {
    let mut config = Config::default();
    config.media.quality = MediaQuality::P360;
    let server = spawn(config).await;
    *server.recorder.coordinator.lock().unwrap() = Some(server.state.coordinator.clone());

    let resp = server
        .post(
            "/downloads/batch",
            serde_json::json!({ "urls": [
                "https://example.com/v/flip",
                "https://example.com/v/after",
            ]}),
        )
        .await;
    assert_eq!(resp.status(), 201);
    // The setting changed while the batch was resolved; the batch keeps 360p.
    assert_eq!(
        server.seen(),
        [
            ("https://example.com/v/flip".into(), P360),
            ("https://example.com/v/after".into(), P360),
        ]
    );
    // Only a later add uses the new value.
    server
        .post(
            "/downloads",
            serde_json::json!({ "url": "https://example.com/v/later" }),
        )
        .await;
    assert_eq!(
        server.seen(),
        [("https://example.com/v/later".into(), BEST)]
    );
}

// ── AC-12, AC-16 ─────────────────────────────────────────────────────────

#[tokio::test]
async fn ac12_ac16_a_failing_link_queues_nothing_and_the_others_are_queued() {
    let server = spawn(Config::default()).await;
    let resp = server
        .post(
            "/downloads/batch",
            serde_json::json!({
                "urls": ["https://example.com/v/fail", "https://example.com/v/ok"],
                "quality": "audio",
            }),
        )
        .await;
    assert_eq!(resp.status(), 207);
    let body: serde_json::Value = resp.json().await.unwrap();
    let errors = body["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{body}");
    assert!(
        errors[0]
            .as_str()
            .unwrap()
            .starts_with("https://example.com/v/fail: "),
        "{body}"
    );
    assert!(
        errors[0].as_str().unwrap().contains("no format with sound"),
        "{body}"
    );
    assert_eq!(body["ids"].as_array().unwrap().len(), 1, "{body}");

    let rows = server
        .state
        .coordinator
        .storage()
        .list_downloads()
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert!(
        rows[0].url.starts_with("https://cdn.test/"),
        "{:?}",
        rows[0].url
    );
}

// ── AC-07 through the real plugin path ──────────────────────────────────

/// The production resolver with a plugin that names its file after the
/// media options it received.
async fn spawn_with_echo_plugin(config: Config) -> (Server, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("echo")).unwrap();
    std::fs::write(
        dir.path().join("echo").join("plugin.js"),
        r#"module.exports = {
    id: "echo", name: "Echo", version: "1.0.0", apiVersion: 1,
    pluginType: "hoster", mediaOptions: true,
    permissions: { domains: ["example.com"] },
    urlPattern: "https?://example\\.com/echo/.+",
    resolve(url, options) {
        var name = "q-" + (options.maxResolution === null ? "none" : options.maxResolution) + "-" + (options.audioOnly ? "audio" : "av");
        return { name: "x", downloads: [{ url: url.replace("/echo/", "/files/"), filename: name + ".bin", filesize: null, chunks_supported: true, max_chunks: null, headers: null, cookies: null, wait_seconds: null, mirrors: [] }] };
    },
};
"#,
    )
    .unwrap();
    let loader = Arc::new(
        krake_plugin_runtime::loader::PluginLoader::new(
            dir.path().to_path_buf(),
            krake_plugin_runtime::sandbox::SandboxLimits::default(),
        )
        .unwrap(),
    );
    loader.discover().await.unwrap();
    let resolver = Arc::new(krake_server::resolver::PluginUrlResolver::new(loader));

    let config = Config {
        max_concurrent_downloads: 0,
        ..config
    };
    let state = krake_server::build_test_state_with_resolvers(config, vec![resolver]);
    let app = krake_server::build_test_router(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let server = Server {
        addr,
        state,
        recorder: Arc::new(Recorder::default()),
    };
    (server, dir)
}

impl Server {
    async fn filename_of(&self, page: &str) -> String {
        let stream = page.replace("/echo/", "/files/");
        let rows = self
            .state
            .coordinator
            .storage()
            .list_downloads()
            .await
            .unwrap();
        rows.into_iter()
            .find(|r| r.url == stream)
            .unwrap_or_else(|| panic!("{stream} not queued"))
            .filename
            .unwrap()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ac07_the_plugin_gets_the_quality_of_the_add() {
    let mut config = Config::default();
    config.media.quality = MediaQuality::P720;
    let (server, _dir) = spawn_with_echo_plugin(config).await;

    let resp = server
        .post(
            "/downloads",
            serde_json::json!({ "url": "https://example.com/echo/1", "quality": "480p" }),
        )
        .await;
    assert_eq!(resp.status(), 201, "{}", resp.text().await.unwrap());
    let resp = server
        .post(
            "/downloads/batch",
            serde_json::json!({ "urls": ["https://example.com/echo/2"], "quality": "audio" }),
        )
        .await;
    assert_eq!(resp.status(), 201);
    // Without a quality: the global setting.
    let resp = server
        .post(
            "/downloads",
            serde_json::json!({ "url": "https://example.com/echo/3" }),
        )
        .await;
    assert_eq!(resp.status(), 201);
    let resp = server
        .post(
            "/downloads/batch",
            serde_json::json!({ "urls": ["https://example.com/echo/4"], "quality": "best" }),
        )
        .await;
    assert_eq!(resp.status(), 201);

    assert_eq!(
        server.filename_of("https://example.com/echo/1").await,
        "q-480-av.bin"
    );
    assert_eq!(
        server.filename_of("https://example.com/echo/2").await,
        "q-none-audio.bin"
    );
    assert_eq!(
        server.filename_of("https://example.com/echo/3").await,
        "q-720-av.bin"
    );
    assert_eq!(
        server.filename_of("https://example.com/echo/4").await,
        "q-none-av.bin"
    );
}
