//! Scaffolding implementations for the Linux platform layer.
//!
//! Only the minimum needed to compile `rf-app` and open a working window on
//! Linux lives here for now (`known`, `drives`, `listing`, `encoding`, `osver`,
//! `single_instance`, `handover`). Full freedesktop implementations (Trash,
//! UDisks2, inotify, `copy_file_range`, icon themes, `xdg-mime`) will replace
//! these stubs in follow-up PRs.
#![allow(dead_code, unused_variables)]

pub mod accent {
    use std::sync::atomic::{AtomicU32, Ordering};

    pub const DEFAULT_ACCENT: u32 = 0x0078D4;
    static OVERRIDE: AtomicU32 = AtomicU32::new(u32::MAX);

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct AccentPalette {
        pub shades: [u32; 7],
    }

    impl AccentPalette {
        pub fn light2(&self) -> u32 { self.shades[1] }
        pub fn dark1(&self) -> u32 { self.shades[4] }
        pub fn base(&self) -> u32 { self.shades[3] }
    }

    pub fn parse_palette(raw: &[u8]) -> Option<AccentPalette> {
        if raw.len() < 28 { return None; }
        let mut shades = [0u32; 7];
        for (i, chunk) in raw.chunks_exact(4).take(7).enumerate() {
            shades[i] = ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | (chunk[2] as u32);
        }
        Some(AccentPalette { shades })
    }

    // The desktop's accent colour (issue 2): KDE's AccentColor, a pywal palette (the colour a riced Hyprland or Sway desktop is
    // drawn in), GNOME's accent-color. Files are read at once; GNOME's setting needs `gsettings`, asked on a thread of its own so the
    // first paint never waits for it (the next paint has it).
    static GNOME: std::sync::OnceLock<(Option<u32>, Option<bool>)> = std::sync::OnceLock::new();
    static ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    fn home() -> std::path::PathBuf { std::env::var_os("HOME").map(Into::into).unwrap_or_default() }

    fn rgb_of(text: &str) -> Option<u32> {
        let p: Vec<u32> = text.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        (p.len() >= 3).then(|| (p[0].min(255) << 16) | (p[1].min(255) << 8) | p[2].min(255))
    }

    fn kde_value(section: &str, key: &str) -> Option<String> {
        let text = std::fs::read_to_string(dirs::config_dir()?.join("kdeglobals")).ok()?;
        let mut inside = false;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                inside = line == format!("[{section}]");
            } else if inside {
                if let Some(v) = line.strip_prefix(key).and_then(|r| r.strip_prefix('=')) {
                    return Some(v.to_string());
                }
            }
        }
        None
    }

    fn pywal() -> Option<(u32, bool)> {
        let text = std::fs::read_to_string(home().join(".cache/wal/colors.json")).ok()?;
        let v: serde_json::Value = serde_json::from_str(&text).ok()?;
        let accent = parse_hex(v["colors"]["color4"].as_str()?)?;
        let bg = parse_hex(v["special"]["background"].as_str()?)?;
        Some((accent, luminance(bg) < 0.5))
    }

    pub fn gnome_named(name: &str) -> Option<u32> {
        Some(match name.trim().trim_matches('\'') {
            "blue" => 0x3584E4,
            "teal" => 0x2190A4,
            "green" => 0x3A944A,
            "yellow" => 0xC88800,
            "orange" => 0xED5B00,
            "red" => 0xE62D42,
            "pink" => 0xD56199,
            "purple" => 0x9141AC,
            "slate" => 0x6F8396,
            _ => return None,
        })
    }

    fn gnome() -> (Option<u32>, Option<bool>) {
        if let Some(v) = GNOME.get() {
            return *v;
        }
        if !ASKED.swap(true, Ordering::Relaxed) {
            std::thread::spawn(|| {
                let ask = |key: &str| {
                    std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", key]).stderr(std::process::Stdio::null()).output().ok()
                        .filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                };
                let accent = ask("accent-color").and_then(|n| gnome_named(&n));
                let dark = ask("color-scheme").map(|s| s.contains("dark"));
                let _ = GNOME.set((accent, dark));
            });
        }
        (None, None)
    }

    fn luminance(c: u32) -> f32 {
        let (r, g, b) = ((c >> 16) & 255, (c >> 8) & 255, c & 255);
        (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0
    }

    /// (accent, dark), read again at most every few seconds: the palette asks on every paint, and a changed wallpaper (pywal) or
    /// desktop setting is followed soon enough
    /// The desktop's colour as last read: (when, accent, dark, whether GNOME had answered).
    static LAST: parking_lot::Mutex<Option<(std::time::Instant, Option<u32>, bool, bool)>> = parking_lot::Mutex::new(None);

    /// Forgets the colour read last: the next look reads the desktop again (a new pywal palette was just written; without this
    /// it showed only once the 3 s were over).
    pub fn forget() { *LAST.lock() = None; }

    fn desktop() -> (Option<u32>, bool) {
        let mut last = LAST.lock();
        let gnome_now = GNOME.get().is_some();
        if let Some((at, a, d, had_gnome)) = *last {
            if at.elapsed() < std::time::Duration::from_secs(3) && had_gnome == gnome_now {
                return (a, d);
            }
        }
        let accent = kde_value("General", "AccentColor").and_then(|v| rgb_of(&v)).or_else(|| pywal().map(|p| p.0)).or_else(|| gnome().0);
        let dark = read_dark();
        *last = Some((std::time::Instant::now(), accent, dark, GNOME.get().is_some()));
        (accent, dark)
    }

    pub fn desktop_accent() -> Option<u32> { desktop().0 }

    fn mix(c: u32, with: u32, t: f32) -> u32 {
        let ch = |s: u32| -> u32 {
            let (a, b) = (((c >> s) & 255) as f32, ((with >> s) & 255) as f32);
            ((a + (b - a) * t).round() as u32).min(255) << s
        };
        ch(16) | ch(8) | ch(0)
    }

    pub fn system_palette() -> Option<AccentPalette> { Some(from_color(desktop_accent().unwrap_or(DEFAULT_ACCENT))) }

    pub fn set_override(color: Option<u32>) {
        OVERRIDE.store(color.unwrap_or(u32::MAX), Ordering::Relaxed);
    }

    pub fn override_color() -> Option<u32> {
        let v = OVERRIDE.load(Ordering::Relaxed);
        (v != u32::MAX).then_some(v)
    }

    pub fn palette() -> Option<AccentPalette> {
        Some(from_color(color()))
    }

    /// Windows' seven accent shades (light 3, 2, 1, the colour, dark 1, 2, 3), made from one colour.
    pub fn from_color(base: u32) -> AccentPalette {
        let w = 0xFFFFFF;
        AccentPalette { shades: [mix(base, w, 0.60), mix(base, w, 0.40), mix(base, w, 0.20), base, mix(base, 0, 0.20), mix(base, 0, 0.40), mix(base, 0, 0.60)] }
    }

    pub fn parse_hex(text: &str) -> Option<u32> {
        let s = text.trim().trim_start_matches('#');
        if s.len() != 6 { return None; }
        u32::from_str_radix(s, 16).ok()
    }

    pub fn to_hex(color: u32) -> String { format!("#{:06X}", color & 0x00FF_FFFF) }
    pub fn color() -> u32 { override_color().or_else(desktop_accent).unwrap_or(DEFAULT_ACCENT) }
    pub fn dark_from_value(light_theme: Option<u32>) -> bool { light_theme == Some(0) }
    /// KDE's window colour, a pywal background, GNOME's colour scheme, a GTK theme named dark; dark when nothing says.
    pub fn system_is_dark() -> bool { desktop().1 }
    fn read_dark() -> bool {
        if let Some(bg) = kde_value("Colors:Window", "BackgroundNormal").and_then(|v| rgb_of(&v)) {
            return luminance(bg) < 0.5;
        }
        if let Some((_, dark)) = pywal() {
            return dark;
        }
        if let Some(dark) = gnome().1 {
            return dark;
        }
        std::env::var("GTK_THEME").map_or(true, |t| t.to_ascii_lowercase().contains("dark"))
    }
    pub fn apps_use_dark() -> bool { system_is_dark() }
}

pub mod apppkg {
    use std::path::Path;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Kind { Msix, MsixBundle, Apk, Ipa, Nuget }

    #[derive(Debug, Clone, Default)]
    pub struct AppInfo {
        pub name: Option<String>,
        pub id: Option<String>,
        pub version: Option<String>,
        pub publisher: Option<String>,
        pub arch: Vec<String>,
        pub min_os: Option<String>,
        pub permissions: usize,
        pub description: Option<String>,
        pub icon_png: Option<Vec<u8>>,
    }

    pub fn icon(_bytes: &[u8], _max: u32) -> Option<crate::thumbs::Bgra> { None }
    pub fn kind_of(_path: &Path) -> Option<Kind> { None }
    pub fn info(_path: &Path) -> Option<(Kind, AppInfo)> { None }
}

pub mod apps {
    use std::path::PathBuf;

    #[derive(Debug, Clone)]
    pub struct App {
        pub name: String,
        pub id: String,
    }

    impl App {
        pub fn parsing(&self) -> String { self.id.clone() }
    }

    #[derive(Debug, Clone)]
    pub enum Direct {
        Shortcut(PathBuf),
        Packaged(String),
        Nothing,
    }

    pub fn direct_way(_id: &str, _target: Option<PathBuf>, _args: Option<String>, _shortcut: Option<PathBuf>) -> Direct {
        Direct::Nothing
    }
    pub fn direct_way_of(_app: &App) -> Direct { Direct::Nothing }
    pub fn launch_directly_for_probe(_app: &App) -> anyhow::Result<()> { anyhow::bail!("not implemented on Linux yet") }
    pub fn list() -> anyhow::Result<Vec<App>> { Ok(Vec::new()) }
    pub fn launch(_app: &App) -> anyhow::Result<()> { anyhow::bail!("not implemented on Linux yet") }
}

pub mod clipboard {
    use std::path::PathBuf;
    use crate::fileops::Transfer;

    pub enum Content {
        Png(Vec<u8>),
        Rgba { w: u32, h: u32, rgba: Vec<u8> },
        Text(String),
    }

    pub fn clear(_owner: isize) -> anyhow::Result<()> {
        *crate::ops::FILES.lock() = None;
        crate::ops::SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }
    pub fn sequence() -> u32 { crate::ops::SEQUENCE.load(std::sync::atomic::Ordering::Relaxed) }
    pub fn set_files(_owner: isize, paths: &[PathBuf], kind: Transfer) -> anyhow::Result<()> {
        crate::ops::set_files(paths, kind);
        Ok(())
    }
    pub fn has_files() -> bool { crate::ops::FILES.lock().is_some() }
    pub fn can_paste() -> bool { has_files() }
    pub fn get_files(_owner: isize) -> anyhow::Result<Option<(Vec<PathBuf>, Transfer)>> {
        // ours first (a cut stays a cut); otherwise what another file manager copied
        if let Some(f) = crate::ops::FILES.lock().clone() {
            return Ok(Some(f));
        }
        Ok(crate::ops::foreign_files())
    }
    pub fn get_content(_owner: isize) -> anyhow::Result<Option<Content>> { Ok(None) }
    pub fn set_image(_owner: isize, _w: u32, _h: u32, _rgba: &[u8], _png: &[u8]) -> anyhow::Result<()> { Ok(()) }
}

pub mod complete {
    use std::path::PathBuf;

    pub fn complete_dirs(_input: &str, _limit: usize, _include_hidden: bool) -> Vec<PathBuf> { Vec::new() }
    pub fn completable(p: &str) -> bool { p.starts_with('/') || p.starts_with('~') }
}

pub mod datefmt {
    use chrono::{DateTime, Local};

    pub fn short_date_time(dt: &DateTime<Local>) -> Option<String> {
        Some(dt.format("%Y-%m-%d %H:%M").to_string())
    }
    pub fn short_date(dt: &DateTime<Local>) -> Option<String> {
        Some(dt.format("%Y-%m-%d").to_string())
    }
}

pub mod design {
    use std::path::Path;

    pub const EXTENSIONS: &[&str] = &[
        "cdr", "cdrt", "ai", "eps", "epsf", "fig", "kra", "ora", "sketch", "xd", "xmind", "pdn", "pip", "pix", "procreate",
    ];
    pub fn is_design_ext(ext: &str) -> bool {
        EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext))
    }
    pub fn sniff(_ext: &str, _head: &[u8]) -> bool { false }
    pub fn preview(_path: &Path) -> Option<image::RgbaImage> { None }
}

pub mod dialogs {
    use std::path::{Path, PathBuf};

    pub enum Pick<'a> {
        Folder,
        File { filters: &'a [(&'a str, &'a str)] },
        Save { filters: &'a [(&'a str, &'a str)], default_name: &'a str },
    }

