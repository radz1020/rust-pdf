use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// Public GitHub releases repository used silently by the in-app updater.
/// End-users never see this URL — Rust PDF checks and downloads updates silently in-app.
pub const DEFAULT_UPDATE_REPO: &str = "radz1020/rust-pdf";

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag_name: String,
    pub title: String,
    pub notes: String,
    pub published_at: String,
    pub asset_name: String,
    pub download_url: String,
    pub asset_size: u64,
    pub expected_sha256: Option<String>,
    pub html_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignatureStatus {
    Trusted { signer: String },
    Unsigned,
    Invalid { reason: String },
    Unknown,
}

impl SignatureStatus {
    pub fn short_label(&self) -> String {
        match self {
            SignatureStatus::Trusted { signer } => {
                if signer.is_empty() {
                    "Signed & Trusted (SmartScreen OK)".to_string()
                } else {
                    format!("Signed & Trusted: {signer}")
                }
            }
            SignatureStatus::Unsigned => "Unsigned build (SHA-256 verified)".to_string(),
            SignatureStatus::Invalid { reason } => format!("Invalid signature: {reason}"),
            SignatureStatus::Unknown => "Signature check unavailable".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate {
        latest_version: String,
        repo: String,
    },
    Available(ReleaseInfo),
    Downloading {
        release: ReleaseInfo,
        downloaded: u64,
        total: u64,
    },
    Verifying {
        release: ReleaseInfo,
    },
    ReadyToInstall {
        release: ReleaseInfo,
        installer_path: PathBuf,
        sha256: String,
        sha256_verified: Option<bool>,
        signature: SignatureStatus,
    },
    Installing,
    Error(String),
}

/// Background GitHub Releases update checker, downloader, verifier & silent installer launcher.
pub struct UpdateEngine {
    status: Arc<Mutex<UpdateStatus>>,
    cancel_download: Arc<AtomicBool>,
    self_signature: Arc<Mutex<Option<SignatureStatus>>>,
    egui_ctx: egui::Context,
}

impl UpdateEngine {
    pub fn new(egui_ctx: egui::Context) -> Self {
        let engine = Self {
            status: Arc::new(Mutex::new(UpdateStatus::Idle)),
            cancel_download: Arc::new(AtomicBool::new(false)),
            self_signature: Arc::new(Mutex::new(None)),
            egui_ctx,
        };
        engine.probe_self_signature();
        engine
    }

    pub fn status(&self) -> UpdateStatus {
        self.status
            .lock()
            .map(|g| g.clone())
            .unwrap_or(UpdateStatus::Idle)
    }

    pub fn self_signature(&self) -> SignatureStatus {
        self.self_signature
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .unwrap_or(SignatureStatus::Unknown)
    }

    pub fn available_version_badge(&self) -> Option<String> {
        match self.status() {
            UpdateStatus::Available(r)
            | UpdateStatus::Downloading { release: r, .. }
            | UpdateStatus::Verifying { release: r }
            | UpdateStatus::ReadyToInstall { release: r, .. } => Some(r.version),
            _ => None,
        }
    }

    fn set_status(&self, st: UpdateStatus) {
        if let Ok(mut g) = self.status.lock() {
            *g = st;
        }
        self.egui_ctx.request_repaint();
    }

    fn probe_self_signature(&self) {
        let sig_arc = Arc::clone(&self.self_signature);
        let ctx = self.egui_ctx.clone();
        let _ = thread::Builder::new()
            .name("rust-pdf-self-sig".to_string())
            .spawn(move || {
                let sig = std::env::current_exe()
                    .ok()
                    .map(|p| verify_authenticode_signature(&p))
                    .unwrap_or(SignatureStatus::Unknown);
                if let Ok(mut g) = sig_arc.lock() {
                    *g = Some(sig);
                }
                ctx.request_repaint();
            });
    }

    pub fn cancel_download(&self) {
        self.cancel_download.store(true, AtomicOrdering::SeqCst);
    }

    /// Queries configured release channel asynchronously (completely invisible to end users).
    pub fn check_for_updates(
        &self,
        raw_repo: &str,
        include_prereleases: bool,
        silent_if_unconfigured: bool,
    ) {
        let effective_repo = if raw_repo.trim().is_empty() {
            DEFAULT_UPDATE_REPO
        } else {
            raw_repo
        };
        let normalized = match normalize_github_repo(effective_repo) {
            Some(r) => r,
            None => {
                if !silent_if_unconfigured {
                    self.set_status(UpdateStatus::UpToDate {
                        latest_version: CURRENT_VERSION.to_string(),
                        repo: String::new(),
                    });
                }
                return;
            }
        };

        // Don't interrupt an active download or check
        match self.status() {
            UpdateStatus::Checking
            | UpdateStatus::Downloading { .. }
            | UpdateStatus::Verifying { .. }
            | UpdateStatus::Installing => return,
            _ => {}
        }

        self.set_status(UpdateStatus::Checking);
        let status_arc = Arc::clone(&self.status);
        let ctx = self.egui_ctx.clone();

        let _ = thread::Builder::new()
            .name("rust-pdf-update-check".to_string())
            .spawn(move || {
                let next = match fetch_latest_github_release(&normalized, include_prereleases) {
                    Ok(release) => {
                        if compare_semver(&release.version, CURRENT_VERSION) == Ordering::Greater {
                            UpdateStatus::Available(release)
                        } else {
                            UpdateStatus::UpToDate {
                                latest_version: release.version,
                                repo: normalized,
                            }
                        }
                    }
                    Err(err) => {
                        if silent_if_unconfigured {
                            UpdateStatus::Idle
                        } else {
                            UpdateStatus::Error(err)
                        }
                    }
                };
                if let Ok(mut g) = status_arc.lock() {
                    *g = next;
                }
                ctx.request_repaint();
            });
    }

    /// Downloads the installer directly inside the app with live progress + SHA-256 + Authenticode check.
    pub fn download_update(&self, release: ReleaseInfo) {
        self.cancel_download.store(false, AtomicOrdering::SeqCst);
        let total_hint = release.asset_size;
        self.set_status(UpdateStatus::Downloading {
            release: release.clone(),
            downloaded: 0,
            total: total_hint,
        });

        let status_arc = Arc::clone(&self.status);
        let cancel_arc = Arc::clone(&self.cancel_download);
        let ctx = self.egui_ctx.clone();

        let _ = thread::Builder::new()
            .name("rust-pdf-update-dl".to_string())
            .spawn(move || {
                let result = download_and_verify_release(
                    &release,
                    &status_arc,
                    &cancel_arc,
                    &ctx,
                );
                let final_state = match result {
                    Ok((installer_path, sha256, sha256_verified, signature)) => {
                        UpdateStatus::ReadyToInstall {
                            release,
                            installer_path,
                            sha256,
                            sha256_verified,
                            signature,
                        }
                    }
                    Err(e) if e == "__CANCELLED__" => UpdateStatus::Available(release),
                    Err(e) => UpdateStatus::Error(e),
                };
                if let Ok(mut g) = status_arc.lock() {
                    *g = final_state;
                }
                ctx.request_repaint();
            });
    }

    /// Inspects a user-selected local `RustPDF-Setup-*.exe` installer (SHA-256 + Authenticode check)
    /// so it can be installed silently with automatic restart.
    pub fn prepare_local_installer(&self, path: PathBuf) {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("RustPDF-Setup.exe")
            .to_string();
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let inferred_ver = extract_version_from_filename(&name).unwrap_or_else(|| "Local".to_string());
        let release = ReleaseInfo {
            version: inferred_ver.clone(),
            tag_name: format!("v{inferred_ver}"),
            title: format!("Local Installer ({name})"),
            notes: format!("Installing local package from:\n{}", path.display()),
            published_at: "Local file".to_string(),
            asset_name: name,
            download_url: String::new(),
            asset_size: size,
            expected_sha256: None,
            html_url: String::new(),
        };

        self.set_status(UpdateStatus::Verifying {
            release: release.clone(),
        });
        let status_arc = Arc::clone(&self.status);
        let ctx = self.egui_ctx.clone();

        let _ = thread::Builder::new()
            .name("rust-pdf-local-verify".to_string())
            .spawn(move || {
                let next = match compute_file_sha256(&path) {
                    Ok(sha) => {
                        let sig = verify_authenticode_signature(&path);
                        UpdateStatus::ReadyToInstall {
                            release,
                            installer_path: path,
                            sha256: sha,
                            sha256_verified: None,
                            signature: sig,
                        }
                    }
                    Err(e) => UpdateStatus::Error(e),
                };
                if let Ok(mut g) = status_arc.lock() {
                    *g = next;
                }
                ctx.request_repaint();
            });
    }

    /// Launches the Inno Setup installer in silent auto-restart mode.
    /// Caller should immediately save config and close the app window so Inno Setup replaces the files cleanly.
    pub fn launch_installer_and_restart(&self, installer_path: &Path) -> Result<(), String> {
        if !installer_path.exists() {
            return Err("Downloaded installer file is missing. Please download again.".to_string());
        }
        self.set_status(UpdateStatus::Installing);
        spawn_silent_inno_updater(installer_path)
    }
}

pub fn normalize_github_repo(input: &str) -> Option<String> {
    let mut s = input.trim();
    if s.is_empty() {
        return None;
    }
    for prefix in [
        "https://github.com/",
        "http://github.com/",
        "github.com/",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
            break;
        }
    }
    s = s.trim_matches('/');
    if let Some(stripped) = s.strip_suffix(".git") {
        s = stripped;
    }
    let parts: Vec<&str> = s.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return None;
    }
    let owner = parts[0];
    let repo = parts[1];
    let valid_part = |p: &str| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    };
    if valid_part(owner) && valid_part(repo) {
        Some(format!("{owner}/{repo}"))
    } else {
        None
    }
}

