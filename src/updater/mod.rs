//! Cross-platform, security-hardened in-app auto-updater for Ritepad.
//!
//! Fetches release metadata from GitHub Releases over HTTPS, validates download
//! URLs against the pinned repository prefix, verifies downloaded installers
//! against `SHA256SUMS.txt` and binary magic headers before staging, and launches
//! platform-native silent installation + relaunch.

pub mod config;

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::engine::io::write_file_atomic;
use crate::updater::config::{
    platform_installer_asset_name, ALLOWED_DOWNLOAD_PREFIX, CHECKSUM_ASSET_NAME,
    LATEST_RELEASE_API_URL, UPDATE_CONFIG,
};

static UPDATE_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

/// RAII lock guard ensuring only one update download/install runs at a time.
pub struct UpdateLockGuard;

impl Drop for UpdateLockGuard {
    fn drop(&mut self) {
        UPDATE_IN_PROGRESS.store(false, Ordering::SeqCst);
    }
}

/// Attempts to acquire the global update lock.
pub fn try_acquire_update_lock() -> Result<UpdateLockGuard, String> {
    UPDATE_IN_PROGRESS
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .map(|_| UpdateLockGuard)
        .map_err(|_| "An update is already in progress.".to_string())
}

/// Returns whether an update download/install lock is currently held.
pub fn is_update_in_progress() -> bool {
    UPDATE_IN_PROGRESS.load(Ordering::SeqCst)
}

/// Priority classification parsed from a release tag or title.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdatePriority {
    Standard,
    Blocking,
}

/// Parsed semantic version (`MAJOR.MINOR.PATCH`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

/// Metadata for a verified pending release available to install.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingUpdate {
    pub version: String,
    pub tag: String,
    pub asset_name: String,
    pub download_url: String,
    pub sha256: String,
    pub expected_size: Option<u64>,
    pub priority: UpdatePriority,
    pub release_notes: Option<String>,
    pub is_cached: bool,
}

/// Result of querying the latest release endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReleaseCheckOutcome {
    UpToDate,
    UpdateAvailable(PendingUpdate),
}

/// Incremental download progress events emitted during installer retrieval.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadProgress {
    Starting,
    Progress {
        downloaded: u64,
        total: Option<u64>,
        percent: u8,
    },
    Verifying,
    ReadyToInstall(PathBuf),
}

/// Application UI state machine for the auto-updater overlay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdaterUiState {
    Idle,
    Checking,
    Available(PendingUpdate),
    Downloading {
        update: PendingUpdate,
        downloaded: u64,
        total: Option<u64>,
        percent: u8,
    },
    Verifying(PendingUpdate),
    Failed {
        update: Option<PendingUpdate>,
        message: String,
    },
    UpToDateNotice,
    DismissedStandard {
        version: String,
    },
}

impl UpdaterUiState {
    /// Returns `true` when the mandatory non-closable blocking modal must lock the UI.
    pub fn is_blocking_modal(&self) -> bool {
        match self {
            UpdaterUiState::Available(u)
            | UpdaterUiState::Downloading { update: u, .. }
            | UpdaterUiState::Verifying(u) => u.priority == UpdatePriority::Blocking,
            UpdaterUiState::Failed { update: Some(u), .. } => u.priority == UpdatePriority::Blocking,
            _ => false,
        }
    }

    /// Returns `true` when the dismissible standard update banner should be displayed.
    pub fn is_standard_banner(&self) -> bool {
        match self {
            UpdaterUiState::Available(u)
            | UpdaterUiState::Downloading { update: u, .. }
            | UpdaterUiState::Verifying(u) => u.priority == UpdatePriority::Standard,
            UpdaterUiState::Failed {
                update: Some(u), ..
            } => u.priority == UpdatePriority::Standard,
            UpdaterUiState::Failed { update: None, .. } | UpdaterUiState::UpToDateNotice => true,
            UpdaterUiState::Idle
            | UpdaterUiState::Checking
            | UpdaterUiState::DismissedStandard { .. } => false,
        }
    }
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    size: Option<u64>,
}