    /// The desktop's own chooser: zenity (GTK) or, on KDE, kdialog. Issue 2: as a stub every "Choose a folder" (Ferry's folder
    /// for received files among them) did nothing on Linux. None when cancelled or when neither program is there.
    pub fn pick(_owner: isize, title: &str, kind: Pick<'_>) -> Option<PathBuf> {
        let out = if crate::ops::which("zenity").is_some() {
            let mut c = std::process::Command::new("zenity");
            c.args(["--file-selection", &format!("--title={title}")]);
            match &kind {
                Pick::Folder => {
                    c.arg("--directory");
                }
                Pick::File { filters } => {
                    c.args(zenity_filters(filters));
                }
                Pick::Save { filters, default_name } => {
                    c.args(["--save", "--confirm-overwrite", &format!("--filename={default_name}")]).args(zenity_filters(filters));
                }
            }
            c.output().ok()?
        } else if crate::ops::which("kdialog").is_some() {
            let mut c = std::process::Command::new("kdialog");
            c.args(["--title", title]);
            match &kind {
                Pick::Folder => c.args(["--getexistingdirectory", "."]),
                Pick::File { .. } => c.args(["--getopenfilename", "."]),
                Pick::Save { default_name, .. } => c.args(["--getsavefilename", default_name]),
            };
            c.output().ok()?
        } else {
            log::warn!("pick: neither zenity nor kdialog is installed");
            return None;
        };
        let path = String::from_utf8_lossy(&out.stdout).trim_end_matches(['\r', '\n']).to_string();
        (out.status.success() && !path.is_empty()).then(|| PathBuf::from(path))
    }
    /// Windows' filters ("Pictures", "*.png;*.jpg") as zenity's ("--file-filter=Pictures | *.png *.jpg").
    fn zenity_filters(filters: &[(&str, &str)]) -> Vec<String> {
        filters.iter().map(|(name, pattern)| format!("--file-filter={name} | {}", pattern.replace(';', " "))).collect()
    }
    #[cfg(test)]
    #[test]
    fn filters_are_written_the_zenity_way() {
        assert_eq!(zenity_filters(&[("Pictures", "*.png;*.jpg")]), vec!["--file-filter=Pictures | *.png *.jpg".to_string()]);
    }
    pub fn starts_with_windows() -> bool { false }
    pub fn starts_with_windows_as(_name: &str) -> bool { false }
    pub fn set_start_with_windows(_exe: &Path, _on: bool) -> anyhow::Result<()> { Ok(()) }
    pub fn set_sign_in_task(_exe: &Path, _on: bool) -> std::io::Result<()> { Ok(()) }
    pub fn set_start_with_windows_as(_name: &str, _exe: &Path, _args: &[&str], _on: bool) -> anyhow::Result<()> { Ok(()) }
}

pub mod diskusage {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicU64};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Metric { Logical, OnDisk }

    #[derive(Default)]
    pub struct Progress {
        pub entries: AtomicU64,
        pub bytes: AtomicU64,
    }

    pub struct DiskTree {
        root: PathBuf,
    }

    impl DiskTree {
        pub fn build(root: &Path, _cancel: &AtomicBool, _progress: &Progress) -> DiskTree {
            DiskTree { root: root.to_path_buf() }
        }
        pub fn root_path(&self) -> &Path { &self.root }
        pub fn len(&self) -> usize { 0 }
        pub fn is_empty(&self) -> bool { true }
        pub fn cancelled(&self) -> bool { false }
        pub fn skipped(&self) -> u32 { 0 }
        pub fn memory(&self) -> usize { 0 }
        pub fn name(&self, _i: u32) -> &str { "" }
        pub fn is_dir(&self, _i: u32) -> bool { false }
        pub fn parent(&self, _i: u32) -> Option<u32> { None }
        pub fn size(&self, _i: u32) -> u64 { 0 }
        pub fn allocated(&self, _i: u32) -> u64 { 0 }
        pub fn weight(&self, _i: u32, _m: Metric) -> u64 { 0 }
        pub fn files(&self, _i: u32) -> u32 { 0 }
        pub fn children(&self, _i: u32) -> std::ops::Range<u32> { 0..0 }
        pub fn sorted_children(&self, _i: u32, _m: Metric) -> Vec<u32> { Vec::new() }
        pub fn path(&self, _i: u32) -> PathBuf { self.root.clone() }
        pub fn find(&self, _path: &Path) -> Option<u32> { None }
    }

    pub struct DiskScan {
        root: PathBuf,
        done: std::sync::atomic::AtomicBool,
    }

    impl DiskScan {
        pub fn start(root: PathBuf) -> DiskScan {
            DiskScan { root, done: std::sync::atomic::AtomicBool::new(false) }
        }
        pub fn start_with(root: PathBuf, _fast: impl FnOnce(&Path, &std::sync::atomic::AtomicBool, &Progress) -> Option<DiskTree> + Send + 'static) -> DiskScan {
            Self::start(root)
        }
        pub fn progress(&self) -> (u64, u64) { (0, 0) }
        pub fn take(&self) -> Option<DiskTree> {
            if !self.done.swap(true, std::sync::atomic::Ordering::Relaxed) {
                Some(DiskTree { root: self.root.clone() })
            } else {
                None
            }
        }
        pub fn cancel(&self) {}
    }
}

pub mod docs {
    use std::path::Path;

    pub mod binary {}

    pub enum Doc {
        Markdown(String),
        Html(String),
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Kind { Docx, Xlsx, Pptx, Odf, Rtf, Html, Sqlite, Minidump, Prefetch }

    pub type Tr<'a> = &'a dyn Fn(&'static str) -> String;

    pub fn kind_of(_ext: &str, _head: &[u8]) -> Option<Kind> { None }
    pub fn read(_path: &Path, _kind: Kind, _tr: Tr) -> anyhow::Result<Doc> {
        anyhow::bail!("document preview not implemented on Linux yet")
    }
}

pub mod drives {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};

    static HIDDEN_MASK: AtomicU32 = AtomicU32::new(0);

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum DriveKind { Fixed, Removable, Network, Optical, RamDisk, Unknown }

    #[derive(Debug, Clone)]
    pub struct Drive {
        pub root: PathBuf,
        pub letter: char,
        pub label: String,
        pub kind: DriveKind,
        pub total: u64,
        pub free: u64,
        pub fs: String,
        pub external: bool,
        pub no_media: bool,
    }

    impl Drive {
        pub fn display_name(&self) -> String {
            if self.label.is_empty() {
                self.root.display().to_string()
            } else {
                self.label.clone()
            }
        }
        pub fn used_fraction(&self) -> f32 {
            if self.total == 0 { return 0.0; }
            (self.total.saturating_sub(self.free) as f64 / self.total as f64) as f32
        }
    }

    pub fn letter_bit(letter: char) -> Option<u32> {
        let up = letter.to_ascii_uppercase();
        if up.is_ascii_uppercase() { Some(1u32 << (up as u32 - 'A' as u32)) } else { None }
    }
    pub fn mask_of_letters<S: AsRef<str>>(letters: &[S]) -> u32 {
        letters.iter().filter_map(|s| s.as_ref().chars().next().and_then(letter_bit)).fold(0, |a, b| a | b)
    }
    pub fn letters_of_mask(mask: u32) -> Vec<char> {
        (0..26).filter(|i| mask & (1 << i) != 0).map(|i| (b'A' + i) as char).collect()
    }
    pub fn set_hidden(mask: u32) { HIDDEN_MASK.store(mask, Ordering::Relaxed); }
    pub fn hidden() -> u32 { HIDDEN_MASK.load(Ordering::Relaxed) }
    pub fn policy_hidden() -> u32 { 0 }
    pub fn visible_drives() -> Vec<Drive> {
        let hidden = hidden();
        list_drives().into_iter().filter(|d| letter_bit(d.letter).is_none_or(|b| hidden & b == 0)).collect()
    }
    pub fn letter_present(letter: char) -> bool { list_drives().iter().any(|d| d.letter.eq_ignore_ascii_case(&letter)) }

    /// The mounted and mountable volumes (crate::devices: sysfs, udev and mountinfo).
    pub fn list_drives() -> Vec<Drive> { crate::devices::drives().into_iter().map(|(d, _)| d).collect() }

    pub fn share_label(_share: &str) -> Option<String> { None }
    pub fn mapped_label(_share: &str) -> Option<String> { None }
    pub fn set_mapped_label(_share: &str, _label: &str) -> std::io::Result<()> { Ok(()) }
    pub fn share_of(_letter: char) -> Option<String> { None }
    pub fn mapped_drives() -> Vec<(char, String)> { Vec::new() }
    fn volume_of(p: &Path) -> Option<crate::devices::Volume> {
        // the volume whose mount point is the longest prefix of the path
        crate::devices::scan().into_iter().filter(|v| v.mount.as_ref().is_some_and(|m| p.starts_with(m))).max_by_key(|v| v.mount.as_ref().map_or(0, |m| m.as_os_str().len()))
    }
    pub fn is_network_path(p: &Path) -> bool { volume_of(p).is_some_and(|v| v.network) }
    pub fn external_bus(letter: char) -> bool { list_drives().iter().any(|d| d.letter.eq_ignore_ascii_case(&letter) && d.external) }
    pub fn is_removable(path: &Path) -> bool { volume_of(path).is_some_and(|v| v.removable) }
    pub fn slow_to_read(path: &Path) -> bool { volume_of(path).is_some_and(|v| v.network || v.rotational) }
    pub fn drive_mask() -> u32 { crate::devices::mask() }
    pub fn seek_penalty(path: &Path) -> Option<bool> { volume_of(path).filter(|v| !v.network).map(|v| v.rotational) }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Bus { Nvme, Sata, Usb, Sd, Raid, Spaces, Scsi, Virtual, Other(u32) }

    #[derive(Debug, Clone, Default)]
    pub struct DiskInfo {
        pub bus: Option<Bus>,
        pub model: Option<String>,
        pub seek_penalty: Option<bool>,
        pub removable: bool,
        pub host_memory_buffer_kib: Option<(u32, u32)>,
    }

    impl DiskInfo {
        pub fn dramless(&self) -> Option<bool> { None }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
    pub enum DiskKind { Hdd, SataSsd, NvmeSsd, DramlessSsd, UsbStick, Network, Unknown }

    impl DiskKind {
        pub const CHOICES: [DiskKind; 6] = [
            DiskKind::Hdd, DiskKind::SataSsd, DiskKind::NvmeSsd, DiskKind::DramlessSsd, DiskKind::UsbStick, DiskKind::Network,
        ];
    }

    pub fn disk_info(path: &Path) -> DiskInfo {
        let Some(v) = volume_of(path) else { return DiskInfo::default() };
        let bus = if v.network { None } else if v.usb { Some(Bus::Usb) } else if v.disk.starts_with("nvme") { Some(Bus::Nvme) } else if v.disk.starts_with("mmcblk") { Some(Bus::Sd) } else if v.disk.starts_with("sd") { Some(Bus::Sata) } else { Some(Bus::Other(0)) };
        DiskInfo { bus, model: (!v.model.is_empty()).then(|| v.model.clone()), seek_penalty: (!v.network).then_some(v.rotational), removable: v.removable, host_memory_buffer_kib: None }
    }
    pub fn disk_kind(path: &Path) -> DiskKind {
        if volume_of(path).is_some_and(|v| v.network) { return DiskKind::Network; }
        kind_from(&disk_info(path))
    }
    pub fn kind_from(i: &DiskInfo) -> DiskKind {
        match (i.bus, i.seek_penalty) {
            (Some(Bus::Usb | Bus::Sd), Some(false)) if i.removable => DiskKind::UsbStick,
            (_, Some(true)) => DiskKind::Hdd,
            (Some(Bus::Nvme), _) => DiskKind::NvmeSsd,
            (Some(_), Some(false)) => DiskKind::SataSsd,
            _ => DiskKind::Unknown,
        }
    }
}

pub mod editors {
    use std::path::{Path, PathBuf};

    #[derive(Debug, Clone)]
    pub struct Editor {
        pub name: &'static str,
        pub exe: PathBuf,
    }

    pub fn peek() -> (Vec<Editor>, bool) { (Vec::new(), true) }
    pub fn refresh() -> bool { false }
    pub fn installed() -> Vec<Editor> { Vec::new() }
    pub fn name_of(list: &[Editor], exe: &Path) -> Option<&'static str> {
        list.iter().find(|e| e.exe == exe).map(|e| e.name)
    }
    pub fn registered_program(_name: &str, _exe: &str) -> Option<PathBuf> { None }
}

pub mod elf {
    use std::path::Path;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Kind { Unknown, Relocatable, Executable, Shared, Core }

    #[derive(Debug, Clone)]
    pub struct ElfInfo {
        pub bits: u8,
        pub little_endian: bool,
        pub machine: String,
        pub kind: Kind,
        pub os: Option<&'static str>,
        pub interpreter: Option<String>,
        pub soname: Option<String>,
        pub needed: Vec<String>,
    }

    pub fn is_elf(_path: &Path) -> bool { false }
    pub fn info(_path: &Path) -> Option<ElfInfo> { None }
    pub fn parse(_b: &[u8]) -> Option<ElfInfo> { None }
}

pub mod encoding {
    pub fn legacy_ansi_codepage() -> u32 { 65001 }
    pub fn decode_text(raw: &[u8]) -> String { String::from_utf8_lossy(raw).into_owned() }
    pub fn user_locale_is_turkish() -> bool {
        ["LC_ALL", "LC_COLLATE", "LANG"]
            .iter()
            .filter_map(|k| std::env::var(k).ok())
            .find(|v| !v.is_empty())
            .is_some_and(|v| v.to_ascii_lowercase().starts_with("tr"))
    }
}

pub mod fastcopy {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::time::SystemTime;
    use crate::drives::DiskKind;
    use crate::fileops::{Tracker, Transfer};

    pub static DROP_WSL_ZONE: AtomicBool = AtomicBool::new(false);
    pub const NOT_VERIFIED: &str = "Unverified files";
    pub const VERIFYING: &str = "Verifying…";

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Verify { Off, Quick, Full }

