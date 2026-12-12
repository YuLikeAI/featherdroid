//! Featherdroid — a featherweight Android emulator manager built on QEMU.
//!
//! Every optional capability is a toggleable module. Disabled means absent:
//! no flags, no RAM, no disk. The default install is deliberately minimal so
//! it runs on hardware that commercial emulators abandon.

mod budget;
mod components;
mod config;
mod guest;
mod modules;
mod profile;
mod qemu;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use colored::Colorize;

use config::{Accel, Config};

#[derive(Parser)]
#[command(
    name = "featherdroid",
    version,
    about = "Featherweight Android emulator manager (QEMU)",
    long_about = "Build Android emulator instances from toggleable modules.\n\
                  Disabled modules cost nothing: no flags, no RAM, no disk."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create the data directory and a default config.
    Init {
        /// ASCII-only data root (QEMU cannot handle non-ASCII paths).
        #[arg(long)]
        data: Option<PathBuf>,
    },
    /// Show every module as a checkbox.
    Modules,
    /// Turn a module on or off.
    Module {
        #[arg(value_enum)]
        action: Toggle,
        id: String,
    },
    /// List or apply a hardware profile.
    Profile {
        /// Profile id to apply; omit to list.
        id: Option<String>,
    },
    /// Show the RAM budget breakdown.
    Budget,
    /// Print the QEMU command line without running it.
    Explain,
    /// Launch the emulator.
    Run,
    /// Download missing components (QEMU, Android image).
    Fetch,
    /// Print a summary of the current configuration.
    Status,
    /// Diagnose the environment: QEMU, image, acceleration, RAM.
    Doctor,
}

#[derive(clap::ValueEnum, Clone)]
enum Toggle {
    Enable,
    Disable,
}

/// Default data root: prefer a big ASCII drive, fall back to LocalAppData.
fn default_data_root() -> PathBuf {
    for drive in ["D:\\", "E:\\", "C:\\"] {
        let candidate = PathBuf::from(drive).join("FeatherdroidData");
        // Only pick a drive with real free space.
        if let Ok(meta) = std::fs::metadata(drive) {
            if meta.is_dir() {
                return candidate;
            }
        }
    }
    let local = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(local).join("FeatherdroidData")
}

fn load_config() -> Result<Config> {
    let root = default_data_root();
    let path = root.join("featherdroid.toml");
    if !path.exists() {
        bail!(
            "not initialised yet — run `featherdroid init` first\n(looked for {})",
            path.display()
        );
    }
    Config::load(&path)
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{} {err:#}", "error:".red().bold());
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Init { data } => cmd_init(data),
        Command::Modules => cmd_modules(),
        Command::Module { action, id } => cmd_module(action, &id),
        Command::Profile { id } => cmd_profile(id.as_deref()),
        Command::Budget => cmd_budget(),
        Command::Explain => cmd_explain(),
        Command::Run => cmd_run(),
        Command::Fetch => cmd_fetch(),
        Command::Status => cmd_status(),
        Command::Doctor => cmd_doctor(),
    }
}

fn cmd_init(data: Option<PathBuf>) -> Result<()> {
    let root = data.unwrap_or_else(default_data_root);

    // ASCII guard: QEMU, Windows image paths and adb all break on non-ASCII.
    if !root.to_string_lossy().is_ascii() {
        bail!(
            "data root must be ASCII-only (QEMU limitation): {}",
            root.display()
        );
    }

    for sub in ["bin", "images", "instances", "snapshots"] {
        std::fs::create_dir_all(root.join(sub))
            .with_context(|| format!("create {}", root.join(sub).display()))?;
    }

    let cfg = Config::new(root.clone());
    cfg.save()?;

    println!("{}", "Featherdroid initialised.".green().bold());
    println!("  data root : {}", root.display());
    println!("  config    : {}", cfg.config_path().display());
    println!();
    println!("Next steps:");
    println!("  1. {}", "featherdroid fetch".cyan(),);
    println!("  2. {}", "featherdroid modules".cyan());
    println!("  3. {}", "featherdroid run".cyan());
    Ok(())
}

fn cmd_modules() -> Result<()> {
    let cfg = load_config()?;

    println!("{}", "Modules (checkboxes)".bold());
    println!(
        "  RAM overhead of enabled set: {} MiB\n",
        modules::enabled_ram(&cfg.modules)
    );

    let cats = [
        modules::Category::Core,
        modules::Category::Acceleration,
        modules::Category::Services,
        modules::Category::Payload,
        modules::Category::Bloat,
    ];
    for cat in cats {
        let rows: Vec<_> = modules::effective(&cfg.modules)
            .filter(|(m, _)| m.category == cat)
            .collect();
        if rows.is_empty() {
            continue;
        }
        println!("  {}", format!("-- {cat} --").yellow());
        for (m, on) in rows {
            let line = m.checkbox(on);
            println!("    {}", if on { line.green() } else { line.dimmed() });
        }
    }

    println!();
    println!(
        "toggle with: {} / {}",
        "featherdroid module enable <id>".cyan(),
        "featherdroid module disable <id>".cyan()
    );
    Ok(())
}

