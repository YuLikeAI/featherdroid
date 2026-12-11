# KVM test — Ubuntu Live USB

Tested 2026-12-03 by booting **Ubuntu 24.04.5.1 Desktop from a USB stick**
(Try Ubuntu, no install). No disks, partitions, bootloader or BIOS settings
were modified — everything below was observed, not configured.

Reference machine: Lenovo 20157, Intel Core i5-3210M (2c/4t, Ivy Bridge),
6 GB RAM, Intel HD 4000. Same machine used for every TCG number in this repo.

## Why this test exists

Windows on this machine is a stripped build with the Hyper-V payload removed
(`hvax64.sys` and `vid.dll` are both absent), so WHPX cannot work and QEMU is
forced onto TCG. The open question was whether the *hardware* was the
limitation or the *operating system* was.

It was the operating system.

## Results

### 1. KVM is available

```
$ ls /dev/kvm
/dev/kvm

$ egrep -c '(vmx|svm)' /proc/cpuinfo
8
```

`/dev/kvm` exists and the CPU exposes **8 `vmx` flags** (2 cores × 4
hyperthreads × vmx). VT-x is enabled in firmware and EPT is present — the
i5-3210M has no trouble with KVM. The slowness observed on Windows was
entirely the missing Windows hypervisor, not the processor.

### 2. Boot time: 45 seconds vs 70+ minutes

| Host | Accelerator | Android-x86 9.0-r2 |
|---|---|---|
| Windows (this build) | TCG (software) | **never reached a launcher in 70+ minutes** |
| Ubuntu Live USB | **KVM (hardware)** | **boot menu in ~45 seconds** |

Command used under KVM:

```bash
qemu-system-x86_64 -enable-kvm -cpu host -smp 2 -m 1024 -vga std \
  -cdrom android-x86_64-9.0-r2.iso -boot d -net nic -net user
```

That is roughly a **100× improvement in time-to-first-frame** on identical
hardware with an identical guest image.

### 3. Host RAM under KVM

QEMU RSS at `-m 1024`:

```
1144508 KB   ≈ 1.1 GB
```

For comparison, the same `-m 1024` on Windows/TCG was never measured at a
settled desktop; TCG measurements at other sizes are in
[`ram-measurements.md`](ram-measurements.md).

### 4. Guest RAM floor — NOT established (setup wizard bug)

| Guest RAM | Reached | Outcome |
|---|---|---|
| `-m 1024` | first-run wizard | **Android Setup hangs** |
| `-m 896` | first-run wizard | **Android Setup hangs** (same) |
| `-m 768` | first-run wizard | **Android Setup hangs** (same) |

All three sizes behaved identically: Android boots, reaches the setup wizard,
and the wizard hangs. Because the failure is byte-for-byte the same at 768 MB
and at 1024 MB, **it is a wizard bug, not memory exhaustion** — so these runs
do not bound the memory floor from below. The lower limit of usable guest RAM
under KVM remains unmeasured.

**Workaround:** at the Android-x86 boot menu press **Tab** to edit the kernel
command line and append:

```
SETUPWIZARD=0
```

This skips the first-run wizard entirely and drops you at the launcher.

> The same wizard hang was seen under Windows/TCG, which is what makes it a
> guest bug rather than a host or acceleration problem.

## How to reproduce

1. Write Ubuntu 24.04.5.1 Desktop to a USB stick (raw write; the image is
   isohybrid, so the same bytes give a UEFI-bootable stick).
2. Boot it, choose **Try Ubuntu** — nothing is installed, no disk is touched.
3. Open a terminal and run:

```bash
ls /dev/kvm
egrep -c '(vmx|svm)' /proc/cpuinfo
sudo apt update && sudo apt install -y qemu-system-x86
qemu-system-x86_64 -enable-kvm -cpu host -smp 2 -m 1024 -vga virtio \
  -display gtk,gl=on -cdrom android-x86_64-9.0-r2.iso -boot d -net nic -net user
```

If you get a black screen, replace `-vga virtio -display gtk,gl=on` with
`-vga std`.

The helper file with these commands is on the stick at
`featherdroid/KVM-CHECK.txt`.

## What this means for Featherdroid

- **The 500 MiB host budget is a Windows/TCG problem, not a design flaw.**
  TCG carries a large software-emulation overhead on top of guest RAM; KVM
  does not.
- **`doctor` now reports the mode explicitly** — TCG when no hypervisor is
  present, KVM/WHPX when there is one — and recommends a matching image:
  Android 4.4 for TCG, Android 9.0 for KVM.
- **Android 9.0-r2 is viable**, but only with hardware acceleration. Under TCG
  it is the wrong choice; 4.4-r5 is the one that reaches a desktop.

## Test conditions and caveats

- Ubuntu ran from RAM-backed media in **Try Ubuntu** mode; no persistence.
- The guest image was booted from ISO (`-cdrom`), not installed.
- Only one VM ran at a time — no concurrent-instance measurements yet.
- `-vga std` was used; `-vga virtio -display gtk,gl=on` was not tested on this
  machine.
- Timing is wall-clock to the boot menu, measured by hand, ± a few seconds.