    #[derive(Debug, Clone)]
    pub struct Conflict {
        pub src: PathBuf,
        pub dst: PathBuf,
        pub src_dir: bool,
        pub dst_dir: bool,
        pub src_size: u64,
        pub dst_size: u64,
        pub src_time: Option<SystemTime>,
        pub dst_time: Option<SystemTime>,
    }

    impl Conflict {
        pub fn mismatched(&self) -> bool { self.src_dir != self.dst_dir }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Resolve { Replace, Skip, KeepBoth, As(String) }

    #[derive(Debug, Clone, Default)]
    pub struct Outcome {
        pub undo: Vec<(PathBuf, PathBuf)>,
        pub failed: Vec<(PathBuf, PathBuf)>,
        pub whole: Vec<PathBuf>,
    }

    #[derive(Debug, Clone)]
    pub struct Interrupted {
        pub journal: PathBuf,
        pub kind: Transfer,
        pub verify: Verify,
        pub sources: Vec<PathBuf>,
        pub dest: PathBuf,
        pub files: usize,
        pub done: usize,
    }

    pub fn on_wsl(_p: &Path) -> bool { false }
    pub fn set_journal_dir(_dir: PathBuf) {}
    pub fn interrupted() -> Vec<Interrupted> { Vec::new() }
    pub fn discard(_journal: &Path) {}
    pub fn resume(_journal: &Path, _tracker: Arc<Tracker>) -> anyhow::Result<bool> { Ok(false) }
    pub fn set_disk_overrides(_list: Vec<(String, DiskKind)>) {}
    pub fn kind_for(_p: &Path) -> DiskKind { DiskKind::Unknown }
    pub fn threads_for_kind(_kind: DiskKind, _cores: usize) -> usize { 1 }
    pub fn copy(sources: &[PathBuf], dest_dir: &Path, tracker: &Tracker, _threads: usize) -> Outcome {
        let before = tracker.results.lock().unwrap().len();
        let ok = crate::ops::transfer(Transfer::Copy, sources, dest_dir, tracker).is_ok();
        let undo = tracker.results.lock().unwrap()[before..].to_vec();
        let failed = if ok { Vec::new() } else { tracker.failures.lock().unwrap().iter().filter_map(|(_, p)| p.clone().map(|p| (p, dest_dir.to_path_buf()))).collect() };
        Outcome { undo, failed, whole: Vec::new() }
    }
    pub fn transfer(kind: Transfer, sources: &[PathBuf], dest_dir: &Path, tracker: Arc<Tracker>) -> anyhow::Result<bool> {
        crate::ops::transfer(kind, sources, dest_dir, &tracker)
    }
}

pub mod fastdelete {
    use std::path::PathBuf;
    use std::sync::Arc;
    use crate::fileops::Tracker;

    pub fn delete_permanent(paths: &[PathBuf], tracker: Arc<Tracker>, _threads: usize) -> anyhow::Result<bool> {
        crate::ops::delete_permanent(paths, &tracker)
    }
    pub fn delete_without_shell(paths: &[PathBuf], tracker: Arc<Tracker>, _threads: usize) -> anyhow::Result<bool> {
        crate::ops::delete_permanent(paths, &tracker)
    }
    pub fn remove_verified(_files: &[PathBuf], _dirs: &[PathBuf]) -> bool { false }
    pub fn threads_for(_paths: &[PathBuf]) -> usize { 1 }
}

pub mod fastrecycle {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use crate::fileops::Tracker;

    pub fn info_bytes(_size: u64, _deleted: u64, _original: &str) -> Vec<u8> { Vec::new() }
    pub fn bin_names(_item: &Path, _six: &str) -> (String, String) { (String::new(), String::new()) }
    pub fn recycle(paths: &[PathBuf], tracker: &Arc<Tracker>) -> Vec<PathBuf> {
        crate::ops::trash(paths, tracker).into_iter().map(|(p, _)| p).collect()
    }
    pub fn bin_refuses_any(_paths: &[PathBuf]) -> bool { false }
}

pub mod fileactions {
    use std::path::{Path, PathBuf};

    pub fn is_image(p: &Path) -> bool {
        p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif")
        })
    }
    pub fn is_font(p: &Path) -> bool {
        p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            matches!(e.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc" | "woff" | "woff2")
        })
    }
    pub fn is_runnable(_p: &Path) -> bool { false }
    pub fn is_msi(_p: &Path) -> bool { false }
    pub fn is_disk_image(p: &Path) -> bool {
        p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("iso"))
    }
    pub fn has_verb(_p: &Path, _verb: &str) -> bool { false }
    pub fn has_drop_handler(_p: &Path) -> bool { false }
    pub fn set_wallpaper(_path: &Path) -> anyhow::Result<()> { anyhow::bail!("not implemented on Linux yet") }
    pub fn install_font_for_user(_path: &Path) -> anyhow::Result<PathBuf> { anyhow::bail!("not implemented on Linux yet") }
}

pub mod fileinfo {
    use std::path::Path;

    pub const ARCHIVE: u32 = 0x20;
    pub const NOT_INDEXED: u32 = 0x2000;
    pub const COMPRESSED: u32 = 0x800;
    pub const ENCRYPTED: u32 = 0x4000;

    #[derive(Debug, Clone, Default)]
    pub struct Info {
        pub is_dir: bool,
        pub size: u64,
        pub size_on_disk: Option<u64>,
        pub created_ms: i64,
        pub modified_ms: i64,
        pub accessed_ms: i64,
        pub attrs: u32,
        pub opens_with: Option<String>,
    }

    pub fn info(path: &Path) -> std::io::Result<Info> {
        let meta = std::fs::symlink_metadata(path)?;
        Ok(Info {
            is_dir: meta.is_dir(),
            size: if meta.is_dir() { 0 } else { meta.len() },
            ..Default::default()
        })
    }
    pub fn size_on_disk(_path: &Path) -> Option<u64> { None }
    pub fn opens_with(_path: &Path) -> Option<String> { None }
    pub fn zone_blocked(_path: &Path) -> bool { false }
    pub fn streams(_path: &Path) -> Vec<(String, u64)> { Vec::new() }
    pub fn mark_downloaded(_path: &Path, _from: &str) -> std::io::Result<()> { Ok(()) }
    pub fn unblock(_path: &Path) -> std::io::Result<()> { Ok(()) }
    pub fn set_flags(_path: &Path, _readonly: Option<bool>, _hidden: Option<bool>) -> std::io::Result<()> { Ok(()) }
    pub fn set_attrs(_path: &Path, _set: u32, _clear: u32) -> std::io::Result<()> { Ok(()) }
    pub fn set_attrs_tree(_dir: &Path, _set: u32, _clear: u32, _cancel: &dyn Fn() -> bool) -> std::io::Result<usize> { Ok(0) }
    pub fn set_compressed(_path: &Path, _on: bool) -> std::io::Result<()> { Ok(()) }
    pub fn set_encrypted(_path: &Path, _on: bool) -> std::io::Result<()> { Ok(()) }
    pub fn volume_caps(_path: &Path) -> (bool, bool) { (false, false) }
    pub fn share_of(_dir: &Path) -> Option<String> { None }
}

pub mod fileops {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Transfer { Copy, Move }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Held { Delete, Move }

    #[derive(Debug)]
    pub struct InUse;
    impl std::fmt::Display for InUse {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("file is in use")
        }
    }
    impl std::error::Error for InUse {}

    #[derive(Default)]
    pub struct ByteProgress {
        done: AtomicU64,
        total: AtomicU64,
    }

    impl ByteProgress {
        pub fn set(&self, done: u64, total: u64) {
            self.done.store(done, Ordering::Relaxed);
            self.total.store(total, Ordering::Relaxed);
        }
        pub fn get(&self) -> (u64, u64) {
            (self.done.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed))
        }
    }

    pub struct Tracker {
        pub bytes: Arc<ByteProgress>,
        pub on_progress: Box<dyn Fn(u32, u32, Option<String>) + Send + Sync>,
        pub cancel: Arc<AtomicBool>,
        pub results: Mutex<Vec<(PathBuf, PathBuf)>>,
        pub paused: Arc<AtomicBool>,
        pub limit: AtomicU64,
        pub verify: AtomicU8,
        pub ask: Option<Box<dyn Fn(&[crate::fastcopy::Conflict]) -> Option<Vec<crate::fastcopy::Resolve>> + Send + Sync>>,
        pub failures: Mutex<Vec<(i32, Option<PathBuf>)>>,
        pub in_use: Option<Box<dyn Fn(&[PathBuf], Held) -> bool + Send + Sync>>,
        pub retitle: Option<Box<dyn Fn(String) + Send + Sync>>,
    }

    impl Tracker {
        pub fn set_verify(&self, v: crate::fastcopy::Verify) {
            let n = match v {
                crate::fastcopy::Verify::Off => 0,
                crate::fastcopy::Verify::Quick => 1,
                crate::fastcopy::Verify::Full => 2,
            };
            self.verify.store(n, Ordering::Relaxed);
        }
        pub fn verify_mode(&self) -> crate::fastcopy::Verify {
            match self.verify.load(Ordering::Relaxed) {
                1 => crate::fastcopy::Verify::Quick,
                2 => crate::fastcopy::Verify::Full,
                _ => crate::fastcopy::Verify::Off,
            }
        }
        pub fn new(on_progress: Box<dyn Fn(u32, u32, Option<String>) + Send + Sync>, cancel: Arc<AtomicBool>) -> Self {
            Self {
                bytes: Arc::new(ByteProgress::default()),
                on_progress,
                cancel,
                results: Mutex::new(Vec::new()),
                paused: Arc::new(AtomicBool::new(false)),
                limit: AtomicU64::new(0),
                verify: AtomicU8::new(0),
                ask: None,
                failures: Mutex::new(Vec::new()),
                in_use: None,
                retitle: None,
            }
        }
    }

    pub fn set_dialog_owner(_hwnd: isize) {}
    pub fn shell_copy(_sources: &[PathBuf], _dest_dir: &Path, _flags: u32) -> anyhow::Result<()> {
        anyhow::bail!("not implemented on Linux yet")
    }
    fn quiet() -> Tracker { Tracker::new(Box::new(|_, _, _| {}), Arc::new(AtomicBool::new(false))) }
    pub fn transfer(kind: Transfer, sources: &[PathBuf], dest_dir: &Path) -> anyhow::Result<bool> {
        crate::ops::transfer(kind, sources, dest_dir, &quiet())
    }
    pub fn transfer_tracked(kind: Transfer, sources: &[PathBuf], dest_dir: &Path, tracker: Arc<Tracker>) -> anyhow::Result<bool> {
        crate::ops::transfer(kind, sources, dest_dir, &tracker)
    }
    pub fn delete(paths: &[PathBuf], permanent: bool) -> anyhow::Result<bool> {
        crate::ops::delete_tracked(paths, permanent, &quiet())
    }
    pub fn delete_tracked(paths: &[PathBuf], permanent: bool, tracker: Arc<Tracker>) -> anyhow::Result<bool> {
        crate::ops::delete_tracked(paths, permanent, &tracker)
    }
    pub fn rename(path: &Path, new_name: &str) -> anyhow::Result<bool> {
        if new_name.is_empty() || new_name.contains('/') || new_name == "." || new_name == ".." {
            anyhow::bail!("not a valid name: {new_name}");
        }
        let to = path.with_file_name(new_name);
        if to == path {
            return Ok(true);
        }
        // a change of case only (same name to the file system on a case-insensitive mount) is a plain rename
        if to.as_os_str().to_string_lossy().to_lowercase() == path.as_os_str().to_string_lossy().to_lowercase() {
            std::fs::rename(path, &to)?;
        } else {
            rename_no_replace(path, &to)?;
        }
        Ok(true)
    }
    pub fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let src = CString::new(from.as_os_str().as_bytes())
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "source path contains NUL byte"))?;
        let dst = CString::new(to.as_os_str().as_bytes())
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "destination path contains NUL byte"))?;
        let rc = unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                libc::AT_FDCWD,
                src.as_ptr(),
                libc::AT_FDCWD,
                dst.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }
    pub fn unique_name(dir: &Path, stem: &str, ext: &str) -> PathBuf {
        let base = if ext.is_empty() { stem.to_string() } else { format!("{stem}.{ext}") };
        let first = dir.join(&base);
        if !first.exists() { return first; }
        for n in 2..=9999 {
            let name = if ext.is_empty() { format!("{stem} ({n})") } else { format!("{stem} ({n}).{ext}") };
            let p = dir.join(name);
            if !p.exists() { return p; }
        }
        first
    }
    pub fn new_folder(dir: &Path, name: &str) -> anyhow::Result<PathBuf> {
        let p = unique_name(dir, name, "");
        std::fs::create_dir(&p)?;
        Ok(p)
    }
    pub fn new_folder_in_shell(_parsing: &str, _name: &str) -> anyhow::Result<bool> {
        anyhow::bail!("shell folders are not implemented on Linux yet")
    }
    /// "New > Text document": always a .txt, as on Windows (issue 2: the name came without one, so the file had no extension and
    /// no program would open it).
    pub fn new_text_file(dir: &Path, name: &str) -> anyhow::Result<PathBuf> {
        let p = unique_name(dir, name, "txt");
        std::fs::OpenOptions::new().write(true).create_new(true).open(&p)?;
        Ok(p)
    }
}

