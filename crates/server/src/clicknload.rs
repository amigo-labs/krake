//! Click'n'Load listener on port 9666.
//!
//! Implements the Click'n'Load v2 protocol used by browser extensions
//! to send download links to the download manager.
//! Compatible with JDownloader, pyLoad, and other tools.
//!
//! Security: the listener binds to `127.0.0.1` only; external clients can't
//! reach it. Even so, every URL submitted via the protocol is run through
//! [`crate::net_guard::validate_outbound_url`] before queueing, so a
//! malicious local process / browser extension can't sneak in `file://`,
//! `gopher://`, RFC1918, or cloud-metadata targets. Bodies are also capped
//! (see `MAX_*_BYTES`) to stop DLC-bomb DoS.

use std::sync::Arc;

use axum::{
    Router,
    extract::{DefaultBodyLimit, State},
    http::StatusCode,
    routing::{get, post},
};
use tracing::{info, warn};

use krake_core::coordinator::Coordinator;

/// Plain `flash/add` payload is one URL per line. 256 KiB is plenty for any
/// realistic batch and refuses obvious DoS payloads.
const MAX_FLASH_ADD_BYTES: usize = 256 * 1024;
/// Encrypted DLC bodies wrap a base64-encoded link list; legitimate ones are
/// kilobytes. 1 MiB matches the REST `/api/v1/downloads/container` limit.
const MAX_FLASH_ADDCRYPTED_BYTES: usize = 1024 * 1024;

/// Start the Click'n'Load listener on port 9666.
pub async fn start_clicknload(coordinator: Arc<Coordinator>) -> anyhow::Result<()> {
    let app = Router::new()
        .route("/jdcheck.js", get(jdcheck))
        .route(
            "/flash/add",
            post(flash_add).layer(DefaultBodyLimit::max(MAX_FLASH_ADD_BYTES)),
        )
        .route(
            "/flash/addcrypted2",
            post(flash_addcrypted2).layer(DefaultBodyLimit::max(MAX_FLASH_ADDCRYPTED_BYTES)),
        )
        .with_state(coordinator);

    // Bind explicitly to loopback. Anything else would expose the
    // unauthenticated download-injection endpoint to the LAN.
    let bind = "127.0.0.1:9666";
    info!("Click'n'Load listener on {bind}");

    let listener = tokio::net::TcpListener::bind(bind).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

/// Browser extensions check this endpoint to see if a download manager is running.
async fn jdcheck() -> &'static str {
    "jdownloader=true;"
}

/// Receive unencrypted links, one per line, in the form field `urls` (the
/// protocol) or as the whole body (scripts).
async fn flash_add(
    State(coord): State<Arc<Coordinator>>,
    body: String,
) -> Result<StatusCode, StatusCode> {
    let text = form_field(&body, "urls").unwrap_or(body);
    let urls: Vec<&str> = text
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    info!("Click'n'Load: received {} links", urls.len());

    for url in urls {
        // Even though the listener is loopback-only, a malicious browser
        // extension or local process could submit file://, gopher://, or
        // RFC1918 URLs and turn the queue into a probe. Filter through the
        // server's outbound URL guard.
        if let Err(e) = crate::net_guard::validate_outbound_url(url, false).await {
            warn!("Click'n'Load: rejecting URL {url}: {e}");
            continue;
        }
        if let Err(e) = coord.add_download(url, None).await {
            warn!("Click'n'Load: failed to add {url}: {e}");
        }
    }

    Ok(StatusCode::OK)
}

/// Receive encrypted links (DLC-style). The `crypted` field contains Base64 data.
async fn flash_addcrypted2(
    State(coord): State<Arc<Coordinator>>,
    body: String,
) -> Result<StatusCode, StatusCode> {
    // Parse form data: crypted=...&jk=...&passwords=...
    if let Some(decoded) = form_field(&body, "crypted") {
        // Try to parse as DLC
        match krake_core::container::import_dlc(decoded.as_bytes()) {
            Ok(packages) => {
                let link_count: usize = packages.iter().map(|p| p.links.len()).sum();
                info!("Click'n'Load: DLC with {} links", link_count);
                for pkg in &packages {
                    for link in &pkg.links {
                        if let Err(e) =
                            crate::net_guard::validate_outbound_url(&link.url, false).await
                        {
                            warn!("Click'n'Load: rejecting DLC URL {}: {e}", link.url);
                            continue;
                        }
                        let _ = coord.add_download(&link.url, link.filename.clone()).await;
                    }
                }
            }
            Err(e) => {
                warn!("Click'n'Load: failed to parse encrypted data: {e}");
                // Fallback: treat as plain URL list
                for line in decoded.lines() {
                    let url = line.trim();
                    if url.is_empty() {
                        continue;
                    }
                    if let Err(e) = crate::net_guard::validate_outbound_url(url, false).await {
                        warn!("Click'n'Load: rejecting fallback URL {url}: {e}");
                        continue;
                    }
                    let _ = coord.add_download(url, None).await;
                }
            }
        }
    }

    Ok(StatusCode::OK)
}

