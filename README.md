# Featherdroid

> **2026-12-04 update:** WHPX hardware acceleration is now working on this
> machine (QEMU 9.2.0, `-accel whpx`, `-machine kernel-irqchip=off`,
> `-cpu qemu64`). The earlier "acceleration ruled out" notes below are kept as
> history; the current state is in
> [docs/whpx-working-2026-12-04.md](docs/whpx-working-2026-12-04.md).
> Full diagnostics write-up (acceleration):
> [docs/portfolio/diagnostic-report-2026-12-04.md](docs/portfolio/diagnostic-report-2026-12-04.md).
>
> **Important:** the missing hypervisor was restored by an **in-place upgrade of
> Windows from the official ISO** (2026-12-03), not by DISM — see
> [docs/hypervisor-restore-attempt.md](docs/hypervisor-restore-attempt.md).
> Without that repair WHPX was genuinely impossible on this machine.
>
> **2026-12-10 update (stage 2):** the installed Android 9.0 image reaches the
> launcher; the installer's boot line just lacks `androidboot.hardware=android_x86_64`.
> Measurements: [docs/android-boot-matrix-2026-12-10.md](docs/android-boot-matrix-2026-12-10.md).

**A featherweight Android emulator manager built on QEMU — designed for PCs that commercial emulators have abandoned.**

Most Android emulators on Windows ship as multi-gigabyte installers with bundled
stores, launchers, ad SDKs, telemetry agents and background updaters. They also
refuse to run on hardware without a modern GPU or hardware virtualization.

Featherdroid takes the opposite position: **the whole manager is a ~1 MB
binary**, every optional capability is an explicit on/off module, and disabled
modules contribute *nothing* — no QEMU flags, no RAM, no disk, no attack
surface.

---

## Why

| | Typical emulator | Featherdroid |
|---|---|---|
| Installer | 500 MB – 5 GB | ~1 MB binary |
| Telemetry | on by default | **off by default, ships disabled** |
| Auto-updates | forced | **off by default** |
| Features | everything, always | **toggleable modules** |
| Low-end PC | often refuses to start | **TCG software path, no VT, no GPU** |

The headline constraint is a **≤ 500 MiB host RAM budget** for the emulator's
own footprint, enforced and reported rather than claimed.

![Android-x86 running under Featherdroid — app drawer](docs/android-home-screen.png)