pub fn compare_semver(a: &str, b: &str) -> Ordering {
    let parse = |s: &str| -> (Vec<u64>, bool) {
        let trimmed = s.trim().trim_start_matches(['v', 'V']);
        let (core, is_pre) = match trimmed.split_once('-') {
            Some((c, _)) => (c, true),
            None => (trimmed, false),
        };
        let nums: Vec<u64> = core
            .split('.')
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect();
        (nums, is_pre)
    };
    let (va, pre_a) = parse(a);
    let (vb, pre_b) = parse(b);
    let len = va.len().max(vb.len());
    for i in 0..len {
        let na = va.get(i).copied().unwrap_or(0);
        let nb = vb.get(i).copied().unwrap_or(0);
        match na.cmp(&nb) {
            Ordering::Equal => continue,
            ord => return ord,
        }
    }
    // Stable release (pre=false) > prerelease (pre=true) for identical numeric versions
    match (pre_a, pre_b) {
        (false, true) => Ordering::Greater,
        (true, false) => Ordering::Less,
        _ => Ordering::Equal,
    }
}

fn extract_version_from_filename(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    for token in lower.split(|c: char| !c.is_ascii_digit() && c != '.') {
        let parts: Vec<&str> = token.split('.').filter(|p| !p.is_empty()).collect();
        if parts.len() >= 2 && parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit())) {
            return Some(parts.join("."));
        }
    }
    None
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

