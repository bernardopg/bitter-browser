//! NVIDIA 390 on X11 can clip the full width of a rounded GTK window
//! at the top and bottom. Cairo keeps the corners and the controls intact.
//! This selects GTK's renderer, leaving WebKit's graphics settings alone.
use std::{ffi::OsString, fs, path::Path};

pub fn default_for(sys: &Path, env: impl Fn(&str) -> Option<OsString>) -> Option<&'static str> {
    // A local kernel module says nothing about a forwarded X display.
    if env("GSK_RENDERER").is_some()
        || !env("DISPLAY")?.as_encoded_bytes().starts_with(b":")
        || env("GDK_BACKEND").is_some_and(|backend| backend != "x11")
        || env("WAYLAND_DISPLAY").is_some()
        || env("XDG_SESSION_TYPE").is_some_and(|session| session == "wayland")
    {
        return None;
    }

    let version = fs::read_to_string(sys.join("module/nvidia/version")).ok()?;
    version.trim().strip_prefix("390.")?.parse::<u32>().ok()?;

    // A secondary GPU on a hybrid machine is insufficient evidence.
    let mut devices = fs::read_dir(sys.join("bus/pci/drivers/nvidia")).ok()?;
    let primary = devices.any(|entry| {
        entry
            .ok()
            .and_then(|e| fs::read_to_string(e.path().join("boot_vga")).ok())
            .is_some_and(|flag| flag.trim() == "1")
    });
    primary.then_some("cairo")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_x11_with_the_affected_primary_driver_defaults_to_cairo() {
        let root = tempfile::tempdir().unwrap();
        let sys = root.path();
        let choose = |vars: &[(&str, &str)]| {
            default_for(sys, |key| {
                vars.iter().find(|(k, _)| *k == key).map(|(_, v)| v.into())
            })
        };
        let local = &[("DISPLAY", ":0")];
        assert_eq!(choose(local), None);
        let version = sys.join("module/nvidia/version");
        let primary = sys.join("bus/pci/drivers/nvidia/0000:02:00.0/boot_vga");
        fs::create_dir_all(version.parent().unwrap()).unwrap();
        fs::create_dir_all(primary.parent().unwrap()).unwrap();
        fs::write(&version, "390.157\n").unwrap();
        assert_eq!(choose(local), None);
        fs::write(&primary, "0\n").unwrap();
        assert_eq!(choose(local), None);
        fs::write(&primary, "1\n").unwrap();
        assert_eq!(choose(local), Some("cairo"));
        assert_eq!(
            choose(&[("DISPLAY", ":0.0"), ("GDK_BACKEND", "x11")]),
            Some("cairo")
        );
        assert_eq!(choose(&[]), None);
        assert_eq!(choose(&[("DISPLAY", "localhost:10.0")]), None);
        for setting in [
            ("GSK_RENDERER", "gl"),
            ("GSK_RENDERER", ""),
            ("GDK_BACKEND", "broadway"),
            ("GDK_BACKEND", "wayland"),
            ("WAYLAND_DISPLAY", "wayland-0"),
            ("XDG_SESSION_TYPE", "wayland"),
        ] {
            assert_eq!(choose(&[local[0], setting]), None, "{setting:?}");
        }
        for other in ["", "3900.157", "535.154.05", "unknown"] {
            fs::write(&version, other).unwrap();
            assert_eq!(choose(local), None);
        }
    }
}
