//! Self-update checker & SHA-256 verified installer against GitHub Releases.

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;

const RELEASES_LATEST_API: &str =
    "https://api.github.com/repos/EduardoJGilA/Rustmius/releases/latest";
const USER_AGENT: &str = concat!("Rustmius/", env!("CARGO_PKG_VERSION"));

/// Effective version of this build: `RUSTMIUS_VERSION` (injected by CI) or `CARGO_PKG_VERSION`.
pub fn current_version() -> &'static str {
    let raw = option_env!("RUSTMIUS_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
    raw.strip_prefix('v').unwrap_or(raw)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallOutcome {
    /// External installer or folder was opened; current process can keep running.
    Launched,
    /// Detached updater script is waiting for this process to exit before replacing and relaunching.
    RestartRequired,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub tag: String,
    pub html_url: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub sha256sums_url: Option<String>,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

pub fn parse_semver(v: &str) -> Option<(u64, u64, u64)> {
    let trimmed = v.trim().strip_prefix('v').unwrap_or(v.trim());
    let core = trimmed.split('-').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer(remote: &str, local: &str) -> bool {
    match (parse_semver(remote), parse_semver(local)) {
        (Some(r), Some(l)) => r > l,
        _ => false,
    }
}

pub fn default_platform_asset() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "rustmius-windows-x86_64-setup.exe"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "rustmius-macos-aarch64.app.zip"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "rustmius-macos-x86_64.app.zip"
    }
    #[cfg(target_os = "android")]
    {
        "rustmius-android-arm64.apk"
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "rustmius-aarch64"
    }
    #[cfg(all(target_os = "linux", not(target_arch = "aarch64")))]
    {
        "rustmius-x86_64"
    }
}

pub async fn check_for_update(current: &str, platform_asset: &str) -> Result<Option<UpdateInfo>> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent(USER_AGENT)
        .build()?;
    let resp = client
        .get(RELEASES_LATEST_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .context("Could not reach GitHub Releases")?;
    if !resp.status().is_success() {
        bail!("GitHub Releases returned HTTP {}", resp.status());
    }
    let rel: GhRelease = resp.json().await.context("Invalid release JSON")?;
    if !is_newer(&rel.tag_name, current) {
        return Ok(None);
    }

    let version = rel
        .tag_name
        .strip_prefix('v')
        .unwrap_or(&rel.tag_name)
        .to_string();
    let asset = find_platform_asset(&rel.assets, platform_asset);
    let sums = rel.assets.iter().find(|a| a.name == "SHA256SUMS.txt");

    Ok(Some(UpdateInfo {
        version,
        tag: rel.tag_name,
        html_url: rel.html_url,
        asset_name: asset.map(|a| a.name.clone()),
        asset_url: asset.map(|a| a.browser_download_url.clone()),
        sha256sums_url: sums.map(|a| a.browser_download_url.clone()),
    }))
}

pub fn parse_expected_sha256(sums_text: &str, asset_name: &str) -> Option<String> {
    for line in sums_text.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else { continue };
        let Some(name) = parts.next() else { continue };
        let clean = name.trim_start_matches('*');
        if clean == asset_name && hash.len() == 64 {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub async fn download_and_verify(info: &UpdateInfo, dest_dir: &Path) -> Result<PathBuf> {
    let (Some(name), Some(url)) = (&info.asset_name, &info.asset_url) else {
        bail!("No installer asset found in release {}", info.tag);
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(180))
        .user_agent(USER_AGENT)
        .build()?;

    let bytes = client
        .get(url)
        .send()
        .await
        .context("Download failed")?
        .error_for_status()
        .context("Download returned HTTP error")?
        .bytes()
        .await
        .context("Failed reading downloaded installer")?;

    if let Some(sums_url) = &info.sha256sums_url
        && let Ok(resp) = client.get(sums_url).send().await
        && resp.status().is_success()
        && let Ok(text) = resp.text().await
        && let Some(expected) = parse_expected_sha256(&text, name)
    {
        let actual = sha256_hex(&bytes);
        if actual != expected {
            bail!("SHA-256 verification failed for {name}");
        }
    }

    std::fs::create_dir_all(dest_dir)?;
    let path = dest_dir.join(name);
    std::fs::write(&path, &bytes).with_context(|| format!("Failed writing {}", path.display()))?;
    Ok(path)
}

fn find_platform_asset<'a>(assets: &'a [GhAsset], platform_asset: &str) -> Option<&'a GhAsset> {
    if let Some(exact) = assets.iter().find(|a| a.name == platform_asset) {
        return Some(exact);
    }
    if let Some(prefix) = platform_asset.strip_suffix(".app.zip") {
        let dmg = format!("{prefix}.dmg");
        return assets.iter().find(|a| a.name == dmg);
    }
    None
}

/// Given the path to an executable inside a macOS `.app` bundle, returns the `.app` directory.
pub fn macos_bundle_from_exe_path(exe: &Path) -> Option<PathBuf> {
    exe.ancestors()
        .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
        .map(Path::to_path_buf)
}

#[cfg(not(target_os = "android"))]
pub fn launch_installer(file: &Path) -> Result<InstallOutcome> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new(file)
            .arg("/SILENT")
            .spawn()
            .with_context(|| format!("Failed to launch {}", file.display()))?;
        Ok(InstallOutcome::Launched)
    }
    #[cfg(target_os = "macos")]
    {
        let staging = std::env::temp_dir().join(format!("rustmius-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging)?;

        let is_dmg = file
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("dmg"));

        if is_dmg {
            let mount_dir = staging.join("dmg-mount");
            std::fs::create_dir_all(&mount_dir)?;
            let attach = std::process::Command::new("hdiutil")
                .args(["attach", "-nobrowse", "-quiet", "-mountpoint"])
                .arg(&mount_dir)
                .arg(file)
                .status()
                .context("Failed to mount update .dmg")?;
            if !attach.success() {
                bail!("hdiutil failed to mount update .dmg");
            }
            let copy_res = std::process::Command::new("ditto")
                .arg(mount_dir.join("Rustmius.app"))
                .arg(staging.join("Rustmius.app"))
                .status()
                .context("Failed to copy Rustmius.app from .dmg");
            let _ = std::process::Command::new("hdiutil")
                .args(["detach", "-quiet"])
                .arg(&mount_dir)
                .status();
            if !copy_res?.success() {
                bail!("ditto failed to copy Rustmius.app from .dmg");
            }
            let _ = std::fs::remove_dir_all(&mount_dir);
        } else {
            let status = std::process::Command::new("ditto")
                .args(["-x", "-k"])
                .arg(file)
                .arg(&staging)
                .status()
                .context("Failed to extract Rustmius.app.zip")?;
            if !status.success() {
                bail!("ditto failed to extract update");
            }
        }

        let extracted = staging.join("Rustmius.app");
        if !extracted.exists() {
            let _ = std::process::Command::new("open").arg(&staging).spawn();
            return Ok(InstallOutcome::Launched);
        }

        let target = std::env::current_exe()
            .ok()
            .and_then(|exe| macos_bundle_from_exe_path(&exe))
            .unwrap_or_else(|| PathBuf::from("/Applications/Rustmius.app"));

        let target_parent = target
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("/Applications"));

        let probe = target_parent.join(format!(".rustmius-update-probe-{}", std::process::id()));
        let writable = std::fs::write(&probe, b"")
            .inspect(|_| {
                let _ = std::fs::remove_file(&probe);
            })
            .is_ok();

        if writable {
            let script = r#"
pid="$1"; src="$2"; dst="$3"; staging="$4"
i=0
while kill -0 "$pid" 2>/dev/null && [ "$i" -lt 150 ]; do
    sleep 0.1
    i=$((i + 1))
done
parent="$(dirname "$dst")"
tmp="$parent/.Rustmius.app.new"
rm -rf "$tmp"
if ditto "$src" "$tmp"; then
    rm -rf "$dst"
    mv "$tmp" "$dst"
    xattr -dr com.apple.quarantine "$dst" 2>/dev/null || true
    open -n "$dst"
else
    rm -rf "$tmp"
    open "$staging"
fi
rm -rf "$staging"
"#;
            std::process::Command::new("/bin/sh")
                .args(["-c", script, "rustmius-updater"])
                .arg(std::process::id().to_string())
                .arg(&extracted)
                .arg(&target)
                .arg(&staging)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .context("Failed to start macOS updater helper")?;
            return Ok(InstallOutcome::RestartRequired);
        }

        let _ = std::process::Command::new("open").arg(&staging).spawn();
        Ok(InstallOutcome::Launched)
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(parent) = file.parent() {
            let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
        }
        Ok(InstallOutcome::Launched)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions() {
        assert!(is_newer("v3.4.5", "3.4.4"));
        assert!(is_newer("3.5.0", "3.4.9"));
        assert!(!is_newer("v3.4.4", "3.4.4"));
        assert!(!is_newer("v3.4.3", "3.4.4"));
    }

    #[test]
    fn parses_sha256sums_line() {
        let hash = "a".repeat(64);
        let sums = format!("{hash}  rustmius-windows-x86_64-setup.exe\n");
        assert_eq!(
            parse_expected_sha256(&sums, "rustmius-windows-x86_64-setup.exe").as_deref(),
            Some(hash.as_str())
        );
        assert_eq!(parse_expected_sha256(&sums, "other.exe"), None);
    }

    #[test]
    fn computes_sha256_hex() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn finds_macos_dmg_fallback_when_app_zip_missing() {
        let assets = vec![GhAsset {
            name: "rustmius-macos-aarch64.dmg".into(),
            browser_download_url: "https://example.com/rustmius-macos-aarch64.dmg".into(),
        }];
        let found = find_platform_asset(&assets, "rustmius-macos-aarch64.app.zip");
        assert_eq!(
            found.map(|a| a.name.as_str()),
            Some("rustmius-macos-aarch64.dmg")
        );
    }

    #[test]
    fn resolves_macos_app_bundle_from_exe_path() {
        let exe = Path::new("/Applications/Rustmius.app/Contents/MacOS/rustmius");
        assert_eq!(
            macos_bundle_from_exe_path(exe),
            Some(PathBuf::from("/Applications/Rustmius.app"))
        );
        let non_bundle = Path::new("/usr/local/bin/rustmius");
        assert_eq!(macos_bundle_from_exe_path(non_bundle), None);
    }
}
