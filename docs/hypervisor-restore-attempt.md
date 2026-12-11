# Attempting to restore Hyper-V / WHPX on Windows 10 Pro 19045 (stripped build)

Tested 2026-12-03. Rules observed: nothing deleted, formatted or overwritten;
disks, partitions, BIOS, bcdedit and the bootloader untouched; only official
Microsoft sources used; every error reproduced verbatim; no command retried
after failing.

## Starting point

| | |
|---|---|
| OS | Windows 10 Pro, build **19045.3803** (stripped/repack build) |
| CPU | Intel Core i5-3210M, VT-x on, EPT present |
| `HypervisorPresent` | `False` |
| Previously known missing | `hvax64.sys`, `vid.dll` — WHPX could not load |

## Stage 1 — official Media Creation Tool

- Source: `microsoft.com/software-download/windows10` → fwlink
  `go.microsoft.com/fwlink/?LinkID=2265055`
- Downloaded: `D:\ISO\MediaCreationTool_22H2.exe`, 19 463 448 bytes
- Authenticode: **Valid**, `CN=Microsoft Corporation, Redmond`
- SHA256: `690C8A63769D444FAD47B7DDECEE7F24C9333AA735D0BD46587D0DF5CF15CDE5`
- MCT produced `D:\ISO\Windows.iso` (4503 MB) — the tool names the file
  `Windows.iso` regardless of the requested name.
- Mounted as **F:** (label `ESD-ISO`, UDF). Payload: `sources\install.esd`,
  3791.4 MB.

## Stage 2 — restore point

`Checkpoint-Computer` failed first:

```
Type    : System.ArgumentException
Message : Не удалось выполнить операцию по следующей ошибке:
          служба восстановления, если она отключена или не используется
          для этого тома, отключена.
HResult : 0x80070057
```

Read-only diagnostics: 0 restore points, shadow storage 0 B used,
`SystemRestore\Config` key empty. Protection was then enabled manually by the
user in the System Properties dialog, and the point was created:

| SequenceNumber | Description | Created |
|---|---|---|
| 1 | `pre-dism-hypervisor` | 2026-12-03 14:06:46 |

## Image identification

```
dism /Get-WimInfo /WimFile:F:\sources\install.esd
Index : 1  Windows 10 Домашняя
Index : 2  Windows 10 Домашняя для одного языка
Index : 3  Windows 10 Для одного языка
Index : 4  Windows 10 Pro          <- target
```

## Attempt 1 — repair the component store: SUCCEEDED

```
dism /online /cleanup-image /restorehealth /source:esd:F:\sources\install.esd:4 /limitaccess
```

```
Image Version: 10.0.19045.3803
[==========================100.0%==========================]
The operation completed successfully.
DISM exit code: 0
```

The store accepted the official ESD as a source and reported success.

## Attempt 2 — enable HypervisorPlatform: FAILED (as before)

```
dism /online /enable-feature /featurename:HypervisorPlatform /all /source:esd:F:\sources\install.esd:4 /limitaccess
```

```
Error: 0x800f080c
Запрошенная функция "HypervisorPlatform" неизвестна.
Эта функция Windows не используется.
...
DISM exit code: -2146498548
```

### Attempt 2b — Microsoft-Hyper-V-All: FAILED identically

```
dism /online /enable-feature /featurename:Microsoft-Hyper-V-All /all /source:esd:F:\sources\install.esd:4 /limitaccess
```

```
Error: 0x800f080c
Запрошенная функция "Microsoft-Hyper-V-All" неизвестна.
DISM exit code: -2146498548
```

## Diagnosis — why `restorehealth` did not fix this

The online image carries only **27 features** and **28 packages** — a
Foundation-Package stripped down to a handful of client features. Full list:

```
LegacyComponents, DirectPlay, NetFx3, MediaPlayback, WindowsMediaPlayer,
SmbDirect, AppServerClient, Printing-PrintToPDFServices-Features,
SearchEngine-Client-Package, Printing-Foundation-Features,
Printing-Foundation-InternetPrinting-Client, Printing-Foundation-LPDPrintService,
Printing-Foundation-LPRPortMonitor, MicrosoftWindowsPowerShellV2Root,
MicrosoftWindowsPowerShellV2, Client-DeviceLockdown, Client-EmbeddedShellLauncher,
Client-EmbeddedBootExp, Client-EmbeddedLogon, Client-KeyboardFilter,
Client-UnifiedWriteFilter, NetFx4-AdvSrvs, NetFx4Extended-ASPNET45,
SMB1Protocol, SMB1Protocol-Client, SMB1Protocol-Server, SMB1Protocol-Deprecation
```

- **No `HypervisorPlatform`, no `Microsoft-Hyper-V-*` feature exists online.**
- **No Hyper-V package exists online** (`dism /online /get-packages` → none).
- `restorehealth` repairs payload files of components the image *knows about*;
  it does not re-register feature definitions that were stripped out of the
  Foundation-Package. Hence: repair succeeds, `/enable-feature` still answers
  "unknown feature" (`0x800f080c`).
- Direct inspection of the ESD's feature list was not possible read-only:
  `/Get-Features /WimFile:...` and `/Mount-Image /WimFile:...` both return
  `Error: 87` for `.esd` — DISM cannot service an ESD without exporting it to
  a WIM first, which was out of scope (no improvising beyond the given steps).

## Read-only state after all attempts

| Check | Result |
|---|---|
| `systeminfo` Hyper-V block | `VM Monitor Mode Extensions: Yes` (VT-x visible; no hypervisor) |
| `C:\Windows\System32\hvix64.exe` | **absent** |
| `C:\Windows\System32\hvax64.dll` | absent |
| `C:\Windows\System32\vid.dll` | absent |
| `C:\Windows\System32\WinHvPlatform.dll` | present |
| `C:\Windows\System32\drivers\hvax64.sys` | absent |
| `qemu-system-x86_64 -accel help` | `tcg`, `whpx` (whpx listed but unusable) |
| `HypervisorPresent` | `False` |
| Restore point #1 | intact |
| Reboot required | **no** — `Image session has been closed. Reboot required=no.` |

No feature was enabled, so the planned post-reboot verification (systeminfo /
hvix64.exe / qemu whpx / Android 9 boot timing) has nothing to verify — those
read-only checks were run now instead and are recorded above.

## Conclusion

**Hyper-V/WHPX cannot be restored by DISM on this build.** The payload files
are gone from the component store *and* the feature definitions were removed
from the image's Foundation-Package; `restorehealth` from a genuine Microsoft
ESD reports success but cannot reintroduce features the online manifest no
longer lists. `0x800f080c` is not a source-access problem — `/limitaccess`
with the correct index was accepted by DISM.

Paths that were **not** taken here, because they go beyond the agreed steps:

1. **In-place upgrade repair** — running `setup.exe` from the mounted official
   ISO over the existing install rewrites the component store and feature
   manifests; this is the standard way to bring back stripped features while
   keeping files and apps. Requires a reboot and ~30–60 min.
2. **Offline servicing** — exporting `install.esd` to `install.wim`, mounting
   it, and adding `Microsoft-Hyper-V-Package` to the online image with
   `/Add-Package /PackagePath`. Touches the live image; riskier.

Until one of those is done, Featherdroid on this machine stays on
**TCG + Android 4.4-r5**, as `featherdroid doctor` reports.

## Reproduction

```text
dism /online /cleanup-image /restorehealth /source:esd:F:\sources\install.esd:4 /limitaccess   -> 0
dism /online /enable-feature /featurename:HypervisorPlatform        /source:esd:...:4 /limitaccess -> 0x800f080c
dism /online /enable-feature /featurename:Microsoft-Hyper-V-All     /source:esd:...:4 /limitaccess -> 0x800f080c
dism /online /get-features /English    -> 27 features, none Hyper-V
dism /online /get-packages /English    -> 28 packages, no Hyper-V
```
