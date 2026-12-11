# WHPX acceleration — working (2026-12-04)

The earlier conclusion ("WHPX is impossible on this build") was **correct at the
time and wrong after the repair**: before 2026-12-03 there simply was no
hypervisor on this machine (`HypervisorPresent = False`, no `hvix64.exe` or
`vid.dll`). Once the hypervisor was back, WHPX worked with the right QEMU build
and three specific flags. Android-x86 now boots under hardware acceleration
instead of TCG.

## How the hypervisor came back

Not via DISM. `dism ... /restorehealth` against the official ESD reported success,
but `enable-feature HypervisorPlatform` still answered `0x800f080c` ("unknown
feature") — the stripped image had the Hyper-V *feature definitions* removed, not
just the payload files. What actually restored the hypervisor was an **in-place
upgrade of Windows from the official ISO** (2026-12-03 18:24). Protocol:
[hypervisor-restore-attempt.md](hypervisor-restore-attempt.md).

## What was actually wrong

| Symptom | Real cause |
|---|---|
| `featherdroid run` with Whpx exited with code 1, no output | The synthesized argv contained `-accel whpx,thread=multi`; this QEMU has no `thread` property on the WHPX accelerator, so it aborts before doing anything |
| `qemu-system-x86_64 -accel whpx` crashed with `0xC0000005` (module `unknown`, offset `0x0`) | QEMU **11.1.90** references `WHvGetVirtualProcessorCpuidOutput`, which does not exist in Windows 10 19045's `WinHvPlatform.dll` (10.0.19041.3636). The unresolved function pointer is called → null-pointer crash |
| QEMU 9.2 started but the guest timer froze at the boot menu (`Automatic boot in 60 seconds...` never counted down) | Windows 10's in-kernel WHPX APIC fails to deliver interrupts (`injection failed, MSI ... lost`). Userspace irqchip fixes it |
| QEMU 9.2 with `-cpu max` died with `WHPX: Unexpected VP exit code 4` | Invalid VP register value — an XSAVE/feature combination this WHPX build cannot handle. `-cpu qemu64` is safe |

The hypervisor payload is genuinely present now: `hvix64.exe`/`hvax64.exe`
10.0.19041.3803, `vid.dll` 10.0.19041.4522, `WinHvPlatform.dll` present,
`HvHost` running, `HypervisorPresent = True`, `HypervisorPlatform` feature
enabled. `WHvGetCapability(HypervisorPresent)` returns `hr=0x00000000`,
`present=1`.

## Working configuration

```text
QEMU        9.2.0 (v9.2.0-12071-g3dd0aeb44b), installed at D:\qemu92
accel       whpx               (plain, no thread= option)
machine     kernel-irqchip=off
cpu         qemu64
guest memory 1024 MB, 2 cpus
image       android-x86-4.4-r5.iso (default), android-x86_64-9.0-r2.iso also boots
```

`D:\FeatherdroidData\featherdroid.toml` now has `accel = "Whpx"`,
`modules.accel-whpx = true`, `modules.accel-tcg = false`,
`qemu_binary = 'D:\qemu92\qemu-system-x86_64.exe'`.

Generated command line:

```text
qemu-system-x86_64 -name featherdroid -accel whpx -machine kernel-irqchip=off \
  -cpu qemu64 -smp 2 -m 1024 -cdrom ...android-x86-4.4-r5.iso -boot d \
  -display sdl -vga std -netdev user,id=net0,... -device virtio-net-pci,netdev=net0 \
  -device virtio-tablet-pci -snapshot -monitor tcp:127.0.0.1:4444,server,nowait -serial none
```

## Measured on this machine (i5-3210M, 6 GB)

Metric used here: time from QEMU launch to the first Android graphics frame
(3 runs per accelerator, same ISO, guest 1024 MB / 2 vCPU):

| Run | Result |
|---|---|
| Android-x86 4.4-r5, first frame, WHPX | **23.1 s** median (23.1–25.7), 3 runs |
| Android-x86 4.4-r5, first frame, TCG | **72.4 s** median (69.7–76.2), 3 runs |
| QEMU RSS at first frame, WHPX / TCG | 712.5 MB / 606.7 MB median |
| Android-x86 9.0-r2, boot menu | < 15 s |
| Android-x86 9.0-r2, Android boot logo | ~75 s; still there at 5 min |
| Android-x86 4.4-r5, setup wizard "Welcome" | ~140 s (single observation) |

Time to the launcher/desktop is **not verified here**: the live ISO's first-boot wizard
blocks it (4.4 initrd has no `SETUPWIZARD` support and the wizard loops; 9.0 with
`SETUPWIZARD=0` stays on the boot logo at 1024 MB).

> **Updated 2026-12-10.** The 9.0 logo hang was **not** a CPU-model / SSE4.2 issue.
> The installer writes a `menu.lst` line without `androidboot.hardware=...`, so
> `ro.hardware` is empty, `init.android_x86_64.rc` never gets imported and `zygote`
> never starts. With `androidboot.hardware=android_x86_64` **and plain `qemu64`**
> the installed 9.0 image reaches the launcher (61 s at 1024 MB, median of 3).
> `-cpu host` does not exist for WHPX in QEMU 9.2; `Nehalem`/`SandyBridge`/`Westmere`
> were tested and behave the same as `qemu64`. Details:
> [android-boot-matrix-2026-12-10.md](android-boot-matrix-2026-12-10.md).

A clean desktop number needed an installed, provisioned image; that became stage 2
— see [docs/portfolio/diagnostic-report-2026-12-04.md](portfolio/diagnostic-report-2026-12-04.md).

The old "~10 min to a usable desktop under TCG" note is a different metric and is not
comparable with the first-frame numbers above.

## Code change

`src/qemu.rs`:

- `Accel::Whpx` emits `-accel whpx` (no `thread=multi`).
- It also emits `-machine kernel-irqchip=off`.
- CPU model is `qemu64` for WHPX and `max` for TCG.

Build note: the workspace path is non-ASCII, so the release build needs an
ASCII target directory:

```powershell
$env:CARGO_TARGET_DIR = "C:\Temp\opencode\fd-target"
cargo build --release
```

The resulting 1.1 MB binary is placed at `featherdroid.exe` in the project root.

## Reproduce manually

```powershell
& "D:\qemu92\qemu-system-x86_64.exe" -accel whpx -machine kernel-irqchip=off `
  -cpu qemu64 -smp 2 -m 1024 `
  -cdrom "D:\FeatherdroidData\images\android-x86-4.4-r5.iso" -boot d `
  -display sdl -vga std
```

If a future Windows update ships a newer `WinHvPlatform.dll` (with
`WHvGetVirtualProcessorCpuidOutput`), QEMU 11 may be usable again — but there is
no reason to move off 9.2 on this hardware.

## Status

**Stage 1 closed on 2026-12-11.** WHPX is the accelerator in use, the restore
protocol and the first-frame measurements are documented here and in
[portfolio/diagnostic-report-2026-12-04.md](portfolio/diagnostic-report-2026-12-04.md).
Time-to-desktop numbers for installed images belong to stage 2:
[android-boot-matrix-2026-12-10.md](android-boot-matrix-2026-12-10.md).