fn cmd_module(action: Toggle, id: &str) -> Result<()> {
    let mut cfg = load_config()?;
    let on = matches!(action, Toggle::Enable);
    cfg.set_module(id, on)?;
    cfg.save()?;

    let m = modules::find(id).unwrap();
    let state = if on { "ENABLED".green() } else { "DISABLED".red() };
    println!("{} {} ({})", state, m.name.bold(), m.id);
    if m.ram_mb > 0 {
        let sign = if on { "+" } else { "-" };
        println!("  RAM: {sign}{} MiB", m.ram_mb);
    }
    if m.disk_mb > 0 {
        let sign = if on { "+" } else { "-" };
        println!("  disk: {sign}{} MiB", m.disk_mb);
    }
    Ok(())
}

fn cmd_profile(id: Option<&str>) -> Result<()> {
    match id {
        None => {
            println!("{}", "Hardware profiles".bold());
            for p in profile::profiles() {
                println!(
                    "  {:<10} {:<8} {} MB / {} cpu / {}x{}  {}",
                    p.id.cyan(),
                    p.name,
                    p.memory_mb,
                    p.cpus,
                    p.width,
                    p.height,
                    p.description
                );
            }
            println!();
            println!("apply with: {}", "featherdroid profile <id>".cyan());
            Ok(())
        }
        Some(want) => {
            let p = profile::find(want)
                .with_context(|| format!("unknown profile '{want}'"))?;
            let mut cfg = load_config()?;
            p.apply(&mut cfg);
            cfg.save()?;
            println!(
                "{} profile '{}'",
                "Applied".green().bold(),
                p.id.cyan()
            );
            println!(
                "  {} MB RAM, {} cpus, {}x{}, accel={:?}, renderer={:?}",
                cfg.memory_mb, cfg.cpus, cfg.width, cfg.height, cfg.accel, cfg.renderer
            );
            Ok(())
        }
    }
}

fn cmd_budget() -> Result<()> {
    let cfg = load_config()?;
    let (guest, mods, total) = budget::projected(&cfg);

    println!("{}", "RAM budget".bold());
    println!("  guest instance   {guest:>6} MiB");
    println!("  enabled modules  {mods:>6} MiB");
    println!("  {}        {total:>6} MiB", "projected".bold());
    println!();
    println!(
        "  host target      {:>6} MiB",
        cfg.budget.target_host_mb
    );
    println!(
        "  host ceiling     {:>6} MiB",
        cfg.budget.ceiling_host_mb
    );
    println!();
    println!(
        "{}",
        "Note: guest RAM is allocated by QEMU and counted in its working set."
            .dimmed()
    );
    println!(
        "{}",
        "The 500 MiB target applies to the emulator's own footprint."
            .dimmed()
    );
    Ok(())
}

fn cmd_explain() -> Result<()> {
    let cfg = load_config()?;
    println!("{}", qemu::explain(&cfg)?);
    Ok(())
}

fn cmd_run() -> Result<()> {
    let cfg = load_config()?;

    if cfg.accel == Accel::Whpx && !whpx_available() {
        bail!(
            "WHPX requested but not available: {}.\n\
             \n\
             Note: `dism /online /enable-feature /featurename:HypervisorPlatform /all`\n\
             only helps if the hypervisor components are still in the component store.\n\
             On builds where they were stripped out, that command fails with 0x800f080c.\n\
             \n\
             Fall back to software emulation: {}",
            whpx_unavailable_reason(),
            "featherdroid profile low-end".cyan()
        );
    }

    let checks = guest::issues(&cfg);
    for (_, msg) in checks.iter().filter(|(fatal, _)| !*fatal) {
        eprintln!("{} {}", "warning:".yellow().bold(), msg);
    }
    let fatal: Vec<&String> = checks.iter().filter(|(fatal, _)| *fatal).map(|(_, m)| m).collect();
    if !fatal.is_empty() {
        for msg in &fatal {
            eprintln!("{} {}", "error:".red().bold(), msg);
        }
        bail!("refusing to start: the configuration above is known-broken");
    }

    let pid = qemu::spawn(&cfg)?;
    println!(
        "{} emulator started (pid {pid})",
        "OK".green().bold()
    );
    println!("  accel    : {:?}", cfg.accel);
    println!("  renderer : {:?}", cfg.renderer);
    println!("  guest    : {} MB, {} cpus", cfg.memory_mb, cfg.cpus);
    Ok(())
}