> Runs Android-x86 on a 2013 dual-core laptop. Hardware acceleration (WHPX) is
> restored and measured — including what did *not* work. See [Results](#results)
> and [`docs/`](docs/).

---

## The module system

Everything optional is a checkbox. `featherdroid modules` renders the live
state (sample output):

```
Modules (checkboxes)
  RAM overhead of enabled set: 92 MiB

  -- core --
    [x] quickboot        Boot via a throwaway overlay; base image stays pristine.
  -- acceleration --
    [x] accel-tcg        Pure-software emulation. Runs on ANY PC, no VT, no GPU.
    [ ] accel-whpx       Windows Hypervisor Platform. Much faster, needs VT-x in BIOS.
  -- services --
    [x] adb              Android Debug Bridge over TCP for install/debug.
    [x] audio            virtio-sound output. Disable for headless/bots.
    [ ] sensors          Emulated location and sensors. Off = leaner guest.
  -- payload --
    [ ] play-store       Google services payload. Heavy; sideload APKs instead.
    [ ] arm-bridge       Run ARM-only APKs on x86. Proprietary, not redistributable.
  -- bloat --
    [ ] telemetry        Ships DISABLED. Nothing leaves your machine.
    [ ] auto-update      Ships DISABLED. You decide when to update.
```

Toggling is immediate and measurable:

```
> featherdroid module enable play-store
ENABLED Google Play Store (play-store)
  RAM: +180 MiB
  disk: +400 MiB
```

A disabled module is genuinely absent from the synthesized QEMU command line —
that is the whole mechanism.

---

## Hardware profiles

Low-end machines get sane defaults instead of a one-size-fits-all config:

| Profile | Guest RAM | CPUs | Resolution | Acceleration |
|---|---|---|---|---|
| `potato` | 768 MB | 1 | 960×540 | TCG (no VT, no GPU) |
| `low-end` | 1024 MB | 2 | 1280×720 | TCG |
| `android44` | **512 MB** | **1** | 800×600 | WHPX — measured best for Android 4.4 |
| `android9` | **1024 MB** | **2** | 1024×768 | WHPX — measured best for Android 9.0 |
| `balanced` | 2048 MB | 4 | 1280×720 | WHPX |
| `fast` | 4096 MB | 8 | 1920×1080 | WHPX + Vulkan |

`android44` and `android9` are not hand-tuned guesses: they are the fastest configurations
actually measured on the reference machine (3 runs each, see [Results](#results)).

### Guard rails

`featherdroid run` checks the configuration against those measurements before starting:

- **Android 4.4 with more than one vCPU is refused** — its 3.10 kernel panics on start
  (`IO-APIC + timer doesn't work`), which looks like a hang.
- Android 9.0 on one vCPU, or below 768 MB, produces a warning instead.
- Android 4.4 above 768 MB warns that 512 MB measured faster and lighter.

The guest release comes from the `guest` config field (set by the measured profiles) or is
guessed from the image file name; a guess only ever produces a warning, never a silent change.

Measured guidance for this class of machine: **Android 4.4 → `-smp 1`** (2 vCPUs make its
kernel panic: `IO-APIC + timer doesn't work`), **Android 9 → `-smp 2` and ≥768 MB** (on one
vCPU it never finishes the boot at 768 MB). 4.4 at 384 MB / 1 vCPU is the lightest working
configuration inside the budget: 426 MB host RSS, 59.3 s to the launcher.

The `potato` profile exists specifically because the target audience includes
machines with **no usable GPU and no virtualization** — QEMU's TCG backend
emulates everything in software.

---

## Results

Reference machine: Lenovo G580, Intel Core i5-3210M (2C/4T, Ivy Bridge), 5.85 GB
RAM, Windows 10 Pro 19045. Guest 1024 MB / 2 vCPU unless noted.

**Time from launch to the first Android graphics frame** (3 runs, median):

| Accelerator | First frame | QEMU host RSS | Configuration |
|---|---|---|---|
| WHPX (hardware) | **23.1 s** | 712.5 MB | QEMU 9.2.0, `-accel whpx`, `-machine kernel-irqchip=off`, `-cpu qemu64` |
| TCG (software) | **72.4 s** | 606.7 MB | the `potato` / no-hypervisor path |

→ **3.13× faster** to the first frame under WHPX.

**Time to the launcher** on the *installed* images, setup wizard disabled/provisioned once,
so every boot lands on the home screen. 3 runs, median:

| Guest RAM | Android 4.4-r5 (1 vCPU) | Android 9.0-r2 (2 vCPU) |
|---|---|---|
| 1024 MB | 119.2 s / 1064 MB RSS | **61.4 s** / 1071 MB RSS |
| 768 MB | 106.0 s / 808 MB RSS | 69.0–77.9 s (2 of 3 runs) / 815 MB RSS |
| 640 MB | 116.9 s / 681 MB RSS | ✗ never reaches the launcher |
| 512 MB | 104.6 s / 554 MB RSS | ✗ never reaches the launcher |
| **384 MB** | **59.3 s** / **426 MB RSS** | not tested |
| 256 MB | 72.9 s / 298 MB RSS | not tested |
| 192 MB | 205.7 s (one run) / 230 MB RSS | not tested |
| 160 MB | ✗ no launcher in 300 s | not tested |

Read it as: **4.4 wants one core and ~384 MB; 9.0 wants a gigabyte and two cores.**
At 768 MB the 9.0 image succeeded in two runs out of three and stalled on the boot logo in
the third, so 768 MB is the edge, not a comfortable setting. 640 MB never gets there even
with a 15-minute allowance — the frame trace shows a reboot cycle, not a slow boot.

**The ≤ 500 MiB host budget is met.** 4.4 at 384 MB gives 426 MB of host RSS (74 MB under
the ceiling) and is the fastest 4.4 setting measured — 59.3 s to the launcher, faster than
512 MB (104.6 s) or 1024 MB (119.2 s). Below it: 256 MB works at 72.9 s / 298 MB; 192 MB
still boots but takes 205.7 s; 160 MB does not reach the launcher. On TCG, the same 384 MB
config reaches the launcher in 391.5 s with 688 MB RSS (6.6× slower, 1 run).

For Android 9.0 the floor is **768 MB** — and it is the edge, not comfort: at 736 MB only the
"Tablet is starting…" launcher splash appears (294.9 s, no home screen), at 704 MB the system
drops to `console:/ #`, at 672 MB it freezes on the logo. The 500 MiB budget is **not reachable
for 9.0** on this host: the minimum working 768 MB already costs 815 MB host RSS.

**Read the numbers honestly.** "First frame" is *not* "usable desktop". RSS is
the **host** working set of the QEMU process, not guest memory — WHPX uses *more*
host RAM, not less, because the hypervisor keeps its own structures. The 4.4 and
9.0 rows are measured on different vCPU counts (4.4 panics on 2 vCPUs under WHPX:
`IO-APIC + timer doesn't work`), so compare them within a column, not across.

Full protocols (methods, raw runs, failure modes):

- [Diagnostic report — acceleration](docs/portfolio/diagnostic-report-2026-12-04.md)
- [Installed-image boot matrix](docs/android-boot-matrix-2026-12-10.md)
- [Host RAM vs guest `-m`](docs/ram-measurements.md)
- [WHPX working configuration](docs/whpx-working-2026-12-04.md)
- [Why DISM could not restore Hyper-V](docs/hypervisor-restore-attempt.md)
- [Windows TCG vs Linux KVM](docs/kvm-test-ubuntu.md)

---

## Usage

```bash
featherdroid init                 # create data root + config
featherdroid fetch                # download QEMU + Android image
featherdroid modules              # show / inspect checkboxes
featherdroid module enable <id>   # toggle a module on
featherdroid module disable <id>  # toggle a module off
featherdroid profile potato        # apply a hardware profile
featherdroid budget               # RAM budget breakdown
featherdroid explain              # print the exact QEMU command line
featherdroid run                  # launch the emulator
featherdroid status               # current configuration summary
```

`featherdroid explain` is intentionally available before anything is
downloaded, so you can audit exactly what would be executed.

---

## Architecture

```
┌──────────────────────────────────────────────┐
│  Featherdroid (this repo) — ~1 MB Rust binary│
│  • module registry / checkbox state          │
│  • hardware profiles                         │
│  • RAM budget measurement & enforcement      │
│  • QEMU argv synthesis                       │
│  • component fetch (uses OS curl.exe)        │
├──────────────────────────────────────────────┤
│  QEMU (external, open source)                │
│  accel: TCG (software) | WHPX (hardware)     │
│  render: OpenGL ES | Vulkan | headless       │
├──────────────────────────────────────────────┤
│  Android-x86 system image (external)         │
└──────────────────────────────────────────────┘
```

Deliberate design choices:

- **No HTTP crate.** Downloads shell out to the `curl.exe` already present in
  Windows 10/11. Avoids a TLS stack we would have to audit and keeps the
  binary small.
- **No hidden state.** One human-readable TOML file. Diffable, editable, no
  registry keys, no telemetry store.
- **ASCII-only data root.** QEMU, `adb` and the MinGW toolchain all break on
  non-ASCII paths; `init` rejects them explicitly.

---

## Building

Requires a Rust toolchain targeting `x86_64-pc-windows-gnu` and a MinGW-w64
distribution providing `gcc`.

```bash
cargo build --release
```

> **Note for Windows:** the project must be built with an ASCII-only
> `CARGO_TARGET_DIR`. GNU `ld` cannot resolve non-ASCII paths, so a workspace
> living under e.g. `D:\Documents\Проект по умолчанию\` will fail at link time
> unless the target directory is redirected.

Prebuilt Windows x86_64 binary (no toolchain needed):
**[Releases](https://github.com/YuLikeAI/featherdroid/releases)**.

---

## Current status

Implemented:

- [x] Module registry with per-module RAM/disk cost accounting (14 modules)
- [x] Checkbox CLI (`modules`, `module enable/disable`)
- [x] Hardware profiles (`potato` → `fast`)
- [x] QEMU argv synthesis from config + enabled modules
- [x] RAM budget breakdown and measurement
- [x] Component fetcher (QEMU installer + Android image)
- [x] `doctor` environment diagnostics
- [x] WHPX probe that actually loads `WinHvPlatform.dll` (not just BIOS flags)
- [x] Release build at ~1 MB

Verified end-to-end on a 2013 Core i5-3210M / 6 GB (hypervisor restored
2026-12-03; before that repair only TCG was possible):

- QEMU 9.2.0 launches from the synthesized command line
- Android-x86 bootloader finds the image (`/dev/sr0`)
- Kernel boots, `system.sfs` mounts (`EXT4-fs (loop1): mounted filesystem`)
- Android framework comes up: `zygote`, `system_server` and
  `com.android.launcher3` run, `sys.boot_completed=1`
- **Boots to a usable Android desktop** under TCG, and to the launcher under
  WHPX — see `docs/android-lock-screen.png` and `docs/android-home-screen.png`
  (lock screen, then the full app drawer: Browser, Gmail, Play Store,
  Settings, Terminal Emulator, …)

Roadmap:

- [x] Reach the Android desktop under pure TCG (Android-x86 4.4-r5)
- [x] Restore and verify hardware acceleration (WHPX) — **stage 1 closed 2026-12-11**
- [ ] Interactive TUI with a real checkbox grid
- [ ] Live RAM meter against the 500 MiB ceiling
- [ ] ARM translation module (subject to licensing — see below)
- [ ] Instance manager (multiple concurrent Android instances)

### What actually worked

Tuning that mattered, in order of impact:

1. **Do not boot with `-kernel`.** Passing the kernel directly makes
   android-x86's `init` drop to a `console:/ #` shell and sit there. Boot
   from the ISO the normal way.
2. **Disable the `nodefaults` module for Android.** Stripping QEMU's default
   devices gets you to the boot animation but `system_server` never finishes.
3. **Pick a light Android.** 9.0-r2 never reached the launcher under TCG;
   4.4-r5 boots to a usable desktop in minutes.
4. **Release the SDL mouse grab** (`Ctrl-Alt-G`) before injecting clicks.
   While grabbed, the guest pointer does not follow the host cursor, so
   taps land wherever the guest last was — swipes still work because they
   generate motion deltas, but taps silently do nothing.

### Acceleration: WHPX works (2026-12-04; TCG-only conclusion superseded)

Acceleration backends on this machine:

| Backend | Result |
|---|---|
| WHPX | **Works** (2026-12-04) with QEMU 9.2.0, `-accel whpx`, `-machine kernel-irqchip=off`, `-cpu qemu64`. QEMU 11 crashes on a WHPX export missing from Windows 10; see [docs/whpx-working-2026-12-04.md](docs/whpx-working-2026-12-04.md). |
| HAXM | QEMU 11 reports `invalid accelerator hax` — support was removed upstream. No `intelhaxm.sys` present. |
| AEHD | Driver absent, and it is only consumed by Google's own emulator fork, not stock QEMU. |
| WSL2/KVM | `wsl` not installed, and WSL2 needs the same missing hypervisor. |

WHPX is the accelerator this machine now runs. TCG remains the fallback for PCs
with no usable hypervisor — that is what the `potato` profile is for.

### Measured: Windows TCG vs Linux KVM

Same machine (i5-3210M / 6 GB), same Android-x86 images, two hosts. The
Windows column is TCG because this build has no usable hypervisor; the Linux
column is the same hardware running KVM from an Ubuntu Live USB — nothing was
installed and no disk was touched. Full test: [`docs/kvm-test-ubuntu.md`](docs/kvm-test-ubuntu.md).

| | **Windows без ускорения (TCG)** | **Linux с KVM** |
|---|---|---|
| Accelerator | TCG, pure software | KVM, hardware |
| Hypervisor | unavailable — `hvax64.sys` and `vid.dll` absent | available — `/dev/kvm`, **8 `vmx` flags** |
| Android 9.0-r2 → boot menu | **never** — no launcher after 70+ min | **~45 s** |
| Android 4.4-r5 → desktop | ~10 min | not tested |
| QEMU host RAM @ `-m 1024` | never settled | **1 144 508 KB (≈ 1.1 GB)** |
| QEMU host RAM @ `-m 512` | 764 – 780 MB | not tested |
| QEMU host RAM @ `-m 768` | 1002 – 1191 MB, still climbing | setup wizard hangs |
| QEMU host RAM @ `-m 1536` | 2209 – 2226 MB | not tested |
| First-run setup wizard | hangs | hangs at 768 / 896 / 1024 — guest bug, not RAM; bypass with `SETUPWIZARD=0` |

Read it as: **the hardware was never the limit.** The same CPU that cannot get
Android 9.0 to its boot menu in 70 minutes under Windows TCG reaches it in 45
seconds under Linux KVM. Under TCG the 500 MiB host budget was out of reach;
with WHPX and 4.4 at 384 MB it is met (426 MB host RSS, 59.3 s to the launcher —
see [Results](#results)).

> The `-m 768` and `-m 896` KVM runs reached the wizard and hung exactly like
> `-m 1024`, so they do **not** establish a lower memory bound — that hang is a
> guest bug. The real floor under KVM is still unmeasured.

### Known limitations

- **ARM-only APKs do not run.** x86 Android images need an ARM translation
  layer (`libhoudini` / `libndk_translation`), both proprietary and not
  redistributable. The `arm-bridge` module is a placeholder that documents
  this constraint rather than pretending to solve it.
- **TCG is slow, and that is the floor.** On the reference 2013 dual-core
  with no usable hypervisor, guest time runs at roughly 40% of real time.
  Android-x86 9.0-r2 never reached the launcher in 70+ minutes; 4.4-r5
  reaches a usable desktop in about ten. There is no configuration that
  makes TCG fast — only lighter guests. (On this machine WHPX now avoids it
  entirely; TCG stays the path for PCs without a usable hypervisor.)
- **QEMU's `-nodefaults` breaks Android boot completion.** The module that
  strips QEMU's default devices is a real compatibility trade-off: with it
  enabled, Android-x86 reaches the boot animation but `system_server` never
  finishes. Disabling the module lets the framework come up. Keep it off for
  Android.
- **WHPX depends on the QEMU build and three flags.** On this Windows 10
  19045 build WHPX works with QEMU 9.2.0, `-accel whpx`,
  `-machine kernel-irqchip=off` and `-cpu qemu64`. QEMU 11 crashes calling
  `WHvGetVirtualProcessorCpuidOutput` (absent from Win10's
  `WinHvPlatform.dll`) and the default in-kernel APIC freezes the guest
  timer. VT-x in BIOS is necessary but not sufficient — `doctor` probes the
  DLL. Details: [docs/whpx-working-2026-12-04.md](docs/whpx-working-2026-12-04.md).

### Stock QEMU packaging bugs worked around

The weilnetz Windows build shipped three defects that made `qemu-system-*`
unusable out of the box:

1. `libspice-server-1.dll` requires OpenSSL **3**, but only
   `libcrypto-4-x64.dll` was packaged → `0xC0000135` (DLL not found).
2. `SDL2.dll` was a 372 KB "wrapper" that fails to initialise
   (`ERROR_DLL_INIT_FAILED`, 1114) → replaced with the official 1785 KB build.
3. QEMU 11 has no default audio backend; `hda-duplex` aborts the launch
   unless an explicit `-audiodev` is given.

`doctor` detects case 1 by exit code `0xC0000135` and reports it.


---

## Documentation

Everything lives in [`docs/`](docs/):

| Document | What it covers |
|---|---|
| [portfolio/diagnostic-report-2026-12-04.md](docs/portfolio/diagnostic-report-2026-12-04.md) | Why the emulator was TCG-only, and what actually fixed it |
| [portfolio/metrics-2026-12-04.json](docs/portfolio/metrics-2026-12-04.json) | Raw runs, medians, failure modes |
| [hypervisor-restore-attempt.md](docs/hypervisor-restore-attempt.md) | The DISM attempt that did **not** restore Hyper-V |
| [android-boot-matrix-2026-12-10.md](docs/android-boot-matrix-2026-12-10.md) | Installed-image boot matrix (RAM levels, medians) |
| [ram-measurements.md](docs/ram-measurements.md) | Host RAM vs guest `-m` under TCG |
| [whpx-working-2026-12-04.md](docs/whpx-working-2026-12-04.md) | The exact working WHPX configuration |
| [kvm-test-ubuntu.md](docs/kvm-test-ubuntu.md) | Same hardware under Linux/KVM (Live USB) |

---

## Support

No donation links — just the useful kind of support:

- ⭐ **Star** the repository if it saved you time.
- 🐛 **Open an issue** if something breaks. The reports I got while fixing this
  project's own failures are exactly why `docs/` documents the dead ends too.

---

## License

MIT — see [LICENSE](LICENSE).
