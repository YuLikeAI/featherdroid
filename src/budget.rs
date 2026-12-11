//! Host RAM budget enforcement.
//!
//! The headline claim of Featherdroid is "≤ 500 MB". This module measures the
//! real working set of the emulator process and reports it against the
//! configured target and ceiling, so the claim is verifiable rather than
//! marketing.

use sysinfo::{Pid, System};

use crate::config::Config;

#[derive(Debug, Clone, Copy)]
pub struct RamReport {
    /// Working set of the emulator process, in MiB.
    pub process_mb: u64,
    /// Total physical RAM on the host, in MiB.
    pub host_total_mb: u64,
    /// Free physical RAM on the host, in MiB.
    pub host_free_mb: u64,
    pub target_mb: u64,
    pub ceiling_mb: u64,
}

impl RamReport {
    /// Is the process within its ceiling?
    pub fn within_ceiling(&self) -> bool {
        self.process_mb <= self.ceiling_mb
    }

    /// How far off target we are (positive = over budget).
    pub fn delta_from_target(&self) -> i64 {
        self.process_mb as i64 - self.target_mb as i64
    }

    pub fn verdict(&self) -> &'static str {
        if self.process_mb <= self.target_mb {
            "ON TARGET"
        } else if self.within_ceiling() {
            "within ceiling"
        } else {
            "OVER BUDGET"
        }
    }
}

/// Measure a running emulator process by its QEMU pid.
///
/// Falls back to scanning for any `qemu*` process, so `featherdroid status`
/// still works after a restart or when the pid is stale.
pub fn measure(pid: u32, cfg: &Config) -> RamReport {
    // `new_all` refreshes memory and the process table in one shot; the
    // per-refresh API differs between sysinfo minor versions, and this code
    // path only runs on demand.
    let mut sys = System::new_all();
    sys.refresh_all();

    let mib = 1024 * 1024;
    let process_mb = sys
        .process(Pid::from_u32(pid))
        .map(|p| p.memory() / mib)
        .or_else(|| {
            sys.processes()
                .values()
                .find(|p| p.name().to_string_lossy().to_lowercase().contains("qemu"))
                .map(|p| p.memory() / mib)
        })
        .unwrap_or(0);

    RamReport {
        process_mb,
        host_total_mb: sys.total_memory() / mib,
        host_free_mb: sys.available_memory() / mib,
        target_mb: cfg.budget.target_host_mb,
        ceiling_mb: cfg.budget.ceiling_host_mb,
    }
}

/// Static budget breakdown for a config that is not yet running:
/// guest RAM + module overhead vs. the target.
pub fn projected(cfg: &Config) -> (u64, u64, u64) {
    let guest = cfg.memory_mb;
    let modules = crate::modules::enabled_ram(&cfg.modules);
    (guest, modules, guest + modules)
}
