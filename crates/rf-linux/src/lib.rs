//! Linux platform layer for rustyfiles.
//!
//! This crate is compiled as an empty stub on non-Linux targets so that
//! `cargo test --workspace` on Windows and macOS pays zero cost and pulls no
//! Unix-only dependencies.

#![cfg(target_os = "linux")]

pub mod platform;
pub mod ops;
pub mod devices;
pub mod inotify;
pub mod pictures;
mod stubs;

pub use platform::*;
pub use stubs::*;

pub use platform::drives::{Drive, DriveKind, list_drives};
pub use platform::known::{KnownFolder, known_folders};
pub use platform::listing::{ListError, list_dir, stat_entry};

pub fn has_subfolder(dir: &std::path::Path) -> Option<bool> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            return Some(true);
        }
    }
    Some(false)
}

pub fn explorer_age_ms() -> Option<u64> {
    None
}

/// Milliseconds since process start (used by `RUSTYFILES_TRACE_START`).
pub fn process_age_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lockers_reject_invalid_and_protected_pids() {
        let forbidden = [
            0u32,
            1,
            std::process::id(),
            (i32::MAX as u32).saturating_add(1),
            u32::MAX,
        ];
        for pid in forbidden {
            let locker = lockers::Locker { pid, name: "test".into() };
            assert!(!lockers::can_close(&locker), "can_close should reject pid {pid}");
            assert_eq!(lockers::ask_to_close(pid), 0, "ask_to_close should reject pid {pid}");
            assert!(lockers::end(pid).is_err(), "end should reject pid {pid}");
            assert!(!lockers::running(pid), "running should reject pid {pid}");
        }
    }

    #[test]
    fn rename_no_replace_is_atomic_and_preserves_existing() {
        let base = std::env::temp_dir().join(format!("rf-linux-rename-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        let src = base.join("src.txt");
        let dst = base.join("dst.txt");
        let fresh = base.join("fresh.txt");
        let broken_link = base.join("broken_link");

        std::fs::write(&src, b"source").unwrap();
        std::fs::write(&dst, b"existing").unwrap();

        // Must fail with AlreadyExists and keep both files untouched.
        let err = fileops::rename_no_replace(&src, &dst).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&src).unwrap(), b"source");
        assert_eq!(std::fs::read(&dst).unwrap(), b"existing");

        // Must also fail on a dangling symlink (unlike Path::exists()).
        std::os::unix::fs::symlink(base.join("nonexistent-target"), &broken_link).unwrap();
        let err = fileops::rename_no_replace(&src, &broken_link).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
        assert!(src.exists());

        // Must succeed when destination does not exist.
        fileops::rename_no_replace(&src, &fresh).unwrap();
        assert!(!src.exists());
        assert_eq!(std::fs::read(&fresh).unwrap(), b"source");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn default_fm_off_removes_only_our_line() {
        let list = "[Default Applications]\ninode/directory=com.rustyfiles.linux.desktop\ntext/plain=nvim.desktop\n";
        assert_eq!(default_fm::without_us(list), "[Default Applications]\ntext/plain=nvim.desktop\n");
        let other = "[Default Applications]\ninode/directory=thunar.desktop\n";
        assert_eq!(default_fm::without_us(other), other);
        assert!(default_fm::entry_text("/usr/bin/rustyfiles").contains("MimeType=inode/directory;"));
    }
}