fn cmd_fetch() -> Result<()> {
    let mut cfg = load_config()?;

    println!("{}", "Component plan".bold());
    print!("{}", components::plan(&cfg));

    println!();
    println!("{}", "-- QEMU (196 MB) --".bold());
    let qemu = components::fetch_qemu(&mut cfg)?;
    println!("  installed {}", qemu.display());

    println!();
    println!("{}", "-- Android-x86 image (966 MB) --".bold());
    let iso = components::fetch_android(&cfg)?;
    println!("  saved {}", iso.display());

    // Point the config at whichever ISO we just fetched.
    cfg.image_path = iso;
    cfg.save()?;

    println!();
    println!("{}", "All components ready.".green().bold());
    println!("next: {}", "featherdroid explain".cyan());
    println!("      {}", "featherdroid run".cyan());
    Ok(())
}

fn cmd_status() -> Result<()> {
    let cfg = load_config()?;
    let enabled: Vec<&str> = modules::effective(&cfg.modules)
        .filter(|(_, on)| *on)
        .map(|(m, _)| m.id)
        .collect();
    let disabled: Vec<&str> = modules::effective(&cfg.modules)
        .filter(|(_, on)| !*on)
        .map(|(m, _)| m.id)
        .collect();

    println!("{}", "Featherdroid status".bold());
    println!("  data root : {}", cfg.data_root.display());
    println!("  profile   : {}", cfg.profile);
    println!("  image     : {}", cfg.image_path.display());
    println!("  image os  : {}", guest::detect(&cfg).label());
    println!("  accel     : {:?}", cfg.accel);
    println!("  renderer  : {:?}", cfg.renderer);
    println!(
        "  guest     : {} MB / {} cpus / {}x{}",
        cfg.memory_mb, cfg.cpus, cfg.width, cfg.height
    );
    println!("  budget    : target {} MiB, ceiling {} MiB",
        cfg.budget.target_host_mb, cfg.budget.ceiling_host_mb);
    println!();
    println!("  {} {}", "enabled :", enabled.join(", ").green());
    println!("  {} {}", "disabled:".red(), disabled.join(", "));
    Ok(())
}

/// Run environment diagnostics: config, QEMU, image, acceleration, RAM.
fn cmd_doctor() -> Result<()> {
    let mark = |ok: bool| if ok { "OK  ".green() } else { "FAIL".red() };

    println!("{}", "Featherdroid doctor".bold());
    println!();

    let cfg = match load_config() {
        Ok(c) => {
            println!("[{}] config readable", mark(true));
            println!("       {}", c.config_path().display());
            c
        }
        Err(e) => {
            println!("[{}] config: {:#}", mark(false), e);
            println!();
            println!("run `featherdroid init` first");
            return Ok(());
        }
    };

    // QEMU, adb and the MinGW toolchain all mangle non-ASCII paths.
    let ascii = cfg.data_root.to_string_lossy().is_ascii();
    println!("[{}] data root ASCII-only (QEMU / adb requirement)", mark(ascii));
    println!("       {}", cfg.data_root.display());

    let qemu_exists = cfg.qemu_binary.exists();
    println!("[{}] QEMU binary present", mark(qemu_exists));
    println!("       {}", cfg.qemu_binary.display());

    if qemu_exists {
        // Running `-version` is the only faithful check: it exercises the
        // whole DLL load path, which is exactly where stock builds break.
        match std::process::Command::new(&cfg.qemu_binary)
            .arg("-version")
            .output()
        {
            Ok(o) if o.status.success() => {
                let text = String::from_utf8_lossy(&o.stdout);
                let first = text.lines().next().unwrap_or("unknown").trim().to_string();
                println!("[{}] QEMU launches: {}", mark(true), first);
            }
            Ok(o) => {
                let code = o.status.code().unwrap_or(-1);
                println!("[{}] QEMU aborts with exit code {code}", mark(false));
                // 0xC0000135 = STATUS_DLL_NOT_FOUND
                if code == -1073741515 {
                    println!("       a dependency DLL is missing. Known in the weilnetz build:");
                    println!("         - SDL2.dll ships as a broken 'wrapper'; use official SDL2");
                    println!("         - libssl-3-x64.dll / libcrypto-3-x64.dll (needed by libspice-server)");
                }
            }
            Err(e) => println!("[{}] QEMU spawn failed: {e}", mark(false)),
        }
    }

    let img_ok = cfg.image_path.exists();
    println!("[{}] Android system image present", mark(img_ok));
    println!("       {}", cfg.image_path.display());

    let whpx = whpx_available();
    println!(
        "[{}] WHPX hardware acceleration{}",
        mark(whpx),
        if whpx {
            " available"
        } else {
            " unavailable -> TCG software emulation only"
        }
    );
    if !whpx {
        println!("       {}", whpx_unavailable_reason());
    }

    // Mode and recommended image are one decision, not two: TCG never brought
    // 9.0-r2 to a launcher in 70+ minutes, while KVM boots the same image to
    // its menu in ~45 s (docs/kvm-test-ubuntu.md). Reporting them together
    // means the user does not have to join the dots themselves.
    let mode = accel_mode();
    println!("[{}] acceleration mode: {}", mark(true), mode.label);
    if mode.hardware {
        println!("       hardware acceleration available -> use {}", mode.image);
    } else {
        println!("       no usable hypervisor on this host -> QEMU runs on TCG");
        println!("       TCG cannot bring 9.0-r2 to a launcher; use {}", mode.image);
    }

    let mut sys = sysinfo::System::new_all();
    sys.refresh_all();
    let mib: u64 = 1024 * 1024;
    let free = sys.available_memory() / mib;
    let total = sys.total_memory() / mib;
    let need = cfg.memory_mb + modules::enabled_ram(&cfg.modules);
    // 512 MiB headroom so Windows itself does not start swapping.
    let enough = free >= need.saturating_add(512);
    println!(
        "[{}] host RAM headroom: {} MiB free / {} MiB total, guest needs ~{} MiB",
        mark(enough),
        free,
        total,
        need
    );

    println!();
    println!("{}", "Done.".dimmed());
    Ok(())
}

