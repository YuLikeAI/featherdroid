//! Guest sanity checks.
//!
//! Some combinations are not "slow" — they are broken, and the failure looks like a
//! hang or a reboot loop. Every rule below comes from measurements on the reference
//! machine, not from folklore: see `docs/android-boot-matrix-2026-12-10.md`.
//!
//! The checks stay advisory except for one case: Android 4.4 with more than one vCPU
//! panics the 3.10 kernel on start, so that combination is refused outright.

use crate::config::{Accel, Config};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Android {
    V44,
    V90,
    Unknown,
}

impl Android {
    pub fn label(self) -> &'static str {
        match self {
            Android::V44 => "Android 4.4",
            Android::V90 => "Android 9.0",
            Android::Unknown => "unknown image",
        }
    }
}

/// Explicit `guest` in the config wins; otherwise guess from the image file name.
///
/// The name is only a hint — it is used to *warn*, never to silently change settings.
pub fn detect(cfg: &Config) -> Android {
    match cfg.guest.trim().to_ascii_lowercase().as_str() {
        "android4.4" | "4.4" | "android44" => return Android::V44,
        "android9.0" | "9.0" | "android9" => return Android::V90,
        _ => {}
    }

    let name = cfg
        .image_path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    if name.contains("4.4") || name.contains("android44") {
        Android::V44
    } else if name.contains("9.0") || name.contains("android9") {
        Android::V90
    } else {
        Android::Unknown
    }
}

