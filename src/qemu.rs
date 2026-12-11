//! QEMU command-line synthesis.
//!
//! Turns a `Config` + the enabled module set into an argv. Every disabled
//! module is simply absent from the command line — that is the mechanism by
//! which "unchecking a box" removes work, RAM and attack surface.

use std::path::PathBuf;
use std::process::Command;

use anyhow::{bail, Result};

use crate::config::{Accel, Config, Renderer};

/// Build the full argv for launching the emulator.
pub fn build_argv(cfg: &Config) -> Result<Vec<String>> {
    let mut a: Vec<String> = Vec::new();

    a.push("-name".into());
    a.push("featherdroid".into());

    // --- Machine / acceleration -------------------------------------------
    // Exactly one backend: QEMU aborts if a listed accelerator is missing,
    // so we never offer both "just in case".
    match cfg.accel {
        Accel::Tcg => {
            a.push("-accel".into());
            a.push("tcg".into());
        }
        Accel::Whpx => {
            // Plain `whpx`: the `thread=` property does not exist in every
            // QEMU build and aborts the launch when present.
            a.push("-accel".into());
            a.push("whpx".into());
            // Windows 10's WHPX in-kernel APIC does not deliver interrupts
            // reliably (the guest timer freezes at the boot menu), so keep
            // the irqchip in userspace.
            a.push("-machine".into());
            a.push("kernel-irqchip=off".into());
        }
    }

    a.push("-cpu".into());
    // `-cpu max` trips WHPX on older Windows builds ("Unexpected VP exit
    // code 4" / invalid VP register value); a conservative host-like model
    // runs the guest correctly.
    a.push(match cfg.accel {
        Accel::Whpx => "qemu64",
        Accel::Tcg => "max",
    }
    .into());

    a.push("-smp".into());
    a.push(cfg.cpus.to_string());

    a.push("-m".into());
    a.push(cfg.memory_mb.to_string());

    // --- Boot media ---------------------------------------------------------
    // Existence is checked by `spawn()`; `explain()` must work without it so
    // the command line can be reviewed before anything is downloaded.
    let img = &cfg.image_path;
    let ext = img
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        // Live image: boot straight off the ISO, no install step needed.
        "iso" => {
            a.push("-cdrom".into());
            a.push(img.display().to_string());
            a.push("-boot".into());
            a.push("d".into());
        }
        // Installed image: persistent qcow2 virtual disk.
        _ => {
            a.push("-drive".into());
            a.push(format!(
                "file={},if=virtio,format=qcow2,discard=unmap,detect-zeroes=unmap",
                img.display()
            ));
        }
    }

    // --- Display / rendering ------------------------------------------------
    match cfg.renderer {
        Renderer::Headless => {
            a.push("-display".into());
            a.push("none".into());
            a.push("-vnc".into());
            a.push("127.0.0.1:0".into());
        }
        _ => {
            // SDL is present in essentially every Windows QEMU build, unlike
            // GTK which is often compiled out. Fall back to VNC if needed.
            a.push("-display".into());
            a.push("sdl".into());
        }
    }

    // `-vga std` is the classic Bochs/VESA adapter: Android-x86 ships a
    // driver for it, whereas virtio-gpu is absent from some builds. The
    // Vulkan path gets `virtio-vga-gl`, which gives the guest a real GL stack
    // but needs a host GPU that can do GL/Vulkan.
    match cfg.renderer {
        Renderer::Vulkan => {
            a.push("-device".into());
            a.push(format!(
                "virtio-vga-gl,xres={},yres={}",
                cfg.width, cfg.height
            ));
        }
        _ => {
            a.push("-vga".into());
            a.push("std".into());
        }
    }

    // --- Devices driven by modules -----------------------------------------
    // Single NIC: ADB port forwarding folds into the same user netdev rather
    // than spawning a second, redundant guest interface.
    let mut netdev = String::from("user,id=net0");
    if cfg.is_enabled("adb") {
        netdev.push_str(",hostfwd=tcp:127.0.0.1:5555-:5555");
    }
    a.push("-netdev".into());
    a.push(netdev);
    a.push("-device".into());
    a.push("virtio-net-pci,netdev=net0".into());

    a.push("-device".into());
    a.push("virtio-tablet-pci".into());

    if cfg.is_enabled("audio") {
        // QEMU 11 removed the implicit default audio backend: without an
        // explicit `-audiodev`, `hda-duplex` aborts the whole launch.
        a.push("-audiodev".into());
        a.push("sdl,id=audio0".into());
        a.push("-device".into());
        a.push("intel-hda".into());
        a.push("-device".into());
        a.push("hda-duplex,audiodev=audio0".into());
    }

    if cfg.is_enabled("quickboot") {
        // Snapshot support for fast save/restore of guest RAM.
        a.push("-snapshot".into());
    }

    // --- Footprint trimming -------------------------------------------------
    // `-nodefaults` drops QEMU's default devices (VGA, NIC, audio, serial,
    // floppy, USB peripherals) so the guest only sees what we ask for. It is
    // a real compatibility trade-off: some guests fail to boot without the
    // defaults, which is why it is a toggleable module.
    if cfg.is_enabled("nodefaults") {
        a.push("-nodefaults".into());
        a.push("-no-user-config".into());
    }

    // Writable data disk: gives the guest somewhere to persist /data instead
    // of living entirely in tmpfs.
    let data_disk = cfg.data_root.join("images").join("data.qcow2");
    if data_disk.exists() {
        a.push("-drive".into());
        a.push(format!(
            "file={},if=virtio,format=qcow2,discard=unmap,detect-zeroes=unmap",
            data_disk.display()
        ));
    }

    // Debug monitor: opt-in, because a listening port is attack surface.
    a.push("-monitor".into());
    if cfg.is_enabled("monitor") {
        a.push("tcp:127.0.0.1:4444,server,nowait".into());
    } else {
        a.push("none".into());
    }

    a.push("-serial".into());
    a.push("none".into());

    Ok(a)
}

/// Spawn the emulator with the synthesized argv.
pub fn spawn(cfg: &Config) -> Result<u32> {
    if !cfg.qemu_binary.exists() {
        bail!(
            "QEMU not found at {}\nrun `featherdroid fetch` to install it",
            cfg.qemu_binary.display()
        );
    }
    if !cfg.image_path.exists() {
        bail!(
            "system image not found: {}\nrun `featherdroid fetch` to download it",
            cfg.image_path.display()
        );
    }

    let argv = build_argv(cfg)?;
    let mut cmd = Command::new(&cfg.qemu_binary);
    cmd.args(&argv);

    // Keep the runtime data ASCII-only — QEMU chokes on non-ASCII paths.
    cmd.current_dir(&cfg.data_root);

    let child = cmd.spawn()?;
    Ok(child.id())
}

/// Print the argv without launching anything (for debugging / review).
pub fn explain(cfg: &Config) -> Result<String> {
    let argv = build_argv(cfg)?;
    let mut out = String::from("qemu-system-x86_64");
    for arg in &argv {
        if arg.contains(' ') {
            out.push_str(&format!(" \"{arg}\""));
        } else {
            out.push(' ');
            out.push_str(arg);
        }
    }
    Ok(out)
}

/// Convenience: where QEMU should live under `data_root`.
pub fn default_qemu_path(data_root: &std::path::Path) -> PathBuf {
    data_root.join("bin").join("qemu-system-x86_64.exe")
}