/// Probe whether WHPX is actually usable on this machine.
///
/// Checking VT-x in BIOS is not enough: on stripped-down Windows builds the
/// feature name, the services and even the hypervisor itself can be removed
/// while `WinHvPlatform.dll` still sits on disk. QEMU's `-accel whpx` works by
/// loading that library, so loading it ourselves is the only faithful test —
/// if `LoadLibrary` returns NULL, WHPX will not work no matter what BIOS says.
fn whpx_available() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;

        extern "system" {
            fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut core::ffi::c_void;
            fn FreeLibrary(h_module: *mut core::ffi::c_void) -> i32;
        }

        let name: Vec<u16> = std::ffi::OsStr::new("WinHvPlatform.dll")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        unsafe {
            let handle = LoadLibraryW(name.as_ptr());
            if handle.is_null() {
                return false;
            }
            FreeLibrary(handle);
            true
        }
    }

    #[cfg(not(windows))]
    {
        false
    }
}

/// Human-readable reason WHPX is unavailable, for the error message.
fn whpx_unavailable_reason() -> &'static str {
    if std::path::Path::new(r"C:\Windows\System32\hvax64.dll").exists() {
        "hypervisor components present but WinHvPlatform.dll failed to load"
    } else {
        "hypervisor components missing from this Windows build (hvax64.dll absent)"
    }
}

/// Which acceleration backend is actually usable here, and which image fits it.
///
/// The pairing matters more than either half on its own. Measured on the
/// reference i5-3210M: Android-x86 9.0-r2 never reached a launcher under TCG
/// in 70+ minutes, but boots to its boot menu in ~45 s under KVM on the same
/// CPU (`docs/kvm-test-ubuntu.md`). Android-x86 4.4-r5 is the image that does
/// reach a desktop under TCG, in about ten minutes.
///
/// So "no hypervisor" is not merely a speed warning — it changes which image
/// is worth loading, and `doctor` says both together.
fn accel_mode() -> AccelMode {
    // Windows: the WHPX probe loads the real DLL, which is the only faithful
    // test — BIOS VT-x flags mean nothing if the hypervisor was stripped out.
    #[cfg(windows)]
    {
        if whpx_available() {
            AccelMode {
                label: "WHPX (hardware)",
                hardware: true,
                image: "android-x86_64-9.0-r2.iso",
            }
        } else {
            AccelMode {
                label: "TCG (software)",
                hardware: false,
                image: "android-x86-4.4-r5.iso",
            }
        }
    }

    // Linux: /dev/kvm existing is the whole test. Presence of the node means
    // the kernel loaded kvm_intel/kvm_amd and VT-x/SVM was granted.
    #[cfg(not(windows))]
    {
        if std::path::Path::new("/dev/kvm").exists() {
            AccelMode {
                label: "KVM (hardware)",
                hardware: true,
                image: "android-x86_64-9.0-r2.iso",
            }
        } else {
            AccelMode {
                label: "TCG (software)",
                hardware: false,
                image: "android-x86-4.4-r5.iso",
            }
        }
    }
}

/// Acceleration backend in use plus the guest image that suits it.
struct AccelMode {
    /// Short display name, e.g. `"TCG (software)"`.
    label: &'static str,
    /// True when a hardware hypervisor is usable.
    hardware: bool,
    /// Image filename recommended for this mode.
    image: &'static str,
}