pub mod foldersize {
    // Folder sizes on Linux (issue 2: every folder said 0 bytes, in Properties and in "Calculate size"; the module was a stub).
    // The walk stays on the folder's own file system, as `du -x` does: "/" must not count /proc (its kcore alone says 128 TB) or
    // a second disk mounted below it.
    use std::collections::HashMap;
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, OnceLock};
    use std::time::{Duration, Instant, SystemTime};

    pub use crate::hash::Cancelled;
    pub const PERSIST_LIMIT: usize = 20_000;

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct FolderSize {
        pub bytes: u64,
        pub files: u64,
        pub dirs: u64,
        pub allocated: Option<u64>,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum SizeState {
        Partial(u64),
        Provisional(FolderSize),
        Done(FolderSize),
    }

    /// The walk itself; `seen` gets the running totals about every 100 ms.
    fn walk(dir: &Path, cancel: &dyn Fn() -> bool, seen: &mut dyn FnMut(&FolderSize)) -> anyhow::Result<FolderSize> {
        let root = std::fs::metadata(dir)?;
        let dev = root.dev();
        let mut total = FolderSize { allocated: Some(0), ..Default::default() };
        let mut stack = vec![dir.to_path_buf()];
        let mut last = Instant::now();
        // a file with several hard links is counted once (a Steam library or a backup made of links is not doubled)
        let mut linked: std::collections::HashSet<(u64, u64)> = Default::default();
        while let Some(d) = stack.pop() {
            if cancel() {
                return Err(Cancelled.into());
            }
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            for e in rd.flatten() {
                let Ok(m) = e.metadata() else { continue };
                if m.is_dir() {
                    if m.dev() == dev {
                        total.dirs += 1;
                        stack.push(e.path());
                    }
                    continue;
                }
                if m.nlink() > 1 && !linked.insert((m.dev(), m.ino())) {
                    continue;
                }
                total.files += 1;
                total.bytes += m.len();
                total.allocated = total.allocated.map(|a| a + m.blocks() * 512);
            }
            if last.elapsed() >= Duration::from_millis(100) {
                last = Instant::now();
                seen(&total);
            }
        }
        Ok(total)
    }

    pub fn folder_size(dir: &Path, cancel: &dyn Fn() -> bool, on_progress: &mut dyn FnMut(&FolderSize)) -> anyhow::Result<FolderSize> {
        walk(dir, cancel, on_progress)
    }

    struct Slot {
        bytes: AtomicU64,
        done: parking_lot::Mutex<Option<FolderSize>>,
    }

    pub struct SizeBatch {
        slots: Vec<Arc<Slot>>,
        left: Arc<AtomicU64>,
        cancelled: Arc<AtomicBool>,
    }

    impl SizeBatch {
        /// Starts at once (two walkers; nothing touches the disk on the calling thread).
        pub fn start(dirs: Vec<PathBuf>) -> Arc<Self> {
            let slots: Vec<Arc<Slot>> = dirs.iter().map(|_| Arc::new(Slot { bytes: AtomicU64::new(0), done: parking_lot::Mutex::new(None) })).collect();
            let left = Arc::new(AtomicU64::new(dirs.len() as u64));
            let cancelled = Arc::new(AtomicBool::new(false));
            let queue = Arc::new(parking_lot::Mutex::new(dirs.into_iter().zip(slots.iter().cloned()).collect::<Vec<_>>()));
            for _ in 0..2 {
                let (queue, left, cancelled) = (queue.clone(), left.clone(), cancelled.clone());
                let _ = std::thread::Builder::new().name("rf-dirsize".into()).spawn(move || {
                    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 10) };
                    loop {
                        let Some((dir, slot)) = queue.lock().pop() else { return };
                        let size = shared_cache().get(&dir).map(Ok).unwrap_or_else(|| {
                            let r = walk(&dir, &|| cancelled.load(Ordering::Relaxed), &mut |f| slot.bytes.store(f.bytes, Ordering::Relaxed));
                            if let Ok(s) = &r {
                                shared_cache().insert(&dir, *s);
                            }
                            r
                        });
                        *slot.done.lock() = Some(size.unwrap_or_default());
                        left.fetch_sub(1, Ordering::Relaxed);
                    }
                });
            }
            Arc::new(Self { slots, left, cancelled })
        }
        pub fn len(&self) -> usize { self.slots.len() }
        pub fn is_empty(&self) -> bool { self.slots.is_empty() }
        pub fn state(&self, i: usize) -> SizeState {
            match self.slots.get(i) {
                Some(s) => match *s.done.lock() {
                    Some(f) => SizeState::Done(f),
                    None => SizeState::Partial(s.bytes.load(Ordering::Relaxed)),
                },
                None => SizeState::Done(FolderSize::default()),
            }
        }
        pub fn totals(&self, i: usize) -> FolderSize {
            self.slots.get(i).map(|s| s.done.lock().unwrap_or(FolderSize { bytes: s.bytes.load(Ordering::Relaxed), ..Default::default() })).unwrap_or_default()
        }
        pub fn finished(&self) -> bool { self.left.load(Ordering::Relaxed) == 0 }
        pub fn cancel(&self) { self.cancelled.store(true, Ordering::Relaxed); }
    }

    /// Sizes measured in this run, checked against the folder's last-write time (kept in memory only).
    pub struct FolderSizeCache {
        map: parking_lot::Mutex<HashMap<PathBuf, (FolderSize, Option<SystemTime>)>>,
        capacity: usize,
    }

    fn mtime(dir: &Path) -> Option<SystemTime> { std::fs::metadata(dir).and_then(|m| m.modified()).ok() }

    impl FolderSizeCache {
        pub fn new(capacity: usize) -> Self { Self { map: Default::default(), capacity: capacity.max(16) } }
        pub fn get(&self, dir: &Path) -> Option<FolderSize> {
            let (size, at) = *self.map.lock().get(dir)?;
            (at == mtime(dir)).then_some(size)
        }
        pub fn provisional(&self, _dir: &Path) -> Option<FolderSize> { None }
        pub fn insert(&self, dir: &Path, size: FolderSize) {
            let mut m = self.map.lock();
            if m.len() >= self.capacity {
                m.clear();
            }
            m.insert(dir.to_path_buf(), (size, mtime(dir)));
        }
        pub fn invalidate(&self, dir: &Path) { self.map.lock().retain(|k, _| !k.starts_with(dir)); }
        pub fn invalidate_up(&self, dir: &Path) {
            self.invalidate(dir);
            let mut m = self.map.lock();
            for a in dir.ancestors().skip(1) {
                m.remove(a);
            }
        }
        pub fn clear(&self) { self.map.lock().clear(); }
        pub fn get_or_compute(&self, dir: &Path, cancel: &dyn Fn() -> bool, on_progress: &mut dyn FnMut(&FolderSize)) -> anyhow::Result<FolderSize> {
            if let Some(s) = self.get(dir) {
                return Ok(s);
            }
            let s = walk(dir, cancel, on_progress)?;
            self.insert(dir, s);
            Ok(s)
        }
        pub fn save_to(&self, _path: &Path, _limit: usize) -> std::io::Result<()> { Ok(()) }
        pub fn load_from(&self, _path: &Path) -> usize { 0 }
        pub fn persist(&'static self, _path: PathBuf) {}
    }

    pub fn shared_cache() -> &'static FolderSizeCache {
        static CACHE: OnceLock<FolderSizeCache> = OnceLock::new();
        CACHE.get_or_init(|| FolderSizeCache::new(20_000))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_folder_counts_its_files_and_subfolders() {
            let d = std::env::temp_dir().join(format!("rf-dirsize-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(d.join("a/b")).unwrap();
            std::fs::write(d.join("x"), vec![0u8; 1000]).unwrap();
            std::fs::write(d.join("a/b/y"), vec![0u8; 24]).unwrap();
            let s = folder_size(&d, &|| false, &mut |_| {}).unwrap();
            assert_eq!((s.bytes, s.files, s.dirs), (1024, 2, 2));
            let b = SizeBatch::start(vec![d.clone()]);
            while !b.finished() { std::thread::sleep(Duration::from_millis(10)); }
            assert_eq!(b.state(0), SizeState::Done(s));
            let _ = std::fs::remove_dir_all(&d);
        }
    }
}

pub mod git {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use anyhow::Result;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum FileState { Modified, Added, Deleted, Renamed, Untracked, Ignored, Conflicted }

    impl FileState {
        pub fn label(self) -> &'static str {
            match self {
                Self::Modified => "M",
                Self::Added => "A",
                Self::Deleted => "D",
                Self::Renamed => "R",
                Self::Untracked => "?",
                Self::Ignored => "!",
                Self::Conflicted => "U",
            }
        }
    }

    #[derive(Debug, Clone, Default)]
    pub struct GitStatus {
        pub root: PathBuf,
        pub branch: String,
        pub ahead: u32,
        pub behind: u32,
        pub files: HashMap<PathBuf, FileState>,
        pub dirs: HashMap<PathBuf, FileState>,
    }

    impl GitStatus {
        pub fn reindex(&mut self) {}
        pub fn is_clean(&self) -> bool { self.files.is_empty() }
    }

    #[derive(Debug, Clone)]
    pub struct Branch {
        pub name: String,
        pub is_remote: bool,
        pub is_head: bool,
        pub upstream: Option<String>,
        pub ahead: u32,
        pub behind: u32,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum CheckoutMode { Normal, Stash, Discard }

    #[derive(Debug, Clone)]
    pub struct Commit {
        pub sha: String,
        pub message: String,
        pub author: String,
        pub time_ms: i64,
    }

    pub fn repo_root(_dir: &Path) -> Option<PathBuf> { None }
    pub fn status(_repo_root: &Path) -> Result<GitStatus> { anyhow::bail!("git not wired on Linux yet") }
    pub fn parse_porcelain_v2(root: &Path, _raw: &[u8]) -> GitStatus {
        GitStatus { root: root.to_path_buf(), ..Default::default() }
    }
    pub fn state_for_child(_status: &GitStatus, _dir: &Path, _name: &str) -> Option<FileState> { None }
    pub fn states_in(_status: &GitStatus, _dir: &Path) -> Vec<FileState> { Vec::new() }
    pub fn branches(_root: &Path) -> Result<Vec<Branch>> { Ok(Vec::new()) }
    pub fn checkout(_root: &Path, _branch: &str, _mode: CheckoutMode) -> Result<()> { anyhow::bail!("not implemented") }
    pub fn is_valid_branch_name(name: &str) -> bool { !name.is_empty() && !name.contains(' ') }
    pub fn create_branch(_root: &Path, _name: &str, _from: Option<&str>, _checkout: bool) -> Result<()> { anyhow::bail!("not implemented") }
    pub fn delete_branch(_root: &Path, _name: &str, _force: bool) -> Result<()> { anyhow::bail!("not implemented") }
    pub fn fetch(_root: &Path, _on_progress: &mut dyn FnMut(&str)) -> Result<()> { anyhow::bail!("not implemented") }
    pub fn pull(_root: &Path, _on_progress: &mut dyn FnMut(&str)) -> Result<()> { anyhow::bail!("not implemented") }
    pub fn push(_root: &Path, _on_progress: &mut dyn FnMut(&str)) -> Result<()> { anyhow::bail!("not implemented") }
    pub fn sync(_root: &Path, _on_progress: &mut dyn FnMut(&str)) -> Result<()> { anyhow::bail!("not implemented") }
    pub fn remote_url(_root: &Path) -> Option<String> { None }
    pub fn connect_remote(_root: &Path, _url: &str) -> Result<()> { anyhow::bail!("not implemented") }
    pub fn has_changes(_root: &Path) -> bool { false }
    pub fn commit_all(_root: &Path, _message: &str) -> Result<()> { anyhow::bail!("not implemented") }
    pub fn init(_dir: &Path) -> Result<()> { anyhow::bail!("not implemented") }
    pub fn clone(_url: &str, _dest_parent: &Path, _on_progress: &mut dyn FnMut(&str)) -> Result<PathBuf> { anyhow::bail!("not implemented") }
    pub fn last_commit(_root: &Path, _path: Option<&Path>) -> Option<Commit> { None }
    pub fn last_commits_of_children(_root: &Path, _dir: &Path, _names: &[String], _max_commits: usize) -> HashMap<String, Commit> {
        HashMap::new()
    }
}

pub mod git_program {
    pub fn set(_program: &str) {}
    pub fn peek(_setting: &str) -> (Option<Option<String>>, bool) { (Some(None), true) }
    pub fn refresh(_setting: &str) -> bool { false }
    pub fn forget(_setting: &str) {}
}

pub mod handover {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;
    use crate::single_instance::{InstanceGuard, Role};

    pub struct Limits {
        pub connect: Duration,
        pub stall: Duration,
        pub exit_wait: Duration,
    }

    pub const LIMITS: Limits = Limits {
        connect: Duration::from_secs(2),
        stall: Duration::from_secs(5),
        exit_wait: Duration::from_secs(5),
    };

    pub struct Gate {
        leaving: AtomicBool,
    }

    impl Gate {
        pub const fn new() -> Gate { Gate { leaving: AtomicBool::new(false) } }
        pub fn admit(&self) -> bool { !self.leaving.load(Ordering::Relaxed) }
        pub fn finished(&self) -> bool { false }
        pub fn try_leave(&self) -> bool {
            self.leaving.store(true, Ordering::Relaxed);
            true
        }
        pub fn leave_now(&self) { self.leaving.store(true, Ordering::Relaxed); }
        pub fn is_leaving(&self) -> bool { self.leaving.load(Ordering::Relaxed) }
        pub fn stay(&self) { self.leaving.store(false, Ordering::Relaxed); }
    }

    pub static GATE: Gate = Gate::new();
    /// For the sockets of programs that never leave half-way (DirectLook, the dock's search): always admits.
    pub static OPEN: Gate = Gate::new();

    pub fn tracing() -> bool { true }
    /// The steps of a launch go to the log (issue 2: Super+E sometimes started a second rustyfiles beside the first, with nothing
    /// saying why).
    pub fn trace(step: &str) { log::info!("handover: {step}"); }

    // One running rustyfiles per user: a second launch hands its folder to the first through a Unix socket in
    // $XDG_RUNTIME_DIR and ends (the Windows side does this with a named pipe). A line goes over, a line ("ok" or
    // "no") comes back. Issue 2: without it every folder opened from another program was a new process.
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;

    /// The bound sockets not yet served, by program (`single_instance` binds DirectLook's and the search's here too).
    static LISTENERS: parking_lot::Mutex<Vec<(String, UnixListener)>> = parking_lot::Mutex::new(Vec::new());

    /// Binds `app`'s socket, taking over one a crash left behind.
    pub(crate) fn bind(app: &str) {
        if let Some(l) = listen(app) {
            LISTENERS.lock().push((app.to_string(), l));
        }
    }
    fn listen(app: &str) -> Option<UnixListener> {
        let path = socket_path(app);
        let _ = std::fs::remove_file(&path);
        let l = UnixListener::bind(&path).map_err(|e| log::warn!("single instance socket {}: {e}", path.display())).ok()?;
        // only this user may talk to it (the socket falls back to the shared temp folder without $XDG_RUNTIME_DIR)
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        Some(l)
    }
    #[cfg(test)]
    pub(crate) fn unbind(app: &str) { let _ = std::fs::remove_file(socket_path(app)); }
    /// Sends one line to `app`; `None` when nobody listens, else whether it answered "ok".
    pub(crate) fn send_line(app: &str, message: &str, limit: Duration) -> Option<bool> {
        send(app, message, &Limits { connect: limit, stall: limit, exit_wait: limit })
    }

    fn socket_path(app: &str) -> PathBuf {
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        dir.join(format!("{app}-{}.sock", unsafe { libc::getuid() }))
    }

    pub struct Ack(Option<UnixStream>);
    impl Ack {
        fn answer(&mut self, word: &str) -> bool {
            self.0.take().is_some_and(|mut s| s.write_all(word.as_bytes()).is_ok())
        }
        /// (the return is whether a quit was held back for this request: never here, `Gate::try_leave` holds none back)
        pub fn done(mut self) -> bool { self.answer("ok\n"); false }
        pub fn refuse(mut self) -> bool { trace("first: request refused, the second launch shows it itself"); self.answer("no\n"); false }
    }
    impl Drop for Ack {
        fn drop(&mut self) { let _ = self.answer("ok\n"); }
    }

    pub fn serve(on_message: impl Fn(String, Ack) + Send + Sync + 'static) { serve_with("rustyfiles", &GATE, on_message) }
    pub fn serve_with(app: &str, gate: &'static Gate, on_message: impl Fn(String, Ack) + Send + Sync + 'static) {
        let taken = {
            let mut l = LISTENERS.lock();
            l.iter().position(|(a, _)| a == app).map(|i| l.remove(i).1)
        };
        let Some(listener) = taken.or_else(|| listen(app)) else { return };
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(LIMITS.connect));
                let mut line = String::new();
                if BufReader::new(&stream).read_line(&mut line).is_err() {
                    continue;
                }
                let msg = line.trim_end_matches(['\r', '\n']).to_string();
                let mut ack = Ack(Some(stream));
                if !gate.admit() {
                    ack.answer("no\n");
                    continue;
                }
                on_message(msg, ack);
            }
        });
    }

    fn send(app: &str, message: &str, lim: &Limits) -> Option<bool> {
        let mut s = UnixStream::connect(socket_path(app)).ok()?;
        let _ = s.set_write_timeout(Some(lim.connect));
        let _ = s.set_read_timeout(Some(lim.stall));
        s.write_all(format!("{}\n", message.replace('\n', " ")).as_bytes()).ok()?;
        let mut reply = String::new();
        BufReader::new(&s).read_line(&mut reply).ok()?;
        Some(reply.trim() == "ok")
    }

    /// Brings the running window forward: Wayland gives no program that right, Hyprland's own command does.
    fn raise_running() {
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() && crate::ops::which("hyprctl").is_some() {
            let _ = std::process::Command::new("hyprctl").args(["dispatch", "focuswindow", "class:com.rustyfiles.linux"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
        }
    }

    pub fn acquire(message: &str) -> Role { acquire_in("rustyfiles", message, &LIMITS) }
    pub fn send_followup(message: &str) -> bool { send("rustyfiles", message, &LIMITS).unwrap_or(false) }
    pub fn acquire_in(app: &str, message: &str, lim: &Limits) -> Role {
        // A "no" is asked again for a moment: the running one may be between two states (a window closing, one being made). Going on
        // at once made a second rustyfiles with a window of its own, which then lived on in the background (issue 2).
        let mut answer = send(app, message, lim);
        let mut tries = 0;
        while answer == Some(false) && tries < 6 {
            std::thread::sleep(Duration::from_millis(250));
            tries += 1;
            answer = send(app, message, lim);
        }
        match answer {
            Some(true) => {
                trace(&format!("second: handed over (after {tries} retries)"));
                std::thread::sleep(Duration::from_millis(150));
                raise_running();
                return Role::Forwarded;
            }
            // the running one is leaving: this one shows the folder itself (without the socket)
            Some(false) => {
                trace("second: refused, showing it here");
                return Role::Primary(InstanceGuard);
            }
            None => trace("second: nobody answered, this one is the first"),
        }
        // nobody answered: a socket left by a crash is taken over
        bind(app);
        Role::Primary(InstanceGuard)
    }
}

pub mod hash {
    use std::io::Read;
    use std::path::Path;

    #[derive(Debug, Clone, Default)]
    pub struct Hashes {
        pub md5: String,
        pub sha1: String,
        pub sha256: String,
        pub sha384: String,
        pub sha512: String,
        pub crc32: String,
        pub size: u64,
    }

    #[derive(Debug)]
    pub struct Cancelled;

    impl std::fmt::Display for Cancelled {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Cancelled")
        }
    }
    impl std::error::Error for Cancelled {}

    pub fn compute(
        path: &Path,
        on_progress: &mut dyn FnMut(u64, u64),
        cancel: &dyn Fn() -> bool,
    ) -> anyhow::Result<Hashes> {
        let mut f = std::fs::File::open(path)?;
        let total = f.metadata().map(|m| m.len()).unwrap_or(0);
        crate::pictures::hashes(&mut f, total, on_progress, cancel)
    }

    pub fn compute_reader(
        reader: &mut dyn Read,
        total: u64,
        on_progress: &mut dyn FnMut(u64, u64),
        cancel: &dyn Fn() -> bool,
    ) -> anyhow::Result<Hashes> {
        crate::pictures::hashes(reader, total, on_progress, cancel)
    }
}

