//! Module registry — the "checkbox" system.
//!
//! Every optional capability of the emulator is a `Module` with an on/off
//! state. Disabled modules contribute nothing: no QEMU flags, no disk, no RAM.
//! This is what keeps the default install featherweight.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Category {
    /// Boot & virtualization core — required for anything to run.
    Core,
    /// Hardware virtualization acceleration.
    Acceleration,
    /// Guest services exposed to the host.
    Services,
    /// Optional guest payloads (stores, bridges, ...).
    Payload,
    /// Telemetry / bloat that we strip by default.
    Bloat,
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Category::Core => "core",
            Category::Acceleration => "acceleration",
            Category::Services => "services",
            Category::Payload => "payload",
            Category::Bloat => "bloat",
        };
        write!(f, "{s}")
    }
}

/// A single togglable capability.
#[derive(Debug, Clone)]
pub struct Module {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// Whether the module ships enabled in a fresh config.
    pub default: bool,
    /// Extra host RAM the module costs while running, in MiB.
    pub ram_mb: u64,
    /// Extra disk the module costs, in MiB.
    pub disk_mb: u64,
    /// Does the module need VT-x / WHPX to function?
    pub requires_vt: bool,
    pub category: Category,
}

impl Module {
    /// Render as a literal checkbox line, e.g. `[x] adb — ...`.
    pub fn checkbox(&self, enabled: bool) -> String {
        let mark = if enabled { "x" } else { " " };
        format!("[{mark}] {:<16} {}", self.id, self.description)
    }
}

/// The full module registry, in a stable order.
pub fn registry() -> &'static [Module] {
    &MODULES
}

static MODULES: [Module; 14] = [
    Module {
        id: "accel-tcg",
        name: "Software acceleration (TCG)",
        description: "Pure-software emulation. Runs on ANY PC, no VT, no GPU.",
        default: true,
        ram_mb: 64,
        disk_mb: 0,
        requires_vt: false,
        category: Category::Acceleration,
    },
    Module {
        id: "accel-whpx",
        name: "WHPX hardware acceleration",
        description: "Windows Hypervisor Platform. Much faster, needs VT-x in BIOS.",
        default: false,
        ram_mb: 0,
        disk_mb: 0,
        requires_vt: true,
        category: Category::Acceleration,
    },
    Module {
        id: "adb",
        name: "ADB bridge",
        description: "Android Debug Bridge over TCP for install/debug.",
        default: true,
        ram_mb: 8,
        disk_mb: 4,
        requires_vt: false,
        category: Category::Services,
    },
    Module {
        id: "audio",
        name: "Audio device",
        description: "virtio-sound output. Disable for headless/bots.",
        default: true,
        ram_mb: 16,
        disk_mb: 0,
        requires_vt: false,
        category: Category::Services,
    },
    Module {
        id: "shared-folder",
        name: "Shared host folder",
        description: "Drag-and-drop files between Windows and Android.",
        default: true,
        ram_mb: 4,
        disk_mb: 0,
        requires_vt: false,
        category: Category::Services,
    },
    Module {
        id: "quickboot",
        name: "Overlay disk (no image writes)",
        description: "Boot via a throwaway overlay; base image stays pristine.",
        default: true,
        ram_mb: 0,
        disk_mb: 512,
        requires_vt: false,
        category: Category::Core,
    },
    Module {
        id: "sensors",
        name: "GPS / camera / sensors",
        description: "Emulated location and sensors. Off = leaner guest.",
        default: false,
        ram_mb: 12,
        disk_mb: 0,
        requires_vt: false,
        category: Category::Services,
    },
    Module {
        id: "play-store",
        name: "Google Play Store",
        description: "Google services payload. Heavy; sideload APKs instead.",
        default: false,
        ram_mb: 180,
        disk_mb: 400,
        requires_vt: false,
        category: Category::Payload,
    },
    Module {
        id: "arm-bridge",
        name: "ARM translation bridge",
        description: "Run ARM-only APKs on x86. Proprietary, not redistributable.",
        default: false,
        ram_mb: 96,
        disk_mb: 120,
        requires_vt: false,
        category: Category::Payload,
    },
    Module {
        id: "multi-instance",
        name: "Multi-instance manager",
        description: "Run several Android instances at once. RAM-heavy.",
        default: false,
        ram_mb: 256,
        disk_mb: 0,
        requires_vt: true,
        category: Category::Payload,
    },
    Module {
        id: "telemetry",
        name: "Telemetry & crash reporting",
        description: "Ships DISABLED. Nothing leaves your machine.",
        default: false,
        ram_mb: 0,
        disk_mb: 0,
        requires_vt: false,
        category: Category::Bloat,
    },
    Module {
        id: "auto-update",
        name: "Automatic background updates",
        description: "Ships DISABLED. You decide when to update.",
        default: false,
        ram_mb: 4,
        disk_mb: 0,
        requires_vt: false,
        category: Category::Bloat,
    },
    Module {
        id: "monitor",
        name: "QEMU monitor (debug port)",
        description: "Local TCP monitor for inspecting the live guest state.",
        default: false,
        ram_mb: 0,
        disk_mb: 0,
        requires_vt: false,
        category: Category::Services,
    },
    Module {
        id: "nodefaults",
        name: "Strip default devices",
        description: "QEMU -nodefaults: leaner guest, but some OSes fail to boot.",
        default: true,
        ram_mb: 0,
        disk_mb: 0,
        requires_vt: false,
        category: Category::Core,
    },
];

/// Look up a module by id.
pub fn find(id: &str) -> Option<&'static Module> {
    MODULES.iter().find(|m| m.id == id)
}

/// Resolve the effective on/off state of every module from a stored map.
/// Falls back to the module's declared default when no explicit value exists.
pub fn effective(
    enabled: &BTreeMap<String, bool>,
) -> impl Iterator<Item = (&'static Module, bool)> + '_ {
    MODULES
        .iter()
        .map(|m| (m, enabled.get(m.id).copied().unwrap_or(m.default)))
}

/// Total RAM cost of the enabled module set, in MiB.
pub fn enabled_ram(enabled: &BTreeMap<String, bool>) -> u64 {
    effective(enabled).filter(|(_, on)| *on).map(|(m, _)| m.ram_mb).sum()
}

/// Total disk cost of the enabled module set, in MiB.
pub fn enabled_disk(enabled: &BTreeMap<String, bool>) -> u64 {
    effective(enabled).filter(|(_, on)| *on).map(|(m, _)| m.disk_mb).sum()
}