/// Returns the user-facing semantic version string with leading `v` and suffixes stripped.
pub fn clean_version_display(tag: &str) -> String {
    let trimmed = tag.trim().trim_start_matches(['v', 'V']);
    let core = trimmed
        .split(['-', '+', '['])
        .next()
        .unwrap_or(trimmed)
        .trim();
    if let Some(ver) = parse_semver(core) {
        format!("{}.{}.{}", ver.major, ver.minor, ver.patch)
    } else {
        core.to_string()
    }
}

/// Parses `vMAJOR.MINOR.PATCH` (with optional suffixes like `-critical`) into [`SemVer`].
pub fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+', '[']).next()?.trim();
    if core.is_empty() {
        return None;
    }
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let major = parts[0].parse::<u64>().ok()?;
    let minor = parts[1].parse::<u64>().ok()?;
    let patch = if parts.len() == 3 {
        parts[2].parse::<u64>().ok()?
    } else {
        0
    };
    Some(SemVer {
        major,
        minor,
        patch,
    })
}

fn has_blocking_token(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    const MARKERS: [&str; 9] = [
        "-critical",
        "-blocking",
        "-force",
        "+critical",
        "+blocking",
        "+force",
        "[critical]",
        "[blocking]",
        "[force]",
    ];
    MARKERS.iter().any(|m| lower.contains(m))
}

/// Determines whether a release requires a non-dismissible blocking modal.
pub fn classify_priority(tag: &str, release_name: Option<&str>, body: Option<&str>) -> UpdatePriority {
    if has_blocking_token(tag)
        || release_name.is_some_and(has_blocking_token)
        || body.is_some_and(has_blocking_token)
    {
        UpdatePriority::Blocking
    } else {
        UpdatePriority::Standard
    }
}

/// Validates that a download URL belongs strictly to the pinned GitHub repository releases
/// over HTTPS and contains no traversal or credential/query smuggling characters.
pub fn validate_download_url(url: &str) -> Result<(), String> {
    if !url.starts_with(ALLOWED_DOWNLOAD_PREFIX) {
        return Err("Update source failed verification.".to_string());
    }
    let rest = &url[ALLOWED_DOWNLOAD_PREFIX.len()..];
    if rest.is_empty()
        || rest.contains("..")
        || rest.contains('\\')
        || rest.contains('?')
        || rest.contains('#')
        || rest.contains('@')
        || rest.contains('\0')
        || rest.chars().any(char::is_whitespace)
    {
        return Err("Update source failed verification.".to_string());
    }
    let mut segments = rest.split('/');
    let tag_seg = segments.next().unwrap_or("");
    let file_seg = segments.next().unwrap_or("");
    if tag_seg.is_empty() || file_seg.is_empty() || segments.next().is_some() {
        return Err("Update source failed verification.".to_string());
    }
    Ok(())
}

/// Resolves the platform-specific updater cache directory without external dependencies.
pub fn updater_cache_dir() -> Result<PathBuf, String> {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from));

    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library").join("Application Support"));

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")));

    base.map(|dir| dir.join("Ritepad").join("updater"))
        .ok_or_else(|| "Unable to locate application cache directory.".to_string())
}

/// Returns the staging directory path for downloaded update installers.
pub fn staging_dir() -> Result<PathBuf, String> {
    Ok(updater_cache_dir()?.join("staging"))
}

/// Returns the path of the atomic pending release metadata cache file.
pub fn pending_cache_path() -> Result<PathBuf, String> {
    Ok(updater_cache_dir()?.join("pending_update.json"))
}

/// Best-effort cleanup of stale installer files left in the staging directory.
pub fn cleanup_staging_dir() {
    if let Ok(dir) = staging_dir() {
        cleanup_staging_dir_at(&dir);
    }
}