pub mod known {
    use std::path::PathBuf;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum KnownFolder { Desktop, Downloads, Documents, Pictures, Music, Videos, Profile }

    impl KnownFolder {
        pub const PINNED_DEFAULTS: [KnownFolder; 6] = [
            KnownFolder::Desktop,
            KnownFolder::Downloads,
            KnownFolder::Documents,
            KnownFolder::Pictures,
            KnownFolder::Music,
            KnownFolder::Videos,
        ];

        pub fn title(self) -> &'static str {
            match self {
                Self::Desktop => "Desktop",
                Self::Downloads => "Downloads",
                Self::Documents => "Documents",
                Self::Pictures => "Pictures",
                Self::Music => "Music",
                Self::Videos => "Videos",
                Self::Profile => "Home",
            }
        }

        pub fn this_pc_name(self) -> &'static str {
            self.title()
        }

        pub fn path(self) -> Option<PathBuf> {
            match self {
                Self::Desktop => dirs::desktop_dir(),
                Self::Downloads => dirs::download_dir(),
                Self::Documents => dirs::document_dir(),
                Self::Pictures => dirs::picture_dir(),
                Self::Music => dirs::audio_dir(),
                Self::Videos => dirs::video_dir(),
                Self::Profile => dirs::home_dir(),
            }
        }
    }

    pub fn known_folders() -> Vec<(KnownFolder, PathBuf)> {
        [
            KnownFolder::Profile,
            KnownFolder::Desktop,
            KnownFolder::Downloads,
            KnownFolder::Documents,
            KnownFolder::Pictures,
            KnownFolder::Music,
            KnownFolder::Videos,
        ]
        .into_iter()
        .filter_map(|k| k.path().filter(|p| p.exists()).map(|p| (k, p)))
        .collect()
    }
}

pub mod listing {
    use std::path::Path;
    use std::time::UNIX_EPOCH;
    use rf_core::{Entry, EntryKind};

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum ListError {
        NotFound,
        AccessDenied,
        InvalidName,
        NotReady,
        NetworkPath,
        ServerSilent,
        Os(u32),
        Cancelled,
    }

    impl std::fmt::Display for ListError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Self::NotFound => f.write_str("not found"),
                Self::AccessDenied => f.write_str("access denied"),
                Self::InvalidName => f.write_str("invalid name"),
                Self::NotReady => f.write_str("not ready"),
                Self::NetworkPath => f.write_str("network path"),
                Self::ServerSilent => f.write_str("server did not answer"),
                Self::Os(code) => write!(f, "OS error {code}"),
                Self::Cancelled => f.write_str("cancelled"),
            }
        }
    }
    impl std::error::Error for ListError {}

    fn map_err(e: std::io::Error) -> ListError {
        match e.kind() {
            std::io::ErrorKind::NotFound => ListError::NotFound,
            std::io::ErrorKind::PermissionDenied => ListError::AccessDenied,
            _ => ListError::Os(e.raw_os_error().unwrap_or(0) as u32),
        }
    }

    fn entry_from(name: &str, meta: &std::fs::Metadata, link: bool) -> Entry {
        let is_dir = meta.is_dir();
        let kind = if is_dir { EntryKind::Dir } else { EntryKind::File };
        let to_ms = |t: std::io::Result<std::time::SystemTime>| -> i64 {
            t.ok()
                .and_then(|s| s.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis() as i64)
        };
        let mut attrs = 0u32;
        if is_dir { attrs |= rf_core::entry::attrs::DIRECTORY; }
        if name.starts_with('.') { attrs |= rf_core::entry::attrs::HIDDEN; }
        if meta.permissions().readonly() { attrs |= rf_core::entry::attrs::READONLY; }
        if link { attrs |= rf_core::entry::attrs::REPARSE_POINT; }
        let mut e = Entry::new(
            name,
            kind,
            if is_dir { 0 } else { meta.len() },
            to_ms(meta.modified()),
            to_ms(meta.created()),
            attrs,
        );
        e.link = link;
        e
    }

    /// Minimal `read_dir` scaffolding so opening a folder works; full POSIX
    /// listing with tests lands in the next PR.
    pub fn list_dir(
        dir: &Path,
        batch_size: usize,
        cancel: &dyn Fn() -> bool,
        on_batch: &mut dyn FnMut(Vec<Entry>),
    ) -> Result<usize, ListError> {
        // a drive in the list that is not mounted yet: opening it mounts it (udisks2) at the place it was listed at
        if !dir.exists() {
            match crate::devices::mount_for(dir) {
                Ok(Some(at)) if at == dir || dir.exists() => {}
                Ok(Some(at)) => return list_dir(&at.join(dir.strip_prefix(dir).unwrap_or(Path::new(""))), batch_size, cancel, on_batch),
                Ok(None) => return Err(ListError::NotFound),
                Err(e) => {
                    log::warn!("mount {}: {e:#}", dir.display());
                    return Err(ListError::NotReady);
                }
            }
        }
        let rd = std::fs::read_dir(dir).map_err(map_err)?;
        let cap = batch_size.max(1).min(4096);
        let mut batch = Vec::with_capacity(cap);
        let mut total = 0usize;
        for item in rd {
            if cancel() {
                return Err(ListError::Cancelled);
            }
            let Ok(de) = item else { continue };
            let name = de.file_name().to_string_lossy().into_owned();
            let link = de.file_type().map_or(false, |ft| ft.is_symlink());
            // a link is shown as what it points to (a link to a folder opens like a folder); a broken one as itself
            let meta = if link { std::fs::metadata(de.path()).or_else(|_| de.metadata()) } else { de.metadata() };
            let Ok(meta) = meta else { continue };
            batch.push(entry_from(&name, &meta, link));
            total += 1;
            if batch.len() >= cap {
                on_batch(std::mem::replace(&mut batch, Vec::with_capacity(cap)));
            }
        }
        if !batch.is_empty() {
            on_batch(batch);
        }
        Ok(total)
    }

    pub fn stat_entry(dir: &Path, name: &str) -> Result<Option<Entry>, ListError> {
        let path = dir.join(name);
        let link = std::fs::symlink_metadata(&path).map_or(false, |m| m.file_type().is_symlink());
        match std::fs::metadata(&path).or_else(|_| std::fs::symlink_metadata(&path)) {
            Ok(meta) => Ok(Some(entry_from(name, &meta, link))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(map_err(e)),
        }
    }
}

pub mod look {
    pub mod keys {
        pub const VK_RETURN: u32 = 0x0D;
        pub const VK_ESCAPE: u32 = 0x1B;
        pub const VK_SPACE: u32 = 0x20;
        pub const VK_LEFT: u32 = 0x25;
        pub const VK_UP: u32 = 0x26;
        pub const VK_RIGHT: u32 = 0x27;
        pub const VK_DOWN: u32 = 0x28;
        pub const VK_F5: u32 = 0x74;
        pub const VK_F11: u32 = 0x7A;
        pub const HOLD_CLOSE_MS: u64 = 750;
        pub const GUARD_MS: u64 = 1000;

        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum LookKey { Space, Enter, Escape, Up, Down, Left, Right, F5, F11 }
        impl LookKey {
            pub fn from_vk(_vk: u32) -> Option<LookKey> { None }
        }

        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum LookAction { Toggle, RunAndClose, Close, Reload, Fullscreen, SelectionMoved }

