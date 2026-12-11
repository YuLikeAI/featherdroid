# Hardware acceleration — state of play and options

Consolidated notes. Written down so the reasoning is not lost between sessions.

## Machine facts (all verified, not assumed)

| Fact | Value | How verified |
|---|---|---|
| CPU | Intel Core i5-3210M, 2c/4t, Ivy Bridge (family 6 model 58) | `Win32_Processor` |
| VT-x in firmware | **enabled** | `VirtualizationFirmwareEnabled = True` |
| EPT (SLAT) | **present** | `SecondLevelAddressTranslationExtensions = True` |
| Hypervisor running | **no** | `HypervisorPresent = False` |
| VBS / HVCI | **off** | `Win32_DeviceGuard`: VBS=0, CodeIntegrity=0, SecurityServicesRunning=0 |
| Boot mode | **UEFI** | `bcdedit {bootmgr}` → `\EFI\Microsoft\Boot\bootmgfw.efi`; `{current}` → `winload.efi`; ESP present on disk 0; `GetFirmwareEnvironmentVariable` → err 1314 not err 1 |
| RAM | 5.85 GB | `Win32_OperatingSystem` |
| Disks | 0 = Netac SSD 128 GB (C:, 78 GB free), 1 = ST1000LM024 931 GB (D:) | `Get-Disk` |
| Windows | 10 Pro 19045, **heavily stripped build** | `winload.efi` description |

**Conclusion: the CPU is not the bottleneck.** VT-x + EPT are on, firmware allows
it, and no hypervisor is squatting on the hardware. The bottleneck is the
stripped Windows, which had its Hyper-V payload removed.

## The four acceleration paths

### A. WHPX on Windows (Featherdroid's only QEMU-compatible option)

QEMU 11 x86_64 exposes exactly two accelerators: `tcg` and `whpx`. (The i386
binary exposes `tcg` only — no whpx at all.) So for Featherdroid-as-QEMU-wrapper,
WHPX is the *only* hardware path on Windows.

Blockers found so far (each verified, not assumed):

1. **`vid.dll` is missing** — and this is why `WinHvPlatform.dll` refuses to
   load. It is a *regular* (not delay-load) import, so `LoadLibraryW` fails
   with error **126 `ERROR_MOD_NOT_FOUND`** before QEMU gets anywhere. Every
   other import resolves (API-set contracts go through `ApiSetSchema.dll`,
   `ntll.dll` is present). `vid.dll` is absent from `System32` **and** from
   WinSxS. It belongs to the Hyper-V *Virtual Machine Stack — VID* component
   (cf. the surviving `microsoft-hyper-v-vstack-vid.resources` manifest, which
   is only the Russian language resource, not the binary).
2. **`hvax64.sys` (the hypervisor itself) is absent** from `System32\drivers`
   and from WinSxS. Without it there is no hypervisor to attach to.
3. **`servicing\Packages\*Hyper*` and `servicing\Manifests\*Hyper*` are both
   empty** on the running system — the packages were unregistered, not just
   their files deleted.
4. **`dism /get-features /online` returns only 41 features**, all from
   `Microsoft-Windows-Foundation-Package`. No Hyper-V feature is listed.
   `dism /get-featureinfo /featurename:HypervisorPlatform` → `0x800f080c`
   "unknown feature, this version of Windows does not include it". Same for
   `VirtualMachinePlatform`.
5. **WinSxS does still hold 20 Hyper-V component manifests** — including
   `hyperv-winhvplatform`, `hyperv-winhvemulation`, `microsoft-hyper-v-winhv`,
   `microsoft-hyper-v-kmcl`, `microsoft-hyper-v-vmbus`. So the component
   store is *partially* intact; what is missing is the hypervisor binary and
   the VID payload.

QEMU's own error confirms the chain:
`-accel whpx: Could not load library WinHvPlatform.dll.` →
`failed to initialize whpx: Function not implemented`.

**Proposed variant:** point DISM at an external official ISO:

```
dism /online /enable-feature /featurename:HypervisorPlatform /all ^
     /source:wim:X:\sources\install.wim:1 /limitaccess
```

Nothing is erased by `/enable-feature`. Requires an **official** Microsoft
Windows 10 22H2 ISO, not a repacked build.