/// Removes all files inside `dir` (used both in production and tests).
pub fn cleanup_staging_dir_at(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let _ = fs::remove_dir_all(&path);
        } else {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Writes `pending` atomically to `path`.
pub fn write_pending_cache_at(path: &Path, pending: &PendingUpdate) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| "Could not create updater cache.".to_string())?;
    }
    let json = serde_json::to_string_pretty(pending)
        .map_err(|_| "Could not serialize update metadata.".to_string())?;
    write_file_atomic(path, &json).map_err(|_| "Could not save update metadata.".to_string())
}

/// Reads and deserializes pending update metadata from `path` if valid.
pub fn read_pending_cache_at(path: &Path) -> Option<PendingUpdate> {
    let raw = fs::read_to_string(path).ok()?;
    let mut pending: PendingUpdate = serde_json::from_str(&raw).ok()?;
    validate_download_url(&pending.download_url).ok()?;
    if !is_valid_sha256_hex(&pending.sha256) {
        return None;
    }
    pending.is_cached = true;
    Some(pending)
}

fn clear_pending_cache() {
    if let Ok(path) = pending_cache_path() {
        let _ = fs::remove_file(path);
    }
}

fn is_valid_sha256_hex(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Parses a `SHA256SUMS.txt` manifest and returns the lowercase hex digest matching `target_asset`.
pub fn parse_sha256_sums(contents: &str, target_asset: &str) -> Option<String> {
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let hash = parts.next()?.trim();
        let rest = parts.next()?.trim();
        if !is_valid_sha256_hex(hash) {
            continue;
        }
        let file_token = rest.trim_start_matches('*').trim();
        let file_name = Path::new(file_token)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(file_token);
        if file_name == target_asset {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Computes the lowercase SHA-256 hex digest of a file using streaming 64 KB reads.
pub fn sha256_file_hex(path: &Path) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|_| "Failed to open downloaded update file.".to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|_| "Failed to read downloaded update file.".to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    Ok(out)
}

/// Verifies magic bytes and guards against HTML/JSON error pages disguised as binaries.
pub fn validate_installer_header(first_bytes: &[u8], asset_name: &str) -> Result<(), String> {
    if first_bytes.is_empty() {
        return Err("Downloaded update file is empty.".to_string());
    }
    let trimmed_ascii = String::from_utf8_lossy(&first_bytes[..first_bytes.len().min(64)]);
    let lower_head = trimmed_ascii.trim_start().to_ascii_lowercase();
    if lower_head.starts_with("<!doctype")
        || lower_head.starts_with("<html")
        || lower_head.starts_with('{')
    {
        return Err("Downloaded update failed verification.".to_string());
    }

    if asset_name.ends_with(".exe") {
        if first_bytes.len() < 2 || &first_bytes[..2] != b"MZ" {
            return Err("Downloaded update failed verification.".to_string());
        }
    } else if asset_name.ends_with(".tar.gz") || asset_name.ends_with(".tgz") {
        if first_bytes.len() < 2 || first_bytes[..2] != [0x1f, 0x8b] {
            return Err("Downloaded update failed verification.".to_string());
        }
    } else if asset_name.ends_with(".deb")
        && (first_bytes.len() < 8 || &first_bytes[..8] != b"!<arch>\n")
    {
        return Err("Downloaded update failed verification.".to_string());
    }
    Ok(())
}

/// Verifies file size, header signature, and SHA-256 checksum on a staged installer file.
pub fn validate_downloaded_installer_with_min(
    path: &Path,
    asset_name: &str,
    expected_sha256: &str,
    expected_size: Option<u64>,
    min_bytes: u64,
) -> Result<(), String> {
    let meta = fs::metadata(path).map_err(|_| "Downloaded update is missing.".to_string())?;
    let actual_size = meta.len();
    if actual_size < min_bytes {
        return Err("Downloaded update file is incomplete.".to_string());
    }
    if let Some(expected) = expected_size
        && expected > 0
        && actual_size != expected
    {
        return Err("Downloaded update size mismatch.".to_string());
    }

    let mut file =
        File::open(path).map_err(|_| "Failed to read downloaded update file.".to_string())?;
    let mut head = [0u8; 64];
    let n = file
        .read(&mut head)
        .map_err(|_| "Failed to read downloaded update file.".to_string())?;
    validate_installer_header(&head[..n], asset_name)?;
    drop(file);

    let actual_hash = sha256_file_hex(path)?;
    if !actual_hash.eq_ignore_ascii_case(expected_sha256) {
        return Err("Downloaded update failed verification.".to_string());
    }
    Ok(())
}

fn build_https_client(timeout: Option<Duration>) -> Result<reqwest::blocking::Client, String> {
    let mut builder = reqwest::blocking::Client::builder()
        .https_only(true)
        .connect_timeout(UPDATE_CONFIG.connect_timeout)
        .user_agent(concat!("Ritepad/", env!("CARGO_PKG_VERSION")));
    if let Some(t) = timeout {
        builder = builder.timeout(t);
    }
    builder
        .build()
        .map_err(|_| "Unable to initialize update check.".to_string())
}

fn classify_release_http_status(status: reqwest::StatusCode) -> Result<bool, String> {
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(false);
    }
    if !status.is_success() {
        return Err("Unable to check for updates right now.".to_string());
    }
    Ok(true)
}

fn fetch_release_outcome(current_version: &str) -> Result<ReleaseCheckOutcome, String> {
    let client = build_https_client(Some(Duration::from_secs(20)))?;
    let response = client
        .get(LATEST_RELEASE_API_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|_| "Unable to check for updates right now. Please check your connection.".to_string())?;

    if !classify_release_http_status(response.status())? {
        clear_pending_cache();
        return Ok(ReleaseCheckOutcome::UpToDate);
    }

    let release_text = response
        .text()
        .map_err(|_| "Unable to read update information.".to_string())?;
    let release: GitHubRelease = serde_json::from_str(&release_text)
        .map_err(|_| "Unable to read update information.".to_string())?;

    if release.draft || release.prerelease {
        clear_pending_cache();
        return Ok(ReleaseCheckOutcome::UpToDate);
    }

    let local_ver = parse_semver(current_version)
        .ok_or_else(|| "Invalid local application version.".to_string())?;
    let remote_ver = parse_semver(&release.tag_name)
        .ok_or_else(|| "Invalid update version metadata.".to_string())?;

    if remote_ver <= local_ver {
        clear_pending_cache();
        return Ok(ReleaseCheckOutcome::UpToDate);
    }

    let asset_name = platform_installer_asset_name();
    let installer_asset = release
        .assets
        .iter()
        .find(|a| a.name == asset_name)
        .ok_or_else(|| "No compatible installer found for this system.".to_string())?;
    validate_download_url(&installer_asset.browser_download_url)?;

    let checksum_asset = release
        .assets
        .iter()
        .find(|a| a.name == CHECKSUM_ASSET_NAME)
        .ok_or_else(|| "Update verification metadata is missing.".to_string())?;
    validate_download_url(&checksum_asset.browser_download_url)?;

    let sums_resp = client
        .get(&checksum_asset.browser_download_url)
        .send()
        .map_err(|_| "Unable to verify update integrity right now.".to_string())?;
    if !sums_resp.status().is_success() {
        return Err("Unable to verify update integrity right now.".to_string());
    }
    let sums_text = sums_resp
        .text()
        .map_err(|_| "Unable to read update verification metadata.".to_string())?;
    let sha256 = parse_sha256_sums(&sums_text, asset_name)
        .ok_or_else(|| "Update verification entry is missing.".to_string())?;

    let priority = classify_priority(
        &release.tag_name,
        release.name.as_deref(),
        release.body.as_deref(),
    );
    let clean_version = clean_version_display(&release.tag_name);
    let release_notes = release
        .body
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let pending = PendingUpdate {
        version: clean_version,
        tag: release.tag_name,
        asset_name: asset_name.to_string(),
        download_url: installer_asset.browser_download_url.clone(),
        sha256,
        expected_size: installer_asset.size,
        priority,
        release_notes,
        is_cached: false,
    };

    if let Ok(cache_path) = pending_cache_path() {
        let _ = write_pending_cache_at(&cache_path, &pending);
    }

    Ok(ReleaseCheckOutcome::UpdateAvailable(pending))
}

/// Checks remote release metadata first, falling back to cached pending metadata only
/// when offline and a verified newer update was previously saved.
pub fn check_for_updates(current_version: &str) -> Result<ReleaseCheckOutcome, String> {
    match fetch_release_outcome(current_version) {
        Ok(outcome) => Ok(outcome),
        Err(remote_err) => {
            if let Ok(cache_path) = pending_cache_path()
                && let Some(cached) = read_pending_cache_at(&cache_path)
                && let (Some(local_ver), Some(cached_ver)) =
                    (parse_semver(current_version), parse_semver(&cached.tag))
                && cached_ver > local_ver
            {
                return Ok(ReleaseCheckOutcome::UpdateAvailable(cached));
            }
            Err(remote_err)
        }
    }
}

/// Downloads, streams, stall-guards, and verifies a pending update into staging storage.
pub fn download_and_verify_update(
    pending: &PendingUpdate,
    mut on_progress: impl FnMut(DownloadProgress),
) -> Result<PathBuf, String> {
    let _guard = try_acquire_update_lock()?;
    validate_download_url(&pending.download_url)?;

    let stage_root = staging_dir()?;
    fs::create_dir_all(&stage_root)
        .map_err(|_| "Could not prepare update folder.".to_string())?;
    cleanup_staging_dir_at(&stage_root);

    let part_path = stage_root.join(format!("{}.part", pending.asset_name));
    let final_path = stage_root.join(&pending.asset_name);

    on_progress(DownloadProgress::Starting);

    let client = build_https_client(None)?;
    let mut resp = client
        .get(&pending.download_url)
        .send()
        .map_err(|_| "Update download failed. Please check your connection.".to_string())?;

    if !resp.status().is_success() {
        return Err("Update download failed. Please try again.".to_string());
    }

    let total_size = resp.content_length().or(pending.expected_size);
    if let Some(total) = total_size
        && total < UPDATE_CONFIG.min_installer_bytes
    {
        return Err("Update file failed size verification.".to_string());
    }

    let result = (|| -> Result<(), String> {
        let mut out = File::create(&part_path)
            .map_err(|_| "Could not create staged update file.".to_string())?;
        let mut buf = [0u8; 32 * 1024];
        let mut downloaded: u64 = 0;
        let mut last_percent: Option<u8> = None;
        let mut last_emit = Instant::now();

        let mut stall_window_start = Instant::now();
        let mut stall_window_bytes: u64 = 0;

        loop {
            let n = resp
                .read(&mut buf)
                .map_err(|_| "Update download interrupted. Please try again.".to_string())?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])
                .map_err(|_| "Failed writing update file to disk.".to_string())?;
            downloaded += n as u64;
            stall_window_bytes += n as u64;

            let window_elapsed = stall_window_start.elapsed();
            if window_elapsed >= UPDATE_CONFIG.stall_timeout {
                let bytes_per_sec = stall_window_bytes / window_elapsed.as_secs().max(1);
                if bytes_per_sec < UPDATE_CONFIG.min_stall_bytes_per_sec {
                    return Err("Update download stalled. Please try again.".to_string());
                }
                stall_window_start = Instant::now();
                stall_window_bytes = 0;
            }

            let percent = match total_size {
                Some(t) if t > 0 => ((downloaded.saturating_mul(100)) / t).min(100) as u8,
                _ => 0,
            };
            if last_percent != Some(percent) || last_emit.elapsed() >= Duration::from_millis(120) {
                on_progress(DownloadProgress::Progress {
                    downloaded,
                    total: total_size,
                    percent,
                });
                last_percent = Some(percent);
                last_emit = Instant::now();
            }
        }

        out.flush()
            .map_err(|_| "Failed writing update file to disk.".to_string())?;
        Ok(())
    })();

    if let Err(err) = result {
        let _ = fs::remove_file(&part_path);
        return Err(err);
    }

    on_progress(DownloadProgress::Verifying);

    let expected_size = total_size.or(pending.expected_size);
    if let Err(err) = validate_downloaded_installer_with_min(
        &part_path,
        &pending.asset_name,
        &pending.sha256,
        expected_size,
        UPDATE_CONFIG.min_installer_bytes,
    ) {
        let _ = fs::remove_file(&part_path);
        return Err(err);
    }

    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    fs::rename(&part_path, &final_path)
        .map_err(|_| "Could not finalize staged update file.".to_string())?;

    on_progress(DownloadProgress::ReadyToInstall(final_path.clone()));
    Ok(final_path)
}