        #[derive(Default)]
        pub struct KeyGate;
        impl KeyGate {
            pub fn new() -> KeyGate { KeyGate }
            pub fn foreground_changed(&mut self) {}
            pub fn space_held(&self) -> bool { false }
            pub fn pointer_used(&mut self) {}
            pub fn on_key(&mut self, _vk: u32, _down: bool, _modifiers: bool, _now_ms: u64, _target_ok: bool) -> Option<LookAction> {
                None
            }
        }
    }

    pub mod target {
        use std::path::PathBuf;

        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum TargetKind { Explorer, Desktop, Dialog, Everything, DirectoryOpus, None }

        pub enum ExplorerPlace {
            Path(PathBuf),
            Shell(String),
            None,
        }

        pub fn classify(_class: &str, _title: &str, _has_shell_view: bool, _has_dui_view: bool) -> TargetKind {
            TargetKind::None
        }
        pub fn foreground_target() -> (TargetKind, isize) { (TargetKind::None, 0) }
        pub fn is_typing(_hwnd: isize) -> bool { false }
        pub fn selected_path(_kind: TargetKind, _hwnd: isize) -> Option<PathBuf> { None }
        pub fn explorer_place(_hwnd: isize) -> Option<crate::explorer_catch::Caught> { None }
        pub fn explorer_place_now(_hwnd: isize) -> ExplorerPlace { ExplorerPlace::None }
    }

    pub mod hook {
        use super::keys::LookAction;
        use super::target::TargetKind;

        pub struct LookEvent {
            pub action: LookAction,
            pub target: TargetKind,
            pub hwnd: isize,
        }

        pub struct HookHandle;
        impl HookHandle {
            pub fn stop(self) {}
        }

        pub fn set_own_windows(_hwnds: Vec<isize>) {}
        pub fn pointer_in_preview() {}
        pub fn start(_on_event: impl Fn(LookEvent) + Send + 'static) -> HookHandle { HookHandle }
    }

    pub mod win {
        pub fn work_area_at_cursor() -> [f32; 4] { [0.0, 0.0, 1920.0, 1080.0] }
        pub fn work_area_of(_hwnd: isize) -> [f32; 4] { [0.0, 0.0, 1920.0, 1080.0] }
        pub fn allow_any_foreground() {}
        pub fn set_topmost(_hwnd: isize, _on: bool) {}
        pub fn set_rect(_hwnd: isize, _rect: [f32; 4], _scale: f32) {}
        pub fn set_show_in_taskbar(_hwnd: isize, _show: bool) {}
        pub fn process_running(_exe: &str) -> bool { false }
        pub fn in_top_strip(_p: (i32, i32), _width: i32, _strip: i32) -> bool { false }
        pub fn pointer_in_top_strip(_hwnd: isize, _strip: i32) -> bool { false }
        pub fn raise_without_focus(_hwnd: isize) {}
    }

    pub mod decode {
        use std::path::Path;
        use crate::thumbs::Bgra;

        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum DecodedSource {
            Image,
            WindowsCodec,
            EmbeddedJpeg,
            ShellThumbnail,
            ShellImage,
        }

        pub struct Decoded {
            pub source: DecodedSource,
            pub frames: Vec<(Bgra, u32)>,
            pub orientation: u8,
            pub exif: Vec<(String, String)>,
            pub width: u32,
            pub height: u32,
        }

        pub fn is_raw(_ext: &str) -> bool { false }
        pub fn decode_raw_preview(_path: &Path, _max_side: u32) -> Option<Decoded> { None }
        pub fn dimensions(path: &Path) -> Option<(u32, u32)> { crate::pictures::dimensions(path) }
        pub fn decode_full(path: &Path, max_side: u32) -> anyhow::Result<Decoded> { decode_picture(path, max_side) }
        pub fn decode_picture(path: &Path, max_side: u32) -> anyhow::Result<Decoded> {
            let (width, height) = crate::pictures::dimensions(path).unwrap_or((0, 0));
            let frames = crate::pictures::decode_frames(path, max_side)?;
            Ok(Decoded { source: DecodedSource::Image, frames, orientation: 1, exif: Vec::new(), width, height })
        }
        pub fn decode_raw_detail(
            _path: &Path,
            _max_side: u32,
            _preview_orientation: u8,
            _preview_size: (u32, u32),
        ) -> anyhow::Result<Decoded> {
            anyhow::bail!("RAW decode not implemented on Linux yet")
        }
        pub fn same_raw_aspect(_a: (u32, u32), _b: (u32, u32)) -> bool { true }
    }

    pub mod pdf {
        use std::path::Path;
        use crate::thumbs::Bgra;

        pub const MAX_WIDTH: u32 = 4096;

        #[derive(Debug, PartialEq, Eq)]
        pub enum PdfError { Password, Unreadable }
        impl std::fmt::Display for PdfError {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("PDF password error")
            }
        }
        impl std::error::Error for PdfError {}

        pub struct Pdf;
        impl Pdf {
            pub fn open(_path: &Path, _password: Option<&str>) -> anyhow::Result<Pdf> {
                anyhow::bail!("PDF preview not implemented on Linux yet")
            }
            pub fn page_count(&self) -> u32 { 0 }
            pub fn page_size(&self, _index: u32) -> anyhow::Result<(f32, f32)> { Ok((0.0, 0.0)) }
            pub fn render(&self, _index: u32, _width: u32) -> anyhow::Result<Bgra> {
                anyhow::bail!("PDF preview not implemented on Linux yet")
            }
        }
    }
}

pub mod memory {
    pub fn trim_working_set() {}
}

pub mod openrules {
    use std::path::Path;
    use std::sync::{Arc, OnceLock};
    use parking_lot::RwLock;
    use rf_core::openrules::OpenRule;

    fn store() -> &'static RwLock<Arc<Vec<OpenRule>>> {
        static RULES: OnceLock<RwLock<Arc<Vec<OpenRule>>>> = OnceLock::new();
        RULES.get_or_init(|| RwLock::new(Arc::new(Vec::new())))
    }

    pub fn set(rules: Vec<OpenRule>) { *store().write() = Arc::new(rules); }
    pub fn set_open_alone(_on: bool) {}
    pub fn rules() -> Arc<Vec<OpenRule>> { store().read().clone() }
    pub fn programs_for(_path: &Path) -> Vec<String> { Vec::new() }
    pub fn open_many(files: Vec<std::path::PathBuf>) {
        for f in files {
            let _ = open(&f);
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Opened { Default, With(String) }

    pub fn default_for(_path: &Path, _rules: &[OpenRule], _is_dir: impl Fn(&Path) -> bool) -> Option<String> { None }
    pub fn open(path: &Path) -> anyhow::Result<Opened> {
        crate::shell::open(path)?;
        Ok(Opened::Default)
    }
    pub fn open_in_order(path: &Path, _key: rf_core::sort::SortKey, _ascending: bool) -> anyhow::Result<Opened> {
        open(path)
    }
    pub fn open_in(_program: &str, _file: &Path) -> anyhow::Result<()> {
        anyhow::bail!("open_in not implemented on Linux yet")
    }
}

pub mod organize {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use rf_core::organize::{FileFact, FileKind, ProtectedPaths, Step};

    pub trait Recycler {
        fn can_recycle(&self, path: &Path) -> bool;
        fn bin_takes(&self, _path: &Path) -> bool { true }
        fn recycle(&self, paths: &[PathBuf]) -> anyhow::Result<Vec<(PathBuf, PathBuf)>>;
    }

    pub const SETTLE_MS: i64 = 10_000;
    pub const AUTO_CAP: usize = 500;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Why { Gone, NotAFile, Hidden, Partial, OutsideRoot, Link, InUse, TooYoung, NoRecycleBin, BinRefuses, Changed }
    impl Why {
        pub fn text(self) -> &'static str { "" }
        pub fn retry_later(self) -> bool { false }
    }

    #[derive(Debug, Clone)]
    pub struct Skip { pub path: PathBuf, pub why: Why }
    #[derive(Debug, Clone)]
    pub struct Failure { pub path: PathBuf, pub message: String }

    #[derive(Debug, Clone, Default)]
    pub struct Record {
        pub token: u64,
        pub moves: Vec<(PathBuf, PathBuf)>,
        pub recycled: Vec<(PathBuf, PathBuf)>,
        pub created_dirs: Vec<PathBuf>,
    }
    impl Record {
        pub fn count(&self) -> usize { self.moves.len() + self.recycled.len() }
    }

    #[derive(Debug, Clone, Default)]
    pub struct Report {
        pub record: Record,
        pub failed: Vec<Failure>,
        pub skipped: Vec<Skip>,
        pub deferred_by_cap: usize,
        pub cancelled: bool,
    }
    impl Report {
        pub fn retry_later(&self) -> Vec<PathBuf> { Vec::new() }
    }

    #[derive(Debug, Clone)]
    pub struct RunOptions { pub automatic: bool, pub cap: usize, pub now_ms: i64 }
    impl RunOptions {
        pub fn manual(now_ms: i64) -> Self { Self { automatic: false, cap: usize::MAX, now_ms } }
        pub fn automatic(now_ms: i64) -> Self { Self { automatic: true, cap: AUTO_CAP, now_ms } }
    }

    pub struct ShellRecycler { pub tracker: Arc<crate::fileops::Tracker> }
    impl Recycler for ShellRecycler {
        fn can_recycle(&self, _path: &Path) -> bool { false }
        fn recycle(&self, _paths: &[PathBuf]) -> anyhow::Result<Vec<(PathBuf, PathBuf)>> {
            anyhow::bail!("not implemented on Linux yet")
        }
    }

    #[derive(Debug, Clone, Copy, Default)]
    pub struct BinSettings { pub disabled: bool, pub max_bytes: Option<u64>, pub drive_bytes: u64 }
    pub fn bin_accepts(_s: BinSettings, _size: u64) -> bool { false }
    pub fn bin_settings(_path: &Path) -> BinSettings { BinSettings::default() }
    pub fn move_no_replace(from: &Path, to: &Path) -> std::io::Result<()> { crate::fileops::rename_no_replace(from, to) }
    pub fn run(_steps: &[Step], _opts: &RunOptions, _recycler: &dyn Recycler, _progress: &dyn Fn(usize, usize, &str), _cancel: &AtomicBool) -> Report {
        Report::default()
    }

    #[derive(Debug, Clone, Default)]
    pub struct UndoReport { pub restored: usize, pub failed: Vec<Failure> }
    pub fn undo_moves(_rec: &Record) -> UndoReport { UndoReport::default() }
    pub fn redo_moves(_rec: &Record) -> UndoReport { UndoReport::default() }
    pub fn scan(_root: &Path, _subfolders: bool, _classify: fn(&str) -> FileKind, _protected: &ProtectedPaths, _cancelled: &dyn Fn() -> bool) -> Vec<FileFact> {
        Vec::new()
    }
    pub fn facts_for_names(_dir: &Path, _names: &[String], _classify: fn(&str) -> FileKind) -> Vec<FileFact> { Vec::new() }
    pub fn facts_for_paths(_paths: &[PathBuf], _classify: fn(&str) -> FileKind) -> Vec<FileFact> { Vec::new() }
    pub fn folder_problem(_root: &Path) -> Option<String> { None }
    pub fn exists(p: &Path) -> bool { p.exists() }
}

pub mod osver {
    pub const SYSTEM_BACKDROP_BUILD: u32 = 22621;
    pub fn build() -> u32 { 0 }
    /// A Wayland compositor draws a see-through window over what is behind it (and Hyprland and KWin blur it): the materials work.
    /// X11 without a compositor would show black, so there they stay off (issue 2).
    pub fn system_backdrops() -> bool { std::env::var_os("WAYLAND_DISPLAY").is_some() }
    pub fn has_system_backdrops(_build: u32) -> bool { false }
}

pub mod ownfolder {
    use std::path::{Path, PathBuf};

    pub fn is_inside(dir: &Path, root: &Path) -> bool { dir.starts_with(root) }
    pub fn install_root(_exe: &Path) -> Option<PathBuf> { None }
    pub fn neutral(profile: Option<PathBuf>, temp: PathBuf) -> PathBuf { profile.unwrap_or(temp) }
    pub fn must_leave(_exe: &Path, _cwd: &Path) -> bool { false }
    pub fn leave() -> Option<PathBuf> { None }
}

pub mod pane_picture {
    use std::path::Path;
    use crate::thumbs::Bgra;

    pub fn handles(path: &Path) -> bool { crate::pictures::decodable(path) }
    pub fn decode(path: &Path, max_side: u32) -> anyhow::Result<Bgra> { crate::pictures::decode(path, max_side) }
}

pub mod pe {
    use std::path::Path;

    #[derive(Debug, Clone, Default)]
    pub struct PeInfo {
        pub arch: &'static str,
        pub version: Option<String>,
        pub product: Option<String>,
        pub company: Option<String>,
        pub description: Option<String>,
        pub product_version: Option<String>,
        pub copyright: Option<String>,
        pub original_filename: Option<String>,
        pub language: Option<String>,
        pub trademarks: Option<String>,
        pub internal_name: Option<String>,
    }

    pub fn info(_path: &Path) -> Option<PeInfo> { None }
}

pub mod portable {
    use std::path::{Path, PathBuf};

    pub fn data_dir_for(_exe: &Path, _is_file: &dyn Fn(&Path) -> bool) -> Option<PathBuf> { None }
    pub fn data_dir() -> Option<PathBuf> { None }
    pub fn launcher() -> Option<PathBuf> { None }
    pub fn mark_window(_hwnd: isize, _app_id: &str) {}
}

pub mod psd_thumb {
    use std::path::Path;
    use crate::thumbs::Bgra;

    pub fn handles(_path: &Path) -> bool { false }
    pub fn thumbnail(_path: &Path, _size: u32) -> Option<Bgra> { None }
}

pub mod recycle {
    use std::path::{Path, PathBuf};

    #[derive(Debug, Clone)]
    pub struct RecycleItem {
        pub name: String,
        pub original_location: String,
        pub deleted_ms: i64,
        pub size: u64,
        pub parsing_path: String,
        pub is_dir: bool,
    }

    #[derive(Debug, Clone, Default)]
    pub struct Restored {
        pub done: usize,
        pub gone: usize,
        pub taken: Vec<(PathBuf, PathBuf)>,
    }

    pub struct ShellBin;
    impl crate::organize::Recycler for ShellBin {
        fn can_recycle(&self, path: &Path) -> bool { !crate::ops::in_trash(path) }
        fn recycle(&self, paths: &[PathBuf]) -> anyhow::Result<Vec<(PathBuf, PathBuf)>> {
            let t = crate::fileops::Tracker::new(Box::new(|_, _, _| {}), Default::default());
            let left = crate::ops::trash(paths, &t);
            if let Some((p, e)) = left.first() {
                anyhow::bail!("{}: {e}", p.display());
            }
            Ok(t.results.lock().unwrap().clone())
        }
    }
    impl rf_core::recycle_bin::BinBackend for ShellBin {
        fn list_keys(&self) -> anyhow::Result<Vec<String>> { list_keys_only() }
        fn delete_keys(&self, keys: &[String]) -> anyhow::Result<()> { delete_by_keys(keys) }
    }

    pub fn attribute_survey() -> anyhow::Result<(usize, usize, usize, usize, usize)> { Ok((0, 0, 0, 0, 0)) }
    // the home trash (freedesktop.org Trash spec, rf_core::freedesktop_trash); an item's key is its path inside `files/`
    pub fn list_keys_only() -> anyhow::Result<Vec<String>> {
        Ok(crate::ops::trash_list()?.into_iter().map(|i| i.trashed_path.to_string_lossy().into_owned()).collect())
    }
    pub fn list() -> anyhow::Result<Vec<RecycleItem>> {
        Ok(crate::ops::trash_list()?
            .into_iter()
            .map(|i| RecycleItem {
                name: i.original_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| i.name.clone()),
                original_location: i.original_location(),
                deleted_ms: i.deleted_ms,
                size: i.size,
                parsing_path: i.trashed_path.to_string_lossy().into_owned(),
                is_dir: i.is_dir,
            })
            .collect())
    }
    pub fn restore(items: &[RecycleItem]) -> anyhow::Result<()> {
        let keys: Vec<String> = items.iter().map(|i| i.parsing_path.clone()).collect();
        crate::ops::trash_restore_paths(&keys)
    }
    pub fn restore_moved(pairs: &[(PathBuf, PathBuf)], cancel: &dyn Fn() -> bool) -> Restored {
        let (done, gone, taken) = crate::ops::untrash_pairs(pairs, cancel);
        Restored { done, gone, taken }
    }
    pub fn cut(items: &[RecycleItem]) -> anyhow::Result<()> {
        let paths: Vec<PathBuf> = items.iter().map(|i| PathBuf::from(&i.parsing_path)).collect();
        crate::ops::set_files(&paths, crate::fileops::Transfer::Move);
        Ok(())
    }
    pub fn in_bin(path: &Path) -> bool { crate::ops::in_trash(path) }
    pub fn delete_by_keys(keys: &[String]) -> anyhow::Result<()> { crate::ops::trash_delete_paths(keys) }
    pub fn empty(_confirm: bool) -> anyhow::Result<()> { crate::ops::trash_empty() }
    pub fn info() -> anyhow::Result<(u64, u64)> { Ok((0, 0)) }
    pub fn drag_out(_owner: isize, _ui_thread: u32, _keys: &[String]) -> anyhow::Result<crate::dnd::DropEffect> {
        Ok(crate::dnd::DropEffect(0))
    }
    pub fn drop_into(_owner: isize, _dir: &Path, _bin_paths: &[PathBuf]) -> anyhow::Result<()> { Ok(()) }
}