/// Checks worth telling the user about. `true` means "this cannot work".
pub fn issues(cfg: &Config) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    let guest = detect(cfg);

    // The 4.4 panic only happens with the userspace irqchip, i.e. under WHPX.
    if cfg.accel == Accel::Whpx {
        if guest == Android::V44 && cfg.cpus > 1 {
            out.push((
                true,
                format!(
                    "Android 4.4 on {} vCPUs will panic before init: the 3.10 kernel prints \
                     \"IO-APIC + timer doesn't work\" and reboots. 4.4 needs exactly 1 vCPU \
                     (measured). Fix: `featherdroid profile android44`.",
                    cfg.cpus
                ),
            ));
        }
        if guest == Android::V90 && cfg.cpus < 2 {
            out.push((
                false,
                "Android 9.0 wants 2 vCPUs: on one vCPU it did not finish booting at 768 MB \
                 within 400 s. Measured: 61.4 s on 2 vCPUs vs 78.9 s on 1."
                    .to_string(),
            ));
        }
    }

    match guest {
        Android::V44 if cfg.memory_mb > 512 => out.push((
            false,
            format!(
                "Android 4.4 measured best at 384 MB (59.3 s to launcher, 426 MB host RSS). \
                 At 512 MB it took 104.6 s / 554 MB, at 1024 MB 119.2 s / 1064 MB. Extra RAM \
                 buys nothing here (current: {} MB).",
                cfg.memory_mb
            ),
        )),
        Android::V44 if cfg.memory_mb < 192 => out.push((
            false,
            format!(
                "Android 4.4 at {} MB is below the measured floor: at 160 MB it never reached \
                 the launcher in 300 s; at 192 MB it did, but took 205.7 s.",
                cfg.memory_mb
            ),
        )),
        Android::V90 if cfg.memory_mb < 768 => out.push((
            false,
            format!(
                "Android 9.0 never reached the launcher below 768 MB at {} MB. At 640 MB it \
                 reboot-loops rather than booting slowly (15-minute run); at 704 MB it drops to \
                 a console shell. Minimum measured working config: 768 MB, reliable: 1024 MB.",
                cfg.memory_mb
            ),
        )),
        Android::V90 if cfg.memory_mb == 768 => out.push((
            false,
            "Android 9.0 at 768 MB is the edge: 2 of 3 measured runs reached the launcher \
             (69.0 and 77.9 s), the third stalled on the boot logo for 300 s. 1024 MB was \
             3 of 3 (61.4 s)."
                .to_string(),
        )),
        _ => {}
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn cfg(image: &str, cpus: u32, mem: u64, accel: Accel) -> Config {
        let mut c = Config::new(PathBuf::from("C:/fd-test"));
        c.image_path = PathBuf::from(image);
        c.cpus = cpus;
        c.memory_mb = mem;
        c.accel = accel;
        c
    }

    #[test]
    fn detects_from_explicit_field_first() {
        let mut c = cfg("C:/images/whatever.qcow2", 1, 512, Accel::Whpx);
        c.guest = "android9.0".into();
        assert_eq!(detect(&c), Android::V90);
    }

    #[test]
    fn falls_back_to_file_name() {
        assert_eq!(detect(&cfg("C:/i/android44-inst.qcow2", 1, 512, Accel::Whpx)), Android::V44);
        assert_eq!(detect(&cfg("C:/i/android9.qcow2", 2, 1024, Accel::Whpx)), Android::V90);
        assert_eq!(detect(&cfg("C:/i/android-x86-4.4-r5.iso", 1, 512, Accel::Whpx)), Android::V44);
        assert_eq!(detect(&cfg("C:/i/random.qcow2", 2, 1024, Accel::Whpx)), Android::Unknown);
    }

    #[test]
    fn android44_on_two_vcpus_is_fatal() {
        let issues = issues(&cfg("C:/i/android44.qcow2", 2, 512, Accel::Whpx));
        assert!(issues.iter().any(|(fatal, _)| *fatal));
    }

    #[test]
    fn android44_on_one_vcpu_is_clean() {
        let at512 = issues(&cfg("C:/i/android44.qcow2", 1, 512, Accel::Whpx));
        assert!(!at512.iter().any(|(fatal, _)| *fatal));
        let clean = issues(&cfg("C:/i/android44.qcow2", 1, 384, Accel::Whpx));
        assert!(clean.is_empty(), "384 MB / 1 vCPU should raise nothing: {clean:?}");
    }

    #[test]
    fn android44_above_512_warns() {
        let issues = issues(&cfg("C:/i/android44.qcow2", 1, 1024, Accel::Whpx));
        assert!(!issues.is_empty());
        assert!(!issues.iter().any(|(fatal, _)| *fatal));
    }

    #[test]
    fn android44_below_floor_warns() {
        let issues = issues(&cfg("C:/i/android44.qcow2", 1, 160, Accel::Whpx));
        assert!(!issues.is_empty());
    }

    #[test]
    fn android44_on_two_vcpus_is_fine_under_tcg() {
        let issues = issues(&cfg("C:/i/android44.qcow2", 2, 512, Accel::Tcg));
        assert!(!issues.iter().any(|(fatal, _)| *fatal));
    }

    #[test]
    fn android9_below_768_warns() {
        let issues = issues(&cfg("C:/i/android9.qcow2", 2, 640, Accel::Whpx));
        assert!(!issues.is_empty());
        assert!(!issues.iter().any(|(fatal, _)| *fatal));
    }

    #[test]
    fn android9_on_one_vcpu_warns() {
        let issues = issues(&cfg("C:/i/android9.qcow2", 1, 1024, Accel::Whpx));
        assert!(!issues.is_empty());
    }

    #[test]
    fn android9_768_is_the_edge_and_1024_is_clean() {
        let edge = issues(&cfg("C:/i/android9.qcow2", 2, 768, Accel::Whpx));
        assert!(edge.iter().any(|(fatal, m)| !*fatal && m.contains("edge")));
        assert!(!edge.iter().any(|(fatal, _)| *fatal));
        let ok = issues(&cfg("C:/i/android9.qcow2", 2, 1024, Accel::Whpx));
        assert!(ok.is_empty(), "1024 MB / 2 vCPU should raise nothing: {ok:?}");
    }
}