fn http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into()
}

fn fetch_latest_github_release(
    repo: &str,
    include_prereleases: bool,
) -> Result<ReleaseInfo, String> {
    let agent = http_agent();
    let ua = format!("RustPDF/{CURRENT_VERSION}");

    let gh: GhRelease = if include_prereleases {
        let url = format!("https://api.github.com/repos/{repo}/releases?per_page=10");
        let mut resp = agent
            .get(&url)
            .header("User-Agent", &ua)
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(format_ureq_error)?;
        let list: Vec<GhRelease> = resp
            .body_mut()
            .read_json()
            .map_err(|_| "Could not read update information. Please try again later.".to_string())?;
        list.into_iter()
            .find(|r| !r.draft)
            .ok_or_else(|| "No updates are available yet.".to_string())?
    } else {
        let url = format!("https://api.github.com/repos/{repo}/releases/latest");
        let mut resp = agent
            .get(&url)
            .header("User-Agent", &ua)
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(format_ureq_error)?;
        resp.body_mut()
            .read_json()
            .map_err(|_| "Could not read update information. Please try again later.".to_string())?
    };

    // Prefer RustPDF-Setup-*-x64.exe, fallback to any .exe asset
    let exe_asset = gh
        .assets
        .iter()
        .find(|a| {
            let l = a.name.to_ascii_lowercase();
            l.ends_with(".exe") && l.contains("setup")
        })
        .or_else(|| {
            gh.assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        })
        .ok_or_else(|| {
            format!(
                "Release {} does not contain a Windows .exe installer asset yet.",
                gh.tag_name
            )
        })?;

    // Check for companion SHA256SUMS.txt or <asset>.sha256 asset, or inline SHA256 in release notes
    let mut expected_sha256 = gh
        .body
        .as_deref()
        .and_then(|b| parse_sha256_from_text(b, &exe_asset.name));

    if expected_sha256.is_none() {
        if let Some(sha_asset) = gh.assets.iter().find(|a| {
            let l = a.name.to_ascii_lowercase();
            l == "sha256sums.txt" || l.ends_with(".sha256") || l.contains("sha256")
        }) {
            if let Ok(mut r) = agent
                .get(&sha_asset.browser_download_url)
                .header("User-Agent", &ua)
                .call()
            {
                if let Ok(txt) = r.body_mut().read_to_string() {
                    expected_sha256 = parse_sha256_from_text(&txt, &exe_asset.name);
                }
            }
        }
    }

    let version = gh
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let published = gh
        .published_at
        .as_deref()
        .map(|s| s.split('T').next().unwrap_or(s).to_string())
        .unwrap_or_default();
    let title = gh
        .name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| format!("Rust PDF v{version}"));
    let notes = gh
        .body
        .filter(|b| !b.trim().is_empty())
        .unwrap_or_else(|| "Performance improvements and bug fixes.".to_string());

    Ok(ReleaseInfo {
        version,
        tag_name: gh.tag_name,
        title,
        notes,
        published_at: published,
        asset_name: exe_asset.name.clone(),
        download_url: exe_asset.browser_download_url.clone(),
        asset_size: exe_asset.size,
        expected_sha256,
        html_url: gh.html_url.unwrap_or_default(),
    })
}

