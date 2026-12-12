//! Persistent configuration for Featherdroid.
//!
//! Everything lives in a single TOML file so the whole state is human-editable
//! and diffable — no hidden registry, no telemetry store.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::modules;

/// Which acceleration backend the instance should use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Accel {
    /// QEMU TCG — pure software, works with no VT and no GPU.
    Tcg,
    /// Windows Hypervisor Platform — hardware, fast, needs VT-x.
    Whpx,
}

impl Default for Accel {
    fn default() -> Self {
        Accel::Tcg
    }
}

/// Rendering backend for the guest display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Renderer {
    /// OpenGL ES via mesa (llvmpipe when no GPU) — safest on weak machines.
    Gl,
    /// Vulkan via gfxstream — fastest, needs a Vulkan-capable GPU.
    Vulkan,
    /// No display at all (headless / automation).
    Headless,
}

impl Default for Renderer {
    fn default() -> Self {
        Renderer::Gl
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Budget {
    /// Target host RAM for the whole emulator process, in MiB.
    pub target_host_mb: u64,
    /// Hard ceiling — the manager warns when exceeded.
    pub ceiling_host_mb: u64,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            target_host_mb: 500,
            ceiling_host_mb: 512,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// ASCII-only root for QEMU binaries, disk images and snapshots.
    pub data_root: PathBuf,
    pub qemu_binary: PathBuf,
    /// The Android system image (ISO / qcow2).
    pub image_path: PathBuf,
    /// Hardware profile name, see `crate::profile`.
    pub profile: String,
    /// Which Android release the image holds ("android4.4" / "android9.0").
    /// Empty means "guess from the image file name".
    #[serde(default)]
    pub guest: String,
    /// Guest RAM in MiB.
    pub memory_mb: u64,
    /// Virtual CPU count exposed to the guest.
    pub cpus: u32,
    /// Guest resolution.
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    pub accel: Accel,
    pub renderer: Renderer,
    pub budget: Budget,
    /// Module on/off overrides. Absent key = module default.
    pub modules: BTreeMap<String, bool>,
}

impl Config {
    /// Build a config rooted at `data_root`, using module defaults.
    pub fn new(data_root: PathBuf) -> Self {
        let mut cfg = Self {
            qemu_binary: data_root.join("bin").join("qemu-system-x86_64.exe"),
            image_path: data_root.join("images").join("android-x86.qcow2"),
            data_root,
            profile: "low-end".into(),
            guest: String::new(),
            memory_mb: 1024,
            cpus: 2,
            width: 1280,
            height: 720,
            dpi: 160,
            accel: Accel::Tcg,
            renderer: Renderer::Gl,
            budget: Budget::default(),
            modules: BTreeMap::new(),
        };
        cfg.apply_module_defaults();
        cfg
    }

    /// Populate `modules` with each module's declared default.
    pub fn apply_module_defaults(&mut self) {
        for m in modules::registry() {
            self.modules.insert(m.id.to_string(), m.default);
        }
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        self.modules
            .get(id)
            .copied()
            .or_else(|| modules::find(id).map(|m| m.default))
            .unwrap_or(false)
    }

    pub fn set_module(&mut self, id: &str, on: bool) -> Result<()> {
        if modules::find(id).is_none() {
            bail!("unknown module '{id}'");
        }
        self.modules.insert(id.to_string(), on);
        Ok(())
    }

    pub fn config_path(&self) -> PathBuf {
        self.data_root.join("featherdroid.toml")
    }

    pub fn save(&self) -> Result<()> {
        let path = self.config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create {}", parent.display()))?;
        }
        let text = toml::to_string_pretty(self).context("serialize config")?;
        std::fs::write(&path, text)
            .with_context(|| format!("write {}", path.display()))?;
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("read {}", path.display()))?;
        let cfg: Self = toml::from_str(&text).context("parse config")?;
        Ok(cfg)
    }
}