/// Spawns a detached platform installer/replacer and prepares the app to exit cleanly.
pub fn launch_installer_and_prepare_exit(staged_path: &Path) -> Result<(), String> {
    if !staged_path.exists() {
        return Err("Staged update file was not found.".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        std::process::Command::new(staged_path)
            .arg("/S")
            .creation_flags(DETACHED_PROCESS)
            .spawn()
            .map_err(|_| "Could not start the update installer.".to_string())?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let current_exe = std::env::current_exe()
            .map_err(|_| "Could not locate current application bundle.".to_string())?;
        let pid = std::process::id();
        // Walk up from Contents/MacOS/Ritepad to the enclosing `.app` directory, defaulting to /Applications/Ritepad.app
        let app_bundle = current_exe
            .ancestors()
            .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("/Applications/Ritepad.app"));
        let parent_dir = app_bundle
            .parent()
            .unwrap_or_else(|| Path::new("/Applications"));
        let script = r#"
while kill -0 "$1" 2>/dev/null; do sleep 0.2; done
tar -xzf "$2" -C "$3" && open "$4"
"#;
        std::process::Command::new("sh")
            .arg("-c")
            .arg(script)
            .arg("ritepad-updater")
            .arg(pid.to_string())
            .arg(staged_path)
            .arg(parent_dir)
            .arg(&app_bundle)
            .spawn()
            .map_err(|_| "Could not start the update installer.".to_string())?;
        Ok(())
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let current_exe = std::env::current_exe()
            .map_err(|_| "Could not locate current executable.".to_string())?;
        let stage_extract = staged_path
            .parent()
            .unwrap_or_else(|| Path::new("/tmp"))
            .join("extract");
        let pid = std::process::id();
        let script = r#"
while kill -0 "$1" 2>/dev/null; do sleep 0.2; done
rm -rf "$3" && mkdir -p "$3" && tar -xzf "$2" -C "$3" || exit 1
BIN_SRC=$(find "$3" -maxdepth 2 -type f -name "Ritepad" | head -n 1)
if [ -n "$BIN_SRC" ] && cp -f "$BIN_SRC" "$4" 2>/dev/null; then
  chmod +x "$4"
  nohup "$4" >/dev/null 2>&1 &
fi
"#;
        std::process::Command::new("sh")
            .arg("-c")
            .arg(script)
            .arg("ritepad-updater")
            .arg(pid.to_string())
            .arg(staged_path)
            .arg(&stage_extract)
            .arg(&current_exe)
            .spawn()
            .map_err(|_| "Could not start the update installer.".to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_test_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "ritepad-updater-test-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    #[test]
    fn semver_parsing_and_ordering() {
        assert_eq!(
            parse_semver("v1.2.3"),
            Some(SemVer {
                major: 1,
                minor: 2,
                patch: 3
            })
        );
        assert_eq!(
            parse_semver("v1.2.3-critical"),
            Some(SemVer {
                major: 1,
                minor: 2,
                patch: 3
            })
        );
        assert_eq!(
            parse_semver("2.0"),
            Some(SemVer {
                major: 2,
                minor: 0,
                patch: 0
            })
        );
        assert!(parse_semver("v1.2.0-blocking") > parse_semver("1.1.9"));
        assert!(parse_semver("v1.2.0-critical") == parse_semver("1.2.0"));
        assert_eq!(parse_semver("invalid"), None);
    }

    #[test]
    fn clean_version_display_strips_v_and_priority_tags() {
        assert_eq!(clean_version_display("v0.2.0"), "0.2.0");
        assert_eq!(clean_version_display("v1.4.2-critical"), "1.4.2");
        assert_eq!(clean_version_display("v1.4.2-blocking"), "1.4.2");
        assert_eq!(clean_version_display("2.0.1+build7"), "2.0.1");
    }

    #[test]
    fn classify_priority_detects_blocking_releases() {
        assert_eq!(
            classify_priority("v0.2.0", Some("Ritepad 0.2.0"), None),
            UpdatePriority::Standard
        );
        assert_eq!(
            classify_priority("v0.2.0-critical", None, None),
            UpdatePriority::Blocking
        );
        assert_eq!(
            classify_priority("v0.2.0-blocking", None, None),
            UpdatePriority::Blocking
        );
        assert_eq!(
            classify_priority("v0.2.0-force", None, None),
            UpdatePriority::Blocking
        );
        assert_eq!(
            classify_priority("v0.2.0", Some("Security Hotfix [critical]"), None),
            UpdatePriority::Blocking
        );
        assert_eq!(
            classify_priority("v0.2.0", None, Some("Mandatory release [blocking]")),
            UpdatePriority::Blocking
        );
    }

    #[test]
    fn validate_download_url_enforces_pinned_https_prefix_and_no_traversal() {
        assert!(validate_download_url(
            "https://github.com/Venkateshwar-T/Ritepad/releases/download/v0.2.0/Ritepad-windows-x86_64-Setup.exe"
        )
        .is_ok());

        assert!(validate_download_url(
            "http://github.com/Venkateshwar-T/Ritepad/releases/download/v0.2.0/Ritepad-windows-x86_64-Setup.exe"
        )
        .is_err());
        assert!(validate_download_url(
            "https://github.com/EvilOrg/Ritepad/releases/download/v0.2.0/Ritepad-windows-x86_64-Setup.exe"
        )
        .is_err());
        assert!(validate_download_url(
            "https://github.com/Venkateshwar-T/Ritepad/releases/download/../other/file.exe"
        )
        .is_err());
        assert!(validate_download_url(
            "https://github.com/Venkateshwar-T/Ritepad/releases/download/v0.2.0/file.exe?token=abc"
        )
        .is_err());
        assert!(validate_download_url(
            "https://github.com/Venkateshwar-T/Ritepad/releases/download/v0.2.0/user@evil.exe"
        )
        .is_err());
    }

    #[test]
    fn parse_sha256_sums_handles_standard_and_relative_formats() {
        let sample = "\
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  Ritepad-windows-x86_64-Setup.exe\n\
fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210 *./dist/Ritepad-macos-universal.app.tar.gz\n";

        assert_eq!(
            parse_sha256_sums(sample, "Ritepad-windows-x86_64-Setup.exe").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(
            parse_sha256_sums(sample, "Ritepad-macos-universal.app.tar.gz").as_deref(),
            Some("fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210")
        );
        assert_eq!(parse_sha256_sums(sample, "Ritepad-linux-x86_64.tar.gz"), None);
    }

    #[test]
    fn validate_downloaded_installer_checks_magic_size_and_sha256() {
        let dir = unique_test_dir("installer-check");
        let exe_path = dir.join("Ritepad-windows-x86_64-Setup.exe");
        let mut payload = b"MZ\x90\x00".to_vec();
        payload.resize(2048, 0x41);
        fs::write(&exe_path, &payload).expect("write fake PE");

        let expected_hash = sha256_file_hex(&exe_path).expect("hash fake PE");

        assert!(validate_downloaded_installer_with_min(
            &exe_path,
            "Ritepad-windows-x86_64-Setup.exe",
            &expected_hash,
            Some(2048),
            1024,
        )
        .is_ok());

        // Wrong checksum rejected
        assert!(validate_downloaded_installer_with_min(
            &exe_path,
            "Ritepad-windows-x86_64-Setup.exe",
            &"f".repeat(64),
            Some(2048),
            1024,
        )
        .is_err());

        // Below minimum size rejected
        assert!(validate_downloaded_installer_with_min(
            &exe_path,
            "Ritepad-windows-x86_64-Setup.exe",
            &expected_hash,
            Some(2048),
            4096,
        )
        .is_err());

        // HTML error page disguised as .exe rejected even with matching hash
        let html_path = dir.join("bad.exe");
        let html_bytes = b"<!DOCTYPE html><html>Rate limited</html>".to_vec();
        fs::write(&html_path, &html_bytes).expect("write html");
        let html_hash = sha256_file_hex(&html_path).expect("hash html");
        assert!(validate_downloaded_installer_with_min(
            &html_path,
            "Ritepad-windows-x86_64-Setup.exe",
            &html_hash,
            None,
            1,
        )
        .is_err());

        // Valid gzip header on tar.gz passes
        assert!(validate_installer_header(&[0x1f, 0x8b, 0x08, 0x00], "Ritepad-linux-x86_64.tar.gz").is_ok());

        cleanup_staging_dir_at(&dir);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pending_cache_roundtrip_and_staging_cleanup() {
        let dir = unique_test_dir("cache");
        let cache_file = dir.join("pending_update.json");
        let staging = dir.join("staging");
        fs::create_dir_all(&staging).expect("mkdir staging");
        fs::write(staging.join("stale.part"), b"partial").expect("write stale");

        let pending = PendingUpdate {
            version: "0.2.0".to_string(),
            tag: "v0.2.0".to_string(),
            asset_name: "Ritepad-windows-x86_64-Setup.exe".to_string(),
            download_url: "https://github.com/Venkateshwar-T/Ritepad/releases/download/v0.2.0/Ritepad-windows-x86_64-Setup.exe".to_string(),
            sha256: "a".repeat(64),
            expected_size: Some(4_200_000),
            priority: UpdatePriority::Standard,
            release_notes: Some("Bug fixes".to_string()),
            is_cached: false,
        };

        write_pending_cache_at(&cache_file, &pending).expect("write cache");
        let loaded = read_pending_cache_at(&cache_file).expect("read cache");
        assert!(loaded.is_cached);
        assert_eq!(loaded.version, "0.2.0");
        assert_eq!(loaded.sha256, "a".repeat(64));

        cleanup_staging_dir_at(&staging);
        assert_eq!(fs::read_dir(&staging).expect("read staging").count(), 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn release_http_status_treats_not_found_as_no_releases_yet() {
        assert_eq!(classify_release_http_status(reqwest::StatusCode::OK), Ok(true));
        assert_eq!(
            classify_release_http_status(reqwest::StatusCode::NOT_FOUND),
            Ok(false)
        );
        assert!(classify_release_http_status(reqwest::StatusCode::INTERNAL_SERVER_ERROR).is_err());
        assert!(classify_release_http_status(reqwest::StatusCode::FORBIDDEN).is_err());
    }
}