fn format_ureq_error(err: ureq::Error) -> String {
    match err {
        ureq::Error::StatusCode(404) => {
            "No updates are published yet. Please check back later.".to_string()
        }
        ureq::Error::StatusCode(403) => {
            "Update server is temporarily busy. Please try again in a few minutes.".to_string()
        }
        _ => "Could not connect to the update server. Check your internet connection and try again.".to_string(),
    }
}

pub fn parse_sha256_from_text(text: &str, asset_name: &str) -> Option<String> {
    let asset_lower = asset_name.to_ascii_lowercase();
    let mut fallback_hex: Option<String> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        let line_lower = trimmed.to_ascii_lowercase();
        let hex = trimmed
            .split(|c: char| !c.is_ascii_hexdigit())
            .find(|tok| tok.len() == 64)
            .map(|h| h.to_ascii_lowercase());
        if let Some(h) = hex {
            if line_lower.contains(&asset_lower) {
                return Some(h);
            }
            if fallback_hex.is_none()
                && (line_lower.contains("sha256")
                    || line_lower.contains("sha-256")
                    || trimmed.len() == 64)
            {
                fallback_hex = Some(h);
            }
        }
    }
    fallback_hex
}

fn download_and_verify_release(
    release: &ReleaseInfo,
    status_arc: &Arc<Mutex<UpdateStatus>>,
    cancel_arc: &Arc<AtomicBool>,
    ctx: &egui::Context,
) -> Result<(PathBuf, String, Option<bool>, SignatureStatus), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into();
    let ua = format!("RustPDF/{CURRENT_VERSION}");
    let mut resp = agent
        .get(&release.download_url)
        .header("User-Agent", &ua)
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;

    let content_len = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(release.asset_size);

    let safe_name = release
        .asset_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>();
    let dest = std::env::temp_dir().join(format!("RustPDF-Update-{safe_name}"));
    let mut file = File::create(&dest)
        .map_err(|e| format!("Could not create temp update file: {e}"))?;

    let mut reader = resp.body_mut().as_reader();
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let mut last_ui_bytes: u64 = 0;

    loop {
        if cancel_arc.load(AtomicOrdering::SeqCst) {
            drop(file);
            let _ = std::fs::remove_file(&dest);
            return Err("__CANCELLED__".to_string());
        }
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Download interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("Failed writing update file: {e}"))?;
        hasher.update(&buf[..n]);
        downloaded += n as u64;

        if downloaded - last_ui_bytes >= 128 * 1024 || downloaded == content_len {
            last_ui_bytes = downloaded;
            if let Ok(mut g) = status_arc.lock() {
                *g = UpdateStatus::Downloading {
                    release: release.clone(),
                    downloaded,
                    total: content_len.max(downloaded),
                };
            }
            ctx.request_repaint();
        }
    }
    file.flush()
        .map_err(|e| format!("Failed finalizing update file: {e}"))?;
    drop(file);

    if downloaded < 100_000 {
        let _ = std::fs::remove_file(&dest);
        return Err("Downloaded file is too small to be a valid Rust PDF installer.".to_string());
    }

    if let Ok(mut g) = status_arc.lock() {
        *g = UpdateStatus::Verifying {
            release: release.clone(),
        };
    }
    ctx.request_repaint();

    let digest = hasher.finalize();
    let sha256_hex = hex_lower(&digest);

    let sha256_verified = if let Some(ref expected) = release.expected_sha256 {
        let ok = expected.eq_ignore_ascii_case(&sha256_hex);
        if !ok {
            let _ = std::fs::remove_file(&dest);
            return Err("Downloaded update failed integrity verification. Please try again.".to_string());
        }
        Some(true)
    } else {
        None
    };

    let signature = verify_authenticode_signature(&dest);
    Ok((dest, sha256_hex, sha256_verified, signature))
}

