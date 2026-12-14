//! Media options for `resolve(url, options)` (docs/specs/youtube-quality.md,
//! AC-04 to AC-06): every plugin gets them as a second argument, plugins that
//! ignore it keep working, and a plugin declares support with
//! `mediaOptions: true`.

use std::path::Path;

use krake_plugin_runtime::loader::PluginLoader;
use krake_plugin_runtime::sandbox::SandboxLimits;
use krake_plugin_runtime::types::MediaOptions;

/// A plugin that names its one download after the options it received.
fn write_echo_plugin(root: &Path, id: &str, declaration: &str) {
    let dir = root.join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("plugin.js"),
        format!(
            r#"module.exports = {{
    id: "{id}",
    name: "{id}",
    version: "1.0.0",
    apiVersion: 1,
    {declaration}
    permissions: {{ domains: ["{id}.test"] }},
    urlPattern: "https?://{id}\\.test/.+",
    resolve(url, options) {{
        return {{ name: "x", downloads: [{{ url: url, filename: JSON.stringify(options === undefined ? "none" : options), filesize: null, chunks_supported: true, max_chunks: null, headers: null, cookies: null, wait_seconds: null, mirrors: [] }}] }};
    }},
}};
"#
        ),
    )
    .unwrap();
}

/// A plugin written before the second argument existed: one parameter.
fn write_legacy_plugin(root: &Path, id: &str) {
    let dir = root.join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("plugin.js"),
        format!(
            r#"module.exports = {{
    id: "{id}",
    name: "{id}",
    version: "1.0.0",
    permissions: {{ domains: ["{id}.test"] }},
    urlPattern: "https?://{id}\\.test/.+",
    resolve(url) {{
        return {{ name: "legacy", downloads: [{{ url: url + "/file", filename: "legacy.bin", filesize: 7, chunks_supported: true, max_chunks: null, headers: null, cookies: null, wait_seconds: null, mirrors: [] }}] }};
    }},
}};
"#
        ),
    )
    .unwrap();
}

async fn loader_with(setup: impl FnOnce(&Path)) -> (tempfile::TempDir, PluginLoader) {
    let tmp = tempfile::tempdir().unwrap();
    setup(tmp.path());
    let loader = PluginLoader::new(tmp.path().to_path_buf(), SandboxLimits::default()).unwrap();
    loader.discover().await.unwrap();
    (tmp, loader)
}

async fn echoed(loader: &PluginLoader, id: &str, options: &MediaOptions) -> String {
    let pkg = loader
        .resolve_with(id, &format!("https://{id}.test/v"), options)
        .await
        .unwrap();
    pkg.downloads[0].filename.clone().unwrap()
}

// ── AC-04 ────────────────────────────────────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resolve_gets_the_media_options_as_second_argument() {
    let (_tmp, loader) = loader_with(|root| write_echo_plugin(root, "echo", "")).await;

    let best = MediaOptions::default();
    assert_eq!(
        echoed(&loader, "echo", &best).await,
        r#"{"maxResolution":null,"audioOnly":false}"#
    );
    let capped = MediaOptions {
        max_resolution: Some(480),
        audio_only: false,
    };
    assert_eq!(
        echoed(&loader, "echo", &capped).await,
        r#"{"maxResolution":480,"audioOnly":false}"#
    );
    let audio = MediaOptions {
        max_resolution: None,
        audio_only: true,
    };
    assert_eq!(
        echoed(&loader, "echo", &audio).await,
        r#"{"maxResolution":null,"audioOnly":true}"#
    );

    // Without options (e.g. `krake plugins test`) a plugin gets Best.
    let pkg = loader.resolve("echo", "https://echo.test/v").await.unwrap();
    assert_eq!(
        pkg.downloads[0].filename.as_deref(),
        Some(r#"{"maxResolution":null,"audioOnly":false}"#)
    );
}

// ── AC-05 ────────────────────────────────────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plugin_that_ignores_the_options_resolves_as_before() {
    let (_tmp, loader) = loader_with(|root| write_legacy_plugin(root, "old")).await;

    let audio = MediaOptions {
        max_resolution: Some(360),
        audio_only: true,
    };
    let with = loader
        .resolve_with("old", "https://old.test/v", &audio)
        .await
        .unwrap();
    let without = loader.resolve("old", "https://old.test/v").await.unwrap();
    assert_eq!(with, without);
    assert_eq!(with.downloads[0].url, "https://old.test/v/file");
    assert_eq!(krake_plugin_runtime::HOST_API_VERSION, 1);
}

// ── AC-06 ────────────────────────────────────────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plugin_declares_media_option_support() {
    let (_tmp, loader) = loader_with(|root| {
        write_echo_plugin(root, "yes", "mediaOptions: true,");
        write_echo_plugin(root, "truthy", "mediaOptions: 1,");
        write_echo_plugin(root, "no", "");
    })
    .await;

    let support = |id: &'static str| {
        let loader = &loader;
        async move { loader.get_plugin_meta(id).await.unwrap().media_options }
    };
    assert!(support("yes").await);
    assert!(!support("truthy").await, "only `true` declares support");
    assert!(!support("no").await);
}
