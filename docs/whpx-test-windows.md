# Whpx test on Windows 10 after Hyper-V restore

> **Superseded 2026-12-04.** The failure below was caused by the
> `-accel whpx,thread=multi` flag and the QEMU 11 build, not by a broken
> hypervisor. WHPX works — see [whpx-working-2026-12-04.md](whpx-working-2026-12-04.md).

Test performed 2026-12-03 after enabling Hyper-V via DISM and reboot.

## Ausgangslage

- Windows 10 Pro 19045 stripped build, after in-place upgrade with official ISO.
- Hyper-V feature `HypervisorPlatform` and related features enabled.
- `HypervisorPresent = True` (CIM).
- `HvHost` service running.
- QEMU binary lists `whpx` as supported accelerator.
- Featherdroid `doctor` reports `WHPX hardware acceleration available`.

## Test

Ran QEMU manually with Whpx and Android-x86 64 9.0-r2 ISO:

```text
qemu-system-x86_64 -accel whpx,thread=multi -cpu max -smp 2 -m 768 -cdrom android-x86_64-9.0-r2.iso -boot d -display none -nographic -snapshot -serial null
```

Also ran `featherdroid run` with Whpx profile (budget adjusted to ceiling 1200 MiB).

## Ergebnis

Both attempts exited with **exit code 1** immediately, without visible output. No Android boot menu appeared.

## Interpretation

Despite Hyper-V being enabled and `HypervisorPresent = True`, QEMU's Whpx backend does not work on this Windows build. Possible reasons:

1. QEMU's Whpx implementation may require additional Windows Hypervisor Platform components that are not fully functional in this stripped build.
2. The `thread=multi` option may cause issues; tried with and without (in featherdroid config `thread=multi` is used by default).
3. The Android-x86 9.0 image may require features not provided by Whpx (but the same image worked under KVM in Ubuntu Live USB).

## Vergleich mit KVM in Ubuntu

Under Linux KVM (Ubuntu Live USB), the same Android 9.0 image booted to the menu in ~45 seconds. Whpx on Windows did not boot.

## Empfehlung

- For this machine, use **TCG + Android 4.4-r5** as the working configuration (`featherdroid profile low-end` with `accel = Tcg`).
- Whpx may require a full, unmodified Windows installation with all Hyper-V components present. In-place upgrade restored the features, but Whpx still not functional—likely due to build-specific issues.

## Status

- Hyper-V feature: enabled (dism succeed)
- HypervisorPresent: True
- QEMU Whpx: not functional (exit code 1)
- Working accelerator: TCG
- Working image: android-x86-4.4-r5.iso
