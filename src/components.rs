//! Component fetcher — pulls down QEMU and the Android system image.
//!
//! Deliberately uses the OS `curl.exe` instead of an HTTP crate: it keeps the
//! shipped binary tiny (a selling point of a "featherweight" emulator) and
//! avoids dragging in a TLS stack we would have to audit.

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config::Config;

/// Where to get each component.
pub struct Component {
    pub id: &'static str,
    pub name: &'static str,
    /// Human-readable origin, shown to the user before downloading.
    pub origin: &'static str,
}

pub const QEMU: Component = Component {
    id: "qemu",
    name: "QEMU (x86_64, Windows)",
    origin: "https://qemu.weilnetz.de/w64/",
};

pub const ANDROID_ISO: Component = Component {
    id: "android",
    name: "Android-x86 9.0 system image",
    origin: "https://sourceforge.net/projects/android-x86/files/",
};

/// Pinned QEMU build. The upstream project signs these with an expired
/// certificate (they state so on the download page), so we unblock the file
/// before executing it.
const QEMU_INSTALLER_URL: &str = "https://qemu.weilnetz.de/w64/qemu-w64-setup-20261201.exe";
const QEMU_INSTALLER_NAME: &str = "qemu-w64-setup.exe";

/// Run `curl` with the given args, streaming to `dest`.
fn curl_download(url: &str, dest: &Path) -> Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let curl = find_curl();
    let mut cmd = Command::new(&curl);
    // `-sS`: no progress meter (it floods non-interactive logs), but errors
    // are still surfaced. `-L` follows SourceForge's mirror redirects.
    cmd.args(["-sS", "-L", "--fail", "--retry", "3", "--retry-delay", "2", "-o"]);
    cmd.arg(dest);
    cmd.arg(url);

    println!("  downloading {url}");
    let status = cmd.status().with_context(|| format!("spawn {}", curl))?;
    if !status.success() {
        bail!("download failed (exit {status}): {url}");
    }
    if !dest.exists() {
        bail!("download reported success but {} is missing", dest.display());
    }
    Ok(())
}

/// Prefer the native curl.exe shipped with Windows 10/11, fall back to PATH.
fn find_curl() -> String {
    let system32 = std::env::var("SystemRoot")
        .map(|r| PathBuf::from(r).join("System32").join("curl.exe"))
        .unwrap_or_default();
    if system32.exists() {
        system32.to_string_lossy().into_owned()
    } else {
        "curl".into()
    }
}

/// Fetch the Android-x86 live ISO.
pub fn fetch_android(cfg: &Config) -> Result<PathBuf> {
    let dest = cfg.data_root.join("images").join("android-x86_64-9.0-r2.iso");
    if dest.exists() {
        println!("  already present: {}", dest.display());
        return Ok(dest);
    }

    let url = "https://downloads.sourceforge.net/project/android-x86/Release%209.0/android-x86_64-9.0-r2.iso";
    println!("  from {}", ANDROID_ISO.origin);
    curl_download(url, &dest)?;
    Ok(dest)
}

/// Download and silently install QEMU, then record the real binary path.
///
/// The installer layout is not guaranteed across versions, so instead of
/// hardcoding `bin\qemu-system-x86_64.exe` we locate the binary after the
/// install and write that path back into the config.
pub fn fetch_qemu(cfg: &mut Config) -> Result<PathBuf> {
    if cfg.qemu_binary.exists() {
        println!("  already present: {}", cfg.qemu_binary.display());
        return Ok(cfg.qemu_binary.clone());
    }

    let downloads = cfg.data_root.join("downloads");
    let installer = downloads.join(QEMU_INSTALLER_NAME);

    if !installer.exists() {
        println!("  from {}", QEMU.origin);
        curl_download(QEMU_INSTALLER_URL, &installer)?;
    } else {
        println!("  installer already downloaded");
    }

    // Strip the Mark-of-the-Web so SmartScreen does not refuse to run an
    // installer whose code-signing certificate has expired.
    let _ = Command::new("powershell")
        .args(["-NoProfile", "-Command", "Unblock-File", "-LiteralPath"])
        .arg(&installer)
        .output();

    let target = cfg.data_root.join("qemu");
    std::fs::create_dir_all(&target)?;

    // Inno Setup requires `/DIR=value` as a single token — `/DIR value`
    // (two arguments) is silently ignored and the installer uses its default
    // location instead.
    let dir_arg = format!("/DIR={}", target.display());

    println!("  installing to {}", target.display());
    let status = Command::new(&installer)
        .args([
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/NOCANCEL",
            &dir_arg,
        ])
        .status()
        .with_context(|| format!("run {}", installer.display()))?;

    if !status.success() {
        bail!(
            "QEMU installer exited with {status}.\n\
             It may require elevation — re-run from an admin shell, or\n\
             install manually from {} and re-run `fetch`.",
            QEMU.origin
        );
    }

    let found = find_file(&target, "qemu-system-x86_64.exe")?
        .with_context(|| format!("qemu-system-x86_64.exe not found under {}", target.display()))?;

    cfg.qemu_binary = found.clone();
    cfg.save()?;
    Ok(found)
}

/// Recursively locate a file under `root`.
fn find_file(root: &Path, name: &str) -> Result<Option<PathBuf>> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().map(|f| f == name).unwrap_or(false) {
                return Ok(Some(path));
            }
        }
    }
    Ok(None)
}

/// Report what `fetch` would do, without touching the network.
pub fn plan(cfg: &Config) -> String {
    let qemu: &Path = &cfg.qemu_binary;
    let img: &Path = &cfg.image_path;
    let mut out = String::new();
    out.push_str(&format!(
        "{:<10} {:<34} {}\n",
        "component", "target", "status"
    ));
    out.push_str(&format!(
        "{:<10} {:<34} {}\n",
        QEMU.id,
        qemu.display(),
        status_word(qemu)
    ));
    out.push_str(&format!(
        "{:<10} {:<34} {}\n",
        ANDROID_ISO.id,
        img.display(),
        status_word(img)
    ));
    out
}

fn status_word(p: &Path) -> &'static str {
    if p.exists() {
        "installed"
    } else {
        "missing"
    }
}
