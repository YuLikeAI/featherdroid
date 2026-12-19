//! Hardware profiles — tuned presets so a low-end PC gets sane defaults.
//!
//! The whole point of Featherdroid is that it must boot on machines that
//! commercial emulators refuse to support. Profiles encode that trade-off.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// Android release this profile targets, e.g. "android4.4". Empty = generic.
    pub guest: &'static str,
    /// Guest RAM in MiB.
    pub memory_mb: u64,
    pub cpus: u32,
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    /// Acceleration actually usable on this class of machine.
    pub accel: crate::config::Accel,
    pub renderer: crate::config::Renderer,
}

pub fn profiles() -> &'static [Profile] {
    &PROFILES
}

pub fn find(id: &str) -> Option<&'static Profile> {
    PROFILES.iter().find(|p| p.id == id)
}

static PROFILES: [Profile; 6] = [
    Profile {
        id: "potato",
        name: "Potato",
        description: "No VT, no GPU. Software everything. Boots, slowly.",
        guest: "",
        memory_mb: 768,
        cpus: 1,
        width: 960,
        height: 540,
        dpi: 120,
        accel: crate::config::Accel::Tcg,
        renderer: crate::config::Renderer::Gl,
    },
    Profile {
        id: "low-end",
        name: "Low-end",
        description: "2 cores, iGPU, 4-8 GB RAM. The default target.",
        guest: "",
        memory_mb: 1024,
        cpus: 2,
        width: 1280,
        height: 720,
        dpi: 160,
        accel: crate::config::Accel::Tcg,
        renderer: crate::config::Renderer::Gl,
    },
    // The two profiles below are not guesses: they are the fastest
    // configurations actually measured on the reference machine
    // (docs/android-boot-matrix-2026-12-10.md, 3 runs each).
    Profile {
        id: "android44",
        name: "Android 4.4 (measured)",
        description: "Best measured config for Android-x86 4.4: 1 vCPU, 384 MiB, WHPX. 59.3 s to launcher, 426 MB host RSS — inside the 500 MiB budget.",
        guest: "android4.4",
        memory_mb: 384,
        cpus: 1,
        width: 800,
        height: 600,
        dpi: 160,
        accel: crate::config::Accel::Whpx,
        renderer: crate::config::Renderer::Gl,
    },
    Profile {
        id: "android9",
        name: "Android 9.0 (measured)",
        description: "Best measured config for Android-x86 9.0: 2 vCPU, 1024 MiB, WHPX. 61.4 s to launcher, 1071 MB host RSS. 768 MiB is the edge; 640 MiB never boots.",
        guest: "android9.0",
        memory_mb: 1024,
        cpus: 2,
        width: 1024,
        height: 768,
        dpi: 160,
        accel: crate::config::Accel::Whpx,
        renderer: crate::config::Renderer::Gl,
    },
    Profile {
        id: "balanced",
        name: "Balanced",
        description: "VT-x available, dedicated GPU. WHPX + OpenGL ES.",
        guest: "",
        memory_mb: 2048,
        cpus: 4,
        width: 1280,
        height: 720,
        dpi: 240,
        accel: crate::config::Accel::Whpx,
        renderer: crate::config::Renderer::Gl,
    },
    Profile {
        id: "fast",
        name: "Fast",
        description: "Modern CPU + Vulkan GPU. WHPX + gfxstream.",
        guest: "",
        memory_mb: 4096,
        cpus: 8,
        width: 1920,
        height: 1080,
        dpi: 320,
        accel: crate::config::Accel::Whpx,
        renderer: crate::config::Renderer::Vulkan,
    },
];

impl Profile {
    /// Apply this profile's tuning onto a config.
    pub fn apply(&self, cfg: &mut crate::config::Config) {
        cfg.profile = self.id.to_string();
        cfg.guest = self.guest.to_string();
        cfg.memory_mb = self.memory_mb;
        cfg.cpus = self.cpus;
        cfg.width = self.width;
        cfg.height = self.height;
        cfg.dpi = self.dpi;
        cfg.accel = self.accel;
        cfg.renderer = self.renderer;
        // Acceleration modules follow the profile's backend.
        cfg.modules.insert("accel-tcg".into(), self.accel == crate::config::Accel::Tcg);
        cfg.modules.insert("accel-whpx".into(), self.accel == crate::config::Accel::Whpx);
    }
}
