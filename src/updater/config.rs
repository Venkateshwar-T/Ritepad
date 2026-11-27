//! Centralized single-source-of-truth configuration for the in-app auto-updater.

use std::time::Duration;

/// Pinned source repository (`OWNER/REPO`) used for both API queries and download allowlisting.
pub const GITHUB_REPO: &str = "Venkateshwar-T/Ritepad";

/// Allowed prefix for release binary downloads (no CDN or third-party domains allowed).
pub const ALLOWED_DOWNLOAD_PREFIX: &str =
    "https://github.com/Venkateshwar-T/Ritepad/releases/download/";

/// Release API URL derived directly from [`GITHUB_REPO`].
pub const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/Venkateshwar-T/Ritepad/releases/latest";

/// Checksums file uploaded alongside every release.
pub const CHECKSUM_ASSET_NAME: &str = "SHA256SUMS.txt";

/// Visual presentation style for standard (non-blocking) updates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StandardUiStyle {
    Banner,
    Toast,
    Modal,
}

/// Copy verbosity mode for standard updates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StandardCopyMode {
    Simple,
    Value,
}

/// Visual presentation style for critical (blocking) updates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockingUiStyle {
    Modal,
    FullPage,
}

/// Centralized copy strings for all update states (never mentions GitHub or servers).
#[derive(Clone, Copy, Debug)]
pub struct UpdateCopy {
    pub simple_banner_text: &'static str,
    pub value_fallback_text: &'static str,
    pub blocking_headline: &'static str,
    pub blocking_body: &'static str,
    pub update_button_label: &'static str,
    pub update_now_button_label: &'static str,
    pub later_button_label: &'static str,
    pub retry_button_label: &'static str,
}

impl UpdateCopy {
    pub fn standard_headline(self, version: &str) -> String {
        format!("Update v{version} Available")
    }

    pub fn downloading_label(self, version: &str, percent: u8) -> String {
        format!("Downloading v{version}... {}%", percent.min(100))
    }
}

/// Global update UI & transport configuration.
#[derive(Clone, Copy, Debug)]
pub struct UpdateConfig {
    pub standard_ui_style: StandardUiStyle,
    pub standard_copy_mode: StandardCopyMode,
    pub blocking_ui_style: BlockingUiStyle,
    pub connect_timeout: Duration,
    pub stall_timeout: Duration,
    pub min_stall_bytes_per_sec: u64,
    pub min_installer_bytes: u64,
    pub copy: UpdateCopy,
}

pub const UPDATE_CONFIG: UpdateConfig = UpdateConfig {
    standard_ui_style: StandardUiStyle::Banner,
    standard_copy_mode: StandardCopyMode::Simple,
    blocking_ui_style: BlockingUiStyle::Modal,
    connect_timeout: Duration::from_secs(15),
    stall_timeout: Duration::from_secs(30),
    min_stall_bytes_per_sec: 1024,
    min_installer_bytes: 1_000_000,
    copy: UpdateCopy {
        simple_banner_text: "A new version is available. Update to install.",
        value_fallback_text: "Update available with performance improvements and bug fixes.",
        blocking_headline: "Update Required",
        blocking_body: "To continue using Ritepad, please update to the latest version. This update includes essential security and stability improvements.",
        update_button_label: "Update",
        update_now_button_label: "Update now",
        later_button_label: "Remind me later",
        retry_button_label: "Retry",
    },
};

/// Returns the expected release asset filename for the current OS architecture.
pub fn platform_installer_asset_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "Ritepad-windows-x86_64-Setup.exe"
    } else if cfg!(target_os = "macos") {
        "Ritepad-macos-universal.app.tar.gz"
    } else {
        "Ritepad-linux-x86_64.tar.gz"
    }
}
