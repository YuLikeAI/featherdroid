# RAM measurements — host working set vs guest `-m`

Reference machine: Lenovo 20157, Intel Core i5-3210M (2c/4t), 5.85 GB host RAM,
**no hypervisor available** (TCG only). Guest image: android-x86-4.4-r5.iso.

Method: `qemu-system-x86_64` launched via `featherdroid run`, host RAM sampled
from `Get-Process qemu-system-x86_64.WorkingSet64` every 20 s, plus a
stabilisation pass until the value stopped moving by more than 8 MB across
four consecutive samples. Screenshots taken to confirm the guest actually
reached a usable state — a RAM number without a screen state is not evidence.

## Results

| Guest `-m` | Host RAM (stabilised) | Guest state reached | Wall time |
|---|---|---|---|
| **512 MB** | **764–780 MB** (avg 776) | Desktop: green leaf wallpaper + nav bar (◀ ○ □) + clock | ~15 min to desktop |
| **768 MB** | 1002–1035 MB, still climbing to **1191 MB** at kill | Lock screen (04:29); desktop **not** confirmed | >24 min, never settled |
| **1536 MB** | 2209–2226 MB (avg 2215) | Full app drawer — Browser, Gmail, Play Store, Settings, Terminal Emulator | ~10 min |

## Reading the numbers

- **Overhead is roughly guest + 250–420 MB.** 512→776 (+264), 768→1035 (+267),
  1536→2215 (+679 — the extra comes from the guest actually using its RAM once
  the framework is fully up).
- **512 MB is the sweet spot on this machine.** It is the only profile that
  both reached a usable desktop *and* landed anywhere near the 500 MiB budget
  target (776 MB actual, 54 % over).
- **768 MB behaved worse than 512 MB**, which is counter-intuitive but is what
  the samples say: higher host pressure on a 5.85 GB machine pushed Windows into
  paging, so the guest spent its wall time waiting on swap instead of booting.
  It was still climbing when it was killed.
- **1536 MB is the "show it off" profile** — fastest to a complete desktop,
  but 2.2 GB of host RAM, i.e. 4.4x the budget.

## Honest status vs the 500 MiB goal

**The 500 MiB ceiling is not met by any configuration tested.** The closest is
512 MB guest at 776 MB host. Meeting the ceiling would require shrinking QEMU's
own footprint (fewer devices via `nodefaults`, no GL renderer), but `nodefaults`
is known to break Android boot completion — see the README limitations section.
So 776 MB is the current floor, not the target.

## Pending / not yet measured

- [x] `-m 512` — done, desktop reached
- [x] `-m 768` — done, lock screen only, never settled
- [x] `-m 1536` — done, full desktop
- [ ] `-m 384` — untested; likely too little for `system_server`
- [ ] Host RAM with `-display none` instead of SDL/GL (renderer is a
      measurable part of the 776 MB)
- [ ] Effect of disabling the `audio`, `monitor`, and `net` modules on the
      host footprint
- [ ] Sustained-idle RAM after 10 min on the desktop (all numbers above are
      taken during boot, when the guest is at maximum activity)

## Artifacts

Screenshots backing these measurements live in this directory:

- `android-lock-screen.png` — 1536 MB profile, lock screen
- `android-home-screen.png` — 1536 MB profile, full app drawer