> **Pre-analysis — this command will probably NOT work as written.**
> `/Source` supplies *payload files* for a feature DISM already knows about.
> It does not re-register a missing feature definition. Here the definition
> itself is gone: `dism /get-featureinfo /featurename:HypervisorPlatform`
> returns `0x800f080c` ("this version of Windows does not include this
> feature") and `/get-features /online` lists only 41 features, all from
> `Microsoft-Windows-Foundation-Package`. So the likely failure is
> *unknown feature*, not *missing files*.
>
> The command that actually targets missing manifests is:
>
> ```
> dism /online /cleanup-image /restorehealth /source:wim:X:\sources\install.wim:1
> ```
>
> which repairs the component store (manifests included) from the source,
> after which `/enable-feature` may resolve. `/RestoreHealth` was attempted
> once *without* a source and aborted mid-run; with a matching source it is a
> different operation. Still untested either way — needs the official ISO.

**ISO acquisition status: blocked by Microsoft's anti-bot.** The public
`software-download-connector/api/` serves the SKU list (Russian = SKU
`16086`) but rejects the download-link step with
`ErrorSettings.SentinelReject`. Verified from both curl (multiple header/
session/fingerprint variants) and a real browser context. The ISO *page*
itself is served fine — only link issuance is gated. Not pursuing this
further: working around it would mean circumventing anti-bot protection.

> **Warning — do not use the ISOs already sitting on D:.** They are third-party
> repacks (`19045.3803_Compact_x64_by_Flibustier.iso`,
> `Win10_Pro_22H2_19045.3324_by_SLMP&Revision_x64_ru.iso`, etc.). Feeding a
> modified WIM to DISM as a `/source` can stage modified system files. Use an
> official microsoft.com ISO for this.

### B. Linux + KVM (best raw performance, needs a boot decision)

i5-3210M has VT-x + EPT and they are on → `/dev/kvm` should work in Linux.
KVM would take boot times from ~10-20 min down to seconds.

Cost: either a Live USB (no install, changes lost on reboot) or a dual-boot
partition. Dual-boot plan if taken:
- Cut **40-50 GB from C:** (78 GB free), leave the rest for Windows
- **Do not touch D:** — all user data is there
- Prefer **Lubuntu** or **Ubuntu Server** — 6 GB RAM / 2 cores wants a light DE
- Intel HD 4000 has good Linux drivers, which helps Android rendering

**Trade-off to remember:** booting Linux replaces the Windows session, so
OpenCode (which runs on Windows) goes away for that session.

### C. VirtualBox / VMware on Windows (uses VT-x directly — no Hyper-V needed)

Worth noting because it sidesteps the entire Hyper-V problem: VirtualBox talks
to VT-x through its own kernel driver (`VBoxDrv.sys`), not through Windows
Hypervisor Platform. With `HypervisorPresent = False` there is no Hyper-V to
conflict with, so VirtualBox should get **full VT-x acceleration**.

- Available via winget: `Oracle.VirtualBox 7.2.22`
- No `VBoxDrv.sys` present yet → no leftover conflict
- **Limitation:** this accelerates *VirtualBox*, not QEMU. Featherdroid wraps
  QEMU, so it would not benefit directly — but it would prove the hardware
  runs Android fast on this machine.

### D. Stay on TCG (current state)

Works, proven end-to-end, but slow: ~10 min to a usable Android 4.4 desktop,
guest time at roughly 40% of real time. Only path Featherdroid uses today.

## Measured host RAM (Featherdroid + QEMU, TCG)

| Guest `-m` | Host RAM | Reached |
|---|---|---|
| 512 MB | 764–780 MB | Desktop |
| 768 MB | 1002–1191 MB, never settled | Lock screen only |
| 1536 MB | 2209–2226 MB | Full app drawer |

Full detail: `ram-measurements.md`. **The 500 MiB budget is not met by any
tested profile** — closest is 512 MB guest at 776 MB host.

## USB stick task status

- Flash = **disk 3**, Kingston DataTraveler 3.0, 14.4 GB, USB, letter **G:**
  (NTFS, label `ESD-ISO`, contents: only `System Volume Information`, 0.04 GB used)
- Disk 2 = card reader with **no media** — not a target
- Disks 0 and 1 = internal SATA — **never touch**
- BIOS mode = **UEFI** → write as **GPT/UEFI**
- **Not written yet** — waiting for explicit confirmation before erasing disk 3

## Proven end-to-end facts about Featherdroid

Android-x86 4.4-r5 reaches a usable desktop under pure TCG. Nine real bugs
fixed along the way (see README). Screenshots: `android-lock-screen.png`,
`android-home-screen.png`.