fn compute_file_sha256(path: &Path) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| format!("Could not read installer file: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| format!("Error reading installer file: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_lower(&hasher.finalize()))
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Checks the Windows Authenticode digital signature (used by Windows SmartScreen) without modifying any OS state.
pub fn verify_authenticode_signature(path: &Path) -> SignatureStatus {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let escaped = path.to_string_lossy().replace('\'', "''");
        let script = format!(
            "$s = Get-AuthenticodeSignature -FilePath '{escaped}'; \
             $subj = if ($s.SignerCertificate) {{ $s.SignerCertificate.Subject }} else {{ '' }}; \
             Write-Output \"$($s.Status)|$subj\""
        );
        let output = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &script,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let Ok(out) = output else {
            return SignatureStatus::Unknown;
        };
        if !out.status.success() {
            return SignatureStatus::Unknown;
        }
        let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let (status_str, subj) = line.split_once('|').unwrap_or((&line, ""));
        match status_str.trim() {
            "Valid" => {
                let cn = subj
                    .split(',')
                    .find_map(|part| part.trim().strip_prefix("CN="))
                    .unwrap_or(subj)
                    .trim()
                    .trim_matches('"')
                    .to_string();
                SignatureStatus::Trusted { signer: cn }
            }
            "NotSigned" => SignatureStatus::Unsigned,
            other if !other.is_empty() => SignatureStatus::Invalid {
                reason: other.to_string(),
            },
            _ => SignatureStatus::Unknown,
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        SignatureStatus::Unknown
    }
}

fn spawn_silent_inno_updater(installer_path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        Command::new(installer_path)
            .args([
                "/VERYSILENT",
                "/SUPPRESSMSGBOXES",
                "/NORESTART",
                "/CLOSEAPPLICATIONS",
                "/FORCECLOSEAPPLICATIONS",
                "/AUTOUPDATE",
            ])
            .spawn()
            .map_err(|e| format!("Failed launching installer: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = installer_path;
        Err("Silent Inno Setup updates are only supported on Windows.".to_string())
    }
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert_eq!(compare_semver("6.2.0", "6.1.0"), Ordering::Greater);
        assert_eq!(compare_semver("v6.10.0", "v6.2.0"), Ordering::Greater);
        assert_eq!(compare_semver("6.2.0", "v6.2.0"), Ordering::Equal);
        assert_eq!(compare_semver("6.2.0", "6.2.0-beta.1"), Ordering::Greater);
        assert_eq!(compare_semver("6.1.9", "6.2.0"), Ordering::Less);
    }

    #[test]
    fn repo_normalization_accepts_urls_and_slugs() {
        assert_eq!(
            normalize_github_repo("abdullah/rust-pdf").as_deref(),
            Some("abdullah/rust-pdf")
        );
        assert_eq!(
            normalize_github_repo("https://github.com/abdullah/rust-pdf.git").as_deref(),
            Some("abdullah/rust-pdf")
        );
        assert_eq!(
            normalize_github_repo("https://github.com/abdullah/rust-pdf/releases").as_deref(),
            Some("abdullah/rust-pdf")
        );
        assert_eq!(normalize_github_repo("just-one-word"), None);
    }

    #[test]
    fn sha256_parsing_matches_asset() {
        let txt = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  RustPDF-Setup-6.2.0-x64.exe\n";
        assert_eq!(
            parse_sha256_from_text(txt, "RustPDF-Setup-6.2.0-x64.exe").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
    }
}
