//! Shared types between host and plugins.

use serde::{Deserialize, Serialize};

/// A download package — groups related downloads together.
/// Returned by a plugin's resolve() function.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DownloadPackage {
    /// Package name shown in the UI.
    pub name: String,
    /// The downloads in this package.
    pub downloads: Vec<DownloadInfo>,
}

/// Download protocol hint — tells the engine how to download the URL.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum DownloadProtocol {
    /// Direct HTTP/HTTPS download (default).
    #[default]
    Http,
    /// HLS manifest URL — engine will parse m3u8 and download segments.
    Hls,
    /// DASH manifest URL — engine will parse MPD and download segments.
    Dash,
}

/// A single downloadable file within a package.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DownloadInfo {
    pub url: String,
    pub filename: Option<String>,
    pub filesize: Option<u64>,
    pub chunks_supported: bool,
    pub max_chunks: Option<u32>,
    pub headers: Option<std::collections::HashMap<String, String>>,
    pub cookies: Option<std::collections::HashMap<String, String>>,
    pub wait_seconds: Option<u64>,
    pub mirrors: Vec<String>,
    /// Protocol hint for the download engine. Defaults to "http".
    #[serde(default)]
    pub protocol: DownloadProtocol,
}

/// The media options of one add, passed to a plugin's `resolve(url,
/// options)` as its second argument (docs/specs/youtube-quality.md). The
/// default is "Best": no resolution limit, picture and sound.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MediaOptions {
    /// Highest resolution wanted, as the shorter edge in pixels ("720p" is
    /// 720); `None` for no limit.
    pub max_resolution: Option<u32>,
    /// Only the audio track.
    pub audio_only: bool,
}

/// Online check result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum OnlineStatus {
    Online,
    Offline,
    Unknown,
}

/// Plugin type — determines matching priority and behavior.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PluginType {
    /// Multi-hoster service (Real-Debrid, Premiumize, etc.) — highest priority when configured.
    MultiHoster,
    /// Site-specific extractor or hoster plugin.
    #[default]
    Hoster,
    /// Generic fallback plugin (e.g. generic-http, generic-media).
    Generic,
}

/// Capabilities a plugin declares in its manifest (`permissions` export).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginPermissions {
    /// Host patterns the plugin may reach over `krake.http*`: exact hosts
    /// (`api.real-debrid.com`) or a single leading wildcard label
    /// (`*.rdeb.io`, which matches subdomains but not `rdeb.io` itself). No
    /// schemes, paths, ports or bare `*`. `None` means the plugin declares no
    /// allowlist (unscoped, legacy behaviour); `Some(vec![])` means it may
    /// reach no host at all.
    #[serde(default)]
    pub domains: Option<Vec<String>>,
}

/// Metadata about a loaded plugin.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginMeta {
    pub id: String,
    pub name: String,
    pub version: String,
    pub url_pattern: String,
    pub file_path: String,
    pub enabled: bool,
    pub description: Option<String>,
    pub author: Option<String>,
    /// Plugin type — determines matching priority.
    #[serde(default)]
    pub plugin_type: PluginType,
    /// Host-API major the plugin declared (`apiVersion`). Plugins that predate
    /// the field are loaded as 1.
    #[serde(default = "default_api_version")]
    pub api_version: u32,
    /// Declared permissions. `permissions.domains == None` marks the plugin as
    /// unscoped: it may reach any public host.
    #[serde(default)]
    pub permissions: PluginPermissions,
    /// The plugin host process died while this plugin was running. Cleared by
    /// the plugin's next successful call.
    #[serde(default)]
    pub failing: bool,
    /// The plugin declared `mediaOptions: true`: it honours the media options
    /// of `resolve`, so the add dialog offers a quality choice for its links.
    #[serde(default)]
    pub media_options: bool,
}

fn default_api_version() -> u32 {
    1
}

impl PluginMeta {
    /// True when the plugin declares no domain allowlist and may therefore
    /// reach any public host.
    pub fn is_unscoped(&self) -> bool {
        self.permissions.domains.is_none()
    }
}

/// HTTP response returned to plugins.
#[derive(Debug, Clone)]
pub struct PluginHttpResponse {
    pub status: u16,
    pub body: String,
    pub headers: std::collections::HashMap<String, String>,
}

/// Context passed to a plugin's postProcess() function.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostProcessContext {
    pub download_id: String,
    pub filename: String,
    pub filepath: String,
    pub filesize: u64,
    pub mime_type: Option<String>,
    pub protocol: String,
    pub package_name: String,
    pub all_files: Vec<String>,
}

/// Result returned by a plugin's postProcess() function.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostProcessResult {
    pub success: bool,
    pub files_created: Option<Vec<String>>,
    pub files_to_delete: Option<Vec<String>>,
    pub message: Option<String>,
}