pub mod rotate {
    use std::path::Path;

    pub fn can_rotate(p: &Path) -> bool { crate::pictures::decodable(p) && !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif") || e.eq_ignore_ascii_case("ico")) }
    pub fn next_orientation(cur: u16, _clockwise: bool) -> u16 { cur }
    pub fn rotate(path: &Path, clockwise: bool) -> anyhow::Result<()> { crate::pictures::rotate(path, clockwise) }
}

pub mod runcmd {
    use std::path::{Path, PathBuf};
    use std::time::Duration;
    use rf_core::addrcmd::CommandLine;

    #[derive(Debug, Clone)]
    pub struct Found {
        pub exe: PathBuf,
        pub args: String,
    }

    #[derive(Debug, Clone)]
    pub enum Started { Yes, Declined, Pending, Failed(String) }

    pub fn is_program_file(_p: &Path) -> bool { false }
    pub fn search_dirs() -> Vec<PathBuf> { Vec::new() }
    pub fn find(_readings: &[CommandLine], _work_dir: &Path) -> Option<Found> { None }
    pub fn find_with(
        _readings: &[CommandLine],
        _work_dir: &Path,
        _dirs: &[PathBuf],
        _exists: &dyn Fn(&Path) -> bool,
    ) -> Option<Found> {
        None
    }
    pub fn start(_found: &Found, _work_dir: &Path) -> Started { Started::Failed("not implemented on Linux yet".into()) }
    pub fn wait_for_start(_rx: &std::sync::mpsc::Receiver<Result<(), (u32, String)>>, _limit: Duration) -> Started {
        Started::Pending
    }
}

pub mod runfind {
    pub use crate::runcmd::{Found, find, is_program_file, search_dirs};
}

pub mod search {
    use std::path::PathBuf;
    use rf_core::Entry;

    #[derive(Debug, Clone)]
    pub struct SearchQuery {
        pub root: PathBuf,
        pub pattern: String,
        pub include_hidden: bool,
        pub max_results: usize,
    }

    #[derive(Debug, Clone)]
    pub struct SearchHit {
        pub path: PathBuf,
        pub entry: Entry,
    }

    #[derive(Debug, Clone, Default)]
    pub struct SearchStats {
        pub dirs_scanned: usize,
        pub entries_scanned: usize,
        pub hits: usize,
        pub skipped_dirs: usize,
        pub truncated: bool,
        pub cancelled: bool,
    }

    pub fn search(
        _query: &SearchQuery,
        _cancel: &dyn Fn() -> bool,
        _on_batch: &mut dyn FnMut(Vec<SearchHit>),
    ) -> anyhow::Result<SearchStats> {
        Ok(SearchStats::default())
    }
}

pub mod shell {
    use std::path::{Path, PathBuf};

    pub fn ensure_com() {}
    pub fn mark_ui_thread() {}
    pub fn suppress_critical_error_dialogs() {}
    pub fn notify_updated(_dir: &Path) {}
    pub fn note_recent(_path: &Path) {}
    pub fn records_recent(_path: &Path) -> bool { false }
    pub fn set_terminal(_program: &str, _profile: &str) {}
    pub fn is_windows_terminal(_program: &str) -> bool { false }
    pub fn open(path: &Path) -> anyhow::Result<()> { crate::ops::open(path) }
    pub fn open_with(path: &Path) -> anyhow::Result<()> { crate::ops::open(path) }
    pub fn open_with_dialog(_owner: isize, path: &Path) -> anyhow::Result<()> { crate::ops::open(path) }
    pub fn properties(_path: &Path) -> anyhow::Result<()> { Ok(()) }
    pub fn run_program(program: &Path, args: &str, dir: Option<&Path>) -> anyhow::Result<()> { crate::ops::run_program(program, args, dir) }
    pub fn open_terminal(dir: &Path) -> anyhow::Result<()> { crate::ops::open_terminal(dir) }
    pub fn open_terminal_admin(_dir: &Path) -> anyhow::Result<()> {
        anyhow::bail!("open_terminal_admin not implemented on Linux yet")
    }
    pub fn resolve_shell_path(_s: &str) -> Option<PathBuf> { None }
}

pub mod single_instance {
    use std::time::Duration;

    pub enum Role {
        Primary(InstanceGuard),
        Forwarded,
    }

    pub struct InstanceGuard;
    pub struct Presence;

    pub fn session_id() -> u32 { 0 }
    pub fn instance_name() -> String { "rustyfiles".into() }
    pub fn announce(_what: &str) -> Option<Presence> { Some(Presence) }
    pub fn is_announced(_what: &str) -> bool { false }
    pub fn wait_until_gone(_what: &str) -> bool { true }
    pub fn acquire(_message: &str) -> Role { Role::Primary(InstanceGuard) }

    // The other programs (DirectLook, the dock's search) talk over the same kind of socket as the file manager's own launches
    // (`handover`): one per program and user in $XDG_RUNTIME_DIR, a line over and "ok" back. Issue 2: as stubs, Space in rustyfiles
    // never reached DirectLook, and a second DirectLook started for every file.

    /// The first copy of `app` takes its socket; a later one hands `message` to it and is told to end.
    pub fn acquire_app(app: &str, message: &str) -> Role {
        match crate::handover::send_line(app, message, Duration::from_secs(2)) {
            Some(true) => Role::Forwarded,
            _ => {
                crate::handover::bind(app);
                Role::Primary(InstanceGuard)
            }
        }
    }
    /// Whether a running `app` took the line.
    pub fn send_to(app: &str, message: &str) -> bool { crate::handover::send_line(app, message, Duration::from_secs(2)) == Some(true) }
    pub fn serve(on_message: impl Fn(String) + Send + Sync + 'static) { serve_app(&instance_name(), on_message) }
    /// Every line that comes to `app`'s socket, on a thread of its own; the socket is made here when `acquire_app` did not.
    pub fn serve_app(app: &str, on_message: impl Fn(String) + Send + Sync + 'static) {
        crate::handover::serve_with(app, &crate::handover::OPEN, move |m, ack| {
            on_message(m);
            ack.done();
        });
    }
    pub fn runs_elevated_elsewhere(_app: &str) -> bool { false }
    pub fn elevated_copy_runs() -> bool { false }
    pub fn notice(_title: &str, _text: &str) {}

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_line_reaches_the_program_that_serves_it() {
            let app = format!("rf-test-{}", std::process::id());
            assert!(!send_to(&app, "x"), "nobody serves it yet");
            assert!(matches!(acquire_app(&app, "first"), Role::Primary(_)));
            let (tx, rx) = std::sync::mpsc::channel();
            serve_app(&app, move |m| {
                let _ = tx.send(m);
            });
            assert!(send_to(&app, "hello"));
            assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), "hello");
            assert!(matches!(acquire_app(&app, "second"), Role::Forwarded));
            assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), "second");
            crate::handover::unbind(&app);
        }
    }
}

pub mod sta {
    pub fn run(f: impl FnOnce(isize) + Send + 'static) { std::thread::spawn(move || f(0)); }
    pub fn run_drag(f: impl FnOnce(isize) + Send + 'static) { std::thread::spawn(move || f(0)); }
    pub fn run_preview(f: impl FnOnce(isize) + Send + 'static) { std::thread::spawn(move || f(0)); }
    pub fn call<R: Send + 'static>(limit: std::time::Duration, f: impl FnOnce() -> R + Send + 'static) -> Option<R> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || { let _ = tx.send(f()); });
        rx.recv_timeout(limit).ok()
    }
}

pub mod thumbs {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::Duration;

    #[derive(Clone)]
    pub struct Bgra {
        pub width: u32,
        pub height: u32,
        pub data: Vec<u8>,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Kind { Icon, Thumbnail, ThumbnailOnly }

    pub fn has_provider(ext: &str) -> bool { crate::pictures::has_provider(ext) }
    pub fn stand_in(_is_dir: bool, _ext: &str) -> PathBuf { PathBuf::new() }
    pub fn keep_gdiplus_alive() {}
    pub fn folder_has_own_icon(_attrs: u32) -> bool { false }
    pub fn has_unique_icon(_ext: &str) -> bool { false }
    pub fn picture_only(path: &Path, size: u32) -> Option<Bgra> { crate::pictures::thumbnail(path, size) }
    pub fn get_image(path: &Path, size: u32, kind: Kind) -> anyhow::Result<Bgra> {
        // (the type icons are the app's own, from the icon theme: only a file's own picture is made here)
        if kind == Kind::Icon {
            anyhow::bail!("no file icon on Linux");
        }
        crate::pictures::thumbnail(path, size).ok_or_else(|| anyhow::anyhow!("no thumbnail"))
    }
    pub fn set_video_thumbnail(f: fn(&Path, u32) -> Option<Bgra>) { let _ = crate::pictures::VIDEO.set(f); }