/// The decoded value of `field` in a form-encoded body.
fn form_field(body: &str, field: &str) -> Option<String> {
    body.split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == field)
        .map(|(_, value)| urlencoding_decode(value))
}

/// Simple URL decoding (percent-encoded).
fn urlencoding_decode(input: &str) -> String {
    let mut bytes = Vec::with_capacity(input.len());
    let mut chars = input.chars();

    while let Some(c) = chars.next() {
        if c == '%' {
            let hex: String = chars.by_ref().take(2).collect();
            if let Ok(byte) = u8::from_str_radix(&hex, 16) {
                bytes.push(byte);
            }
        } else if c == '+' {
            bytes.push(b' ');
        } else {
            // Safe for ASCII; multi-byte chars get their UTF-8 bytes
            let mut buf = [0u8; 4];
            bytes.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        }
    }

    String::from_utf8_lossy_owned(bytes)
}

#[cfg(test)]
mod tests {
    use crate::net_guard;
    use std::assert_matches;

    #[tokio::test]
    async fn links_arrive_as_a_form_or_as_plain_lines() {
        // Regression: pages post a form (`urls=…`, line breaks encoded), but
        // the body was read as plain lines, so no link was ever queued.
        use axum::extract::State;
        for body in [
            "passwords=&source=https%3A%2F%2Fx.example&urls=\
             https%3A%2F%2F1.1.1.1%2Fa.zip%0D%0Ahttps%3A%2F%2F1.1.1.1%2Fb.zip%3Fk%3D1%26n%3D2",
            "https://1.1.1.1/a.zip\r\nhttps://1.1.1.1/b.zip?k=1&n=2\n",
        ] {
            let config = krake_core::config::Config {
                max_concurrent_downloads: 0,
                ..Default::default()
            };
            let storage = krake_core::storage::Storage::open_memory().unwrap();
            let coord = std::sync::Arc::new(super::Coordinator::new(config, storage));
            super::flash_add(State(coord.clone()), body.to_string())
                .await
                .unwrap();
            let mut urls: Vec<String> = coord
                .storage()
                .list_downloads()
                .await
                .unwrap()
                .into_iter()
                .map(|d| d.url)
                .collect();
            urls.sort();
            assert_eq!(
                urls,
                ["https://1.1.1.1/a.zip", "https://1.1.1.1/b.zip?k=1&n=2"],
                "{body}"
            );
        }
    }

    #[tokio::test]
    async fn cnl_url_filter_rejects_dangerous_schemes() {
        // The flash_add handler runs each line through validate_outbound_url
        // before queueing. We exercise the same predicate directly so the
        // test does not need a full Coordinator + reqwest harness.
        for url in [
            "file:///etc/passwd",
            "gopher://attacker.example/x",
            "ftp://intranet/secret",
        ] {
            let err = net_guard::validate_outbound_url(url, false)
                .await
                .expect_err(&format!("scheme must be blocked: {url}"));
            assert_matches!(err, net_guard::GuardError::BadScheme(_), "{url} → {err}");
        }
    }

    #[tokio::test]
    async fn cnl_url_filter_rejects_private_ips() {
        for url in [
            "http://127.0.0.1:22/",
            "http://10.0.0.1/",
            "http://169.254.169.254/latest/",
        ] {
            let err = net_guard::validate_outbound_url(url, false)
                .await
                .expect_err(&format!("private IP must be blocked: {url}"));
            assert_matches!(
                err,
                net_guard::GuardError::BlockedAddress { .. },
                "{url} → {err}"
            );
        }
    }

    #[tokio::test]
    async fn cnl_url_filter_accepts_public_https() {
        // example.com / www.example.com is reserved for documentation but
        // resolves to public IPs, so the guard should let it through.
        net_guard::validate_outbound_url("https://www.example.com/file.zip", false)
            .await
            .expect("public HTTPS must be accepted");
    }
}