    #[derive(Clone)]
    pub struct Request {
        pub key: u64,
        pub path: PathBuf,
        pub size: u32,
        pub kind: Kind,
        pub urgent: bool,
        pub fit: Option<u32>,
        pub keep_icon: bool,
    }

    impl Request {
        pub fn new(key: u64, path: PathBuf, size: u32, kind: Kind) -> Self {
            Self { key, path, size, kind, urgent: false, fit: None, keep_icon: false }
        }
    }

    pub struct Response {
        pub key: u64,
        pub image: Option<Arc<Bgra>>,
        pub dropped: bool,
        pub waited: Duration,
        pub took: Duration,
        pub urgent: bool,
    }

    /// Worker pool for thumbnails (issue 2: a stub, so no picture ever came). Newest requests first: they are what the user looks
    /// at now. The workers run at a lower priority (nice 10) so they never compete with the window; `urgent` requests (the preview
    /// of the file just selected) jump the line.
    pub struct ThumbPool {
        queue: Arc<(parking_lot::Mutex<Vec<(Request, std::time::Instant)>>, parking_lot::Condvar)>,
        on_done: Arc<dyn Fn(Response) + Send + Sync>,
    }
    impl ThumbPool {
        pub fn new(workers: usize, on_done: impl Fn(Response) + Send + Sync + 'static) -> Self { Self::with_priority(workers, false, on_done) }
        pub fn with_priority(workers: usize, foreground: bool, on_done: impl Fn(Response) + Send + Sync + 'static) -> Self {
            let queue: Arc<(parking_lot::Mutex<Vec<(Request, std::time::Instant)>>, parking_lot::Condvar)> = Arc::new(Default::default());
            let on_done: Arc<dyn Fn(Response) + Send + Sync> = Arc::new(on_done);
            for i in 0..workers.max(1) {
                let (queue, on_done) = (queue.clone(), on_done.clone());
                let _ = std::thread::Builder::new().name(format!("rf-thumb-{i}")).spawn(move || {
                    if !foreground {
                        unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 10) };
                    }
                    loop {
                        let (req, queued) = {
                            let mut q = queue.0.lock();
                            loop {
                                // urgent ones first, then the newest
                                if let Some(i) = q.iter().rposition(|(r, _)| r.urgent) {
                                    break q.remove(i);
                                }
                                if let Some(x) = q.pop() {
                                    break x;
                                }
                                queue.1.wait(&mut q);
                            }
                        };
                        let started = std::time::Instant::now();
                        let image = get_image(&req.path, req.fit.unwrap_or(req.size), req.kind).ok().map(Arc::new);
                        on_done(Response { key: req.key, image, dropped: false, waited: started - queued, took: started.elapsed(), urgent: req.urgent });
                    }
                });
            }
            Self { queue, on_done }
        }
        pub fn request(&self, req: Request) {
            let mut q = self.queue.0.lock();
            // a bounded backlog: the oldest (scrolled away) are dropped and told, to be asked again when seen
            let dropped: Vec<(Request, std::time::Instant)> = if q.len() > 512 { q.drain(0..256).collect() } else { Vec::new() };
            q.push((req, std::time::Instant::now()));
            drop(q);
            self.queue.1.notify_one();
            for (d, at) in dropped {
                (self.on_done)(Response { key: d.key, image: None, dropped: true, waited: at.elapsed(), took: Duration::ZERO, urgent: d.urgent });
            }
        }
        pub fn clear(&self) { self.queue.0.lock().clear(); }
    }
}

pub mod toast_post {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};

    pub struct Button {
        pub label: String,
        pub argument: String,
    }

    pub struct Toast<'a> {
        pub tag: &'a str,
        pub title: &'a str,
        pub lines: &'a [&'a str],
        pub launch: &'a str,
        pub buttons: &'a [Button],
        pub stays: bool,
    }

    // The desktop's own notifications (any freedesktop notification daemon: mako, dunst, swaync, GNOME's, KDE's) through
    // notify-send, which waits for a click and prints the chosen action. Issue 2: as a stub Ferry's "Accept?" question and its
    // "received" note never showed on Linux. notify-send rather than a D-Bus crate: no new dependency, and libnotify is on
    // practically every desktop.

    /// The notifications on screen, by tag, with the id the daemon gave them (to close or replace them).
    static SHOWN: parking_lot::Mutex<Vec<(String, u32)>> = parking_lot::Mutex::new(Vec::new());

    pub fn available() -> bool { crate::ops::which("notify-send").is_some() }

    pub fn show(_app_id: &str, toast: &Toast<'_>, on_activate: impl Fn(String) + Send + Sync + 'static) -> anyhow::Result<()> {
        let mut cmd = Command::new("notify-send");
        cmd.args(["--app-name=rustyfiles", "--icon=rustyfiles", "--print-id"]);
        // (one that asks stays until answered, as the Windows toast with scenario "reminder" does)
        cmd.arg(if toast.stays { "--expire-time=0" } else { "--expire-time=8000" });
        if let Some(id) = id_of(toast.tag) {
            cmd.arg(format!("--replace-id={id}"));
        }
        let mut arguments = Vec::new();
        if !toast.launch.is_empty() {
            // ("default" is the click on the notification itself)
            cmd.arg("--action=default=Open");
            arguments.push(("default".to_string(), toast.launch.to_string()));
        }
        for (i, b) in toast.buttons.iter().enumerate() {
            cmd.arg(format!("--action=b{i}={}", b.label));
            arguments.push((format!("b{i}"), b.argument.clone()));
        }
        cmd.arg(toast.title).arg(toast.lines.join("\n"));
        let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let out = child.stdout.take().ok_or_else(|| anyhow::anyhow!("notify-send: no output"))?;
        let tag = toast.tag.to_string();
        std::thread::spawn(move || {
            let mut lines = BufReader::new(out).lines();
            // first the id, then (after a click) the action's name
            if let Some(Ok(id)) = lines.next()
                && let Ok(id) = id.trim().parse::<u32>()
            {
                let mut shown = SHOWN.lock();
                shown.retain(|(t, _)| *t != tag);
                shown.push((tag.clone(), id));
            }
            let chosen = lines.next().and_then(Result::ok);
            let _ = child.wait();
            SHOWN.lock().retain(|(t, _)| *t != tag);
            if let Some(argument) = chosen.and_then(|c| arguments.into_iter().find(|(n, _)| *n == c.trim()).map(|(_, a)| a)) {
                on_activate(argument);
            }
        });
        Ok(())
    }

    fn id_of(tag: &str) -> Option<u32> { SHOWN.lock().iter().find(|(t, _)| t == tag).map(|(_, id)| *id) }

    /// Takes the notification away (the question was answered in the window, or the other side stopped waiting).
    pub fn remove(_app_id: &str, tag: &str) {
        let Some(id) = id_of(tag) else { return };
        let _ = Command::new("gdbus")
            .args([
                "call", "--session", "--dest", "org.freedesktop.Notifications", "--object-path", "/org/freedesktop/Notifications",
                "--method", "org.freedesktop.Notifications.CloseNotification",
            ])
            .arg(id.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

pub mod tree_watch {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    pub struct TreeWatch;
    #[derive(Debug, Clone, Default)]
    pub struct TreeChanges {
        pub paths: Vec<PathBuf>,
        pub rescan: bool,
    }

    pub fn watch_tree(_dir: &Path, _debounce: Duration, _on_change: impl Fn(TreeChanges) + Send + Sync + 'static) -> anyhow::Result<TreeWatch> {
        Ok(TreeWatch)
    }
}

pub mod volume {
    use std::path::{Path, PathBuf};

    #[derive(Debug, Clone, Default)]
    pub struct VolumeInfo {
        pub root: PathBuf,
        pub label: String,
        pub filesystem: String,
        pub serial: u32,
        pub total: u64,
        pub free: u64,
        pub drive_type: String,
    }

    impl VolumeInfo {
        pub fn serial_string(&self) -> String { format!("{:08X}", self.serial) }
    }

    pub fn drive_type_name(_t: u32) -> &'static str { "Fixed" }
    pub fn volume_info(root: &Path) -> anyhow::Result<VolumeInfo> {
        let v = crate::devices::scan().into_iter().filter(|v| v.mount.as_ref().is_some_and(|m| root.starts_with(m))).max_by_key(|v| v.mount.as_ref().map_or(0, |m| m.as_os_str().len()));
        let (free, total) = crate::devices::free_and_total(root).unwrap_or((0, 0));
        let serial = v.as_ref().map_or(0, |v| u32::from_str_radix(&v.uuid.replace('-', "").chars().take(8).collect::<String>(), 16).unwrap_or(0));
        let drive_type = match &v { Some(v) if v.network => "Network", Some(v) if v.removable => "Removable", _ => "Fixed" };
        Ok(VolumeInfo { root: root.to_path_buf(), label: v.as_ref().map(|v| v.label.clone()).unwrap_or_default(), filesystem: v.map(|v| v.fs).unwrap_or_default(), serial, total, free, drive_type: drive_type.into() })
    }
    pub fn set_label(_root: &Path, _label: &str) -> std::io::Result<()> { Ok(()) }
    pub fn bitlocker_state(_letter: char) -> Option<u32> { None }
    pub fn bitlocker_locked(_letter: char) -> bool { false }
    pub fn bitlocker_unlock_prompt(_letter: char) -> std::io::Result<()> { Ok(()) }
    pub fn removable_drives() -> Vec<(char, String)> {
        crate::drives::list_drives().into_iter().filter(|d| d.kind == crate::drives::DriveKind::Removable).map(|d| (d.letter, d.display_name())).collect()
    }
    pub fn eject(drive_letter: char) -> anyhow::Result<()> { crate::devices::eject(drive_letter) }
}

pub mod watch {
    use std::path::Path;
    use std::time::Duration;

    /// Keeps the watch alive (crate::inotify); drop to stop.
    pub struct DirWatch(#[allow(dead_code)] crate::inotify::Watch);
    #[derive(Debug, Clone, Default)]
    pub struct Changes {
        pub names: Vec<String>,
        pub rescan: bool,
    }

    pub fn watch_dir(dir: &Path, debounce: Duration, on_change: impl Fn() + Send + Sync + 'static) -> anyhow::Result<DirWatch> {
        Ok(DirWatch(crate::inotify::watch(dir, debounce, move |_| on_change())?))
    }
    pub fn watch_dir_changes(dir: &Path, debounce: Duration, on_change: impl Fn(Changes) + Send + Sync + 'static) -> anyhow::Result<DirWatch> {
        Ok(DirWatch(crate::inotify::watch(dir, debounce, move |b| on_change(Changes { names: b.names, rescan: b.rescan }))?))
    }
}

pub mod wide {
    use std::ffi::OsStr;
    use std::path::Path;

    pub fn wide<S: AsRef<OsStr>>(s: S) -> Vec<u16> {
        s.as_ref().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect()
    }
    pub fn from_wide(buf: &[u16]) -> String {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }
    pub fn long_path(p: &Path) -> Vec<u16> { wide(p) }
    pub fn shell_name<S: AsRef<OsStr>>(s: S) -> Vec<u16> { wide(s) }
}

pub mod window {
    pub fn set_topmost(_hwnd: isize, _on: bool) -> anyhow::Result<()> { Ok(()) }
    pub fn is_topmost(_hwnd: isize) -> bool { false }
    pub fn app_in_front() -> bool { true }
    pub fn rect(_hwnd: isize) -> Option<([i32; 4], bool)> { None }
    pub fn place(_hwnd: isize, _r: [i32; 4]) {}
    pub fn place_quietly(_hwnd: isize, _r: [i32; 4]) {}
    pub fn other_window_at_cursor(_own: isize) -> bool { false }
    pub fn root_window_at(_own: isize, _x: i32, _y: i32) -> Option<(isize, (i32, i32))> { None }
    pub fn is_minimized(_hwnd: isize) -> bool { false }
    pub fn maximize(_hwnd: isize) {}
    pub fn set_min_size(_hwnd: isize, _size: Option<(u16, u16)>) {}
    pub fn set_app_id(_id: &str) {}
    pub fn set_rounded_no_border(_hwnd: isize) {}
    pub fn set_border_color(_hwnd: isize, _colorref: u32) {}
    pub fn set_dark_mode(_hwnd: isize, _dark: bool) {}
    pub fn set_system_corners(_hwnd: isize) {}
    pub fn set_small_corners(_hwnd: isize) {}
    pub fn set_round_corners(_hwnd: isize) {}
    pub fn set_owner(_hwnd: isize, _owner: isize) {}
    pub fn raise_above_owner(_hwnd: isize) {}
    pub fn owner_chain_topmost(_hwnd: isize) -> bool { false }
    pub fn enable(_hwnd: isize) {}
    pub fn hand_foreground(_owner: isize) {}
    pub fn bring_to_front(_hwnd: isize) {}
    pub fn bring_to_front_quietly(_hwnd: isize) {}
    pub fn is_foreground(_hwnd: isize) -> bool { true }
    pub fn screen_color(_hwnd: isize, _x: i32, _y0: i32, _y1: i32) -> Option<[u8; 3]> { None }
    pub fn describe(_hwnd: isize) -> String { String::new() }
    pub fn owner_of(_hwnd: isize) -> isize { 0 }
    pub fn is_above(_a: isize, _b: isize) -> Option<bool> { None }
    pub fn exists(_hwnd: isize) -> bool { false }
    pub fn foreground() -> isize { 0 }
    pub fn set_cloaked(_hwnd: isize, _cloaked: bool) {}
    pub fn set_click_through(_hwnd: isize) {}
    pub fn rect_of(_hwnd: isize) -> Option<[i32; 4]> { None }
}
