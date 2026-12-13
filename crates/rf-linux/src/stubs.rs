//! Clean no-op / data-only Linux stubs for Windows-specific shell, registry, COM, and Explorer modules.
#![allow(dead_code, unused_variables)]

pub mod activate {
    use std::time::Duration;
    pub const ACTIVATION_WAIT: Duration = Duration::from_millis(600);
    pub fn packaged(_aumid: &str, _args: &str) -> anyhow::Result<()> { Ok(()) }
}

pub mod app_icon {
    use std::path::PathBuf;
    pub fn candidates() -> Vec<PathBuf> { Vec::new() }
    pub fn apply(_wanted: Option<&str>) -> usize { 0 }
}

pub mod apps_direct {}

pub mod appvolume {
    pub fn wheel_lines() -> u32 { 3 }
    pub fn notches_of_lines(lines: f32, lines_per_notch: u32) -> f32 {
        lines / lines_per_notch.max(1) as f32
    }
}

pub mod bench {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
    pub enum AppKind {
        Rustyfiles,
        Explorer,
        Files,
        FilePilot,
        Arke,
        ExplorerPlusPlus,
        DoubleCommander,
        Sigma,
    }
    impl AppKind {
        pub fn name(self) -> &'static str {
            match self {
                AppKind::Rustyfiles => "rustyfiles",
                AppKind::Explorer => "Explorer",
                AppKind::Files => "Files",
                AppKind::FilePilot => "File Pilot",
                AppKind::Arke => "Arke",
                AppKind::ExplorerPlusPlus => "Explorer++",
                AppKind::DoubleCommander => "Double Commander",
                AppKind::Sigma => "Sigma",
            }
        }
        pub fn titles_its_folder(self) -> bool { true }
        pub fn opens_a_folder(self) -> bool { !matches!(self, AppKind::Sigma) }
    }

    #[derive(Debug, Clone)]
    pub struct App {
        pub kind: AppKind,
        pub exe: PathBuf,
        pub env: Vec<(String, String)>,
    }

    #[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
    pub struct OpenResult {
        pub settled_ms: f64,
        pub window_ms: f64,
        pub cpu_ms: f64,
        pub ram: u64,
        pub peak_ram: u64,
        #[serde(default)]
        pub private: u64,
        #[serde(default)]
        pub private_ws: u64,
        pub shared: bool,
        pub timed_out: bool,
        pub changes: Vec<f64>,
        pub process: String,
        #[serde(default, skip_serializing)]
        pub pid: u32,
    }

    #[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
    pub struct Machine {
        pub cpu: String,
        pub cores: u32,
        pub ram_gb: u32,
        pub windows: String,
        pub disk: String,
    }

    #[derive(Debug, Clone)]
    pub struct Picture {
        pub width: u32,
        pub height: u32,
        pub rgba: Vec<u8>,
        pub png: Vec<u8>,
    }

    #[derive(Debug, Clone, Default)]
    pub struct InProcess {
        pub ms: f64,
        pub cpu_ms: f64,
        pub extra_mb: f64,
    }

    pub fn detect() -> Vec<App> { Vec::new() }
    pub fn machine(_test_dir: &Path) -> Machine {
        Machine {
            cpu: String::new(),
            cores: std::thread::available_parallelism().map_or(4, |n| n.get() as u32),
            ram_gb: 0,
            windows: "Linux".into(),
            disk: String::new(),
        }
    }
    pub fn measure_open(_app: &App, _folder: &Path, _timeout: Duration, _cancel: &AtomicBool) -> anyhow::Result<OpenResult> {
        anyhow::bail!("benchmark not supported on Linux")
    }
    pub fn shell_copy_quiet(sources: &[PathBuf], dest_dir: &Path) -> anyhow::Result<()> {
        crate::fileops::shell_copy(sources, dest_dir, 0)
    }
    pub fn render_card(_svg: &str, _scale: f32, _fonts: &'static [&'static [u8]]) -> anyhow::Result<Picture> {
        anyhow::bail!("not supported")
    }
    pub fn close_test_windows() -> usize { 0 }
    pub fn end_process(_pid: u32, _exe: &Path) -> bool { false }
    pub fn exe_version(_exe: &Path) -> Option<String> { None }
    pub fn measure_in_process<T>(f: impl FnOnce() -> T) -> (T, InProcess) {
        let t0 = std::time::Instant::now();
        let v = f();
        (v, InProcess { ms: t0.elapsed().as_secs_f64() * 1000.0, cpu_ms: 0.0, extra_mb: 0.0 })
    }
}

pub mod cert {
    use std::path::Path;
    #[derive(Debug, Clone, Default)]
    pub struct CertInfo {
        pub subject: String,
        pub issuer: String,
        pub not_before: i64,
        pub not_after: i64,
    }
    pub fn info(_path: &Path) -> Option<CertInfo> { None }
}

pub mod compat {
    use std::path::Path;
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Mode { Win95, Win98, WinXpSp2, WinXpSp3, Vista, VistaSp1, VistaSp2, Win7, Win8 }
    impl Mode {
        pub const ALL: [Mode; 9] = [Mode::Win95, Mode::Win98, Mode::WinXpSp2, Mode::WinXpSp3, Mode::Vista, Mode::VistaSp1, Mode::VistaSp2, Mode::Win7, Mode::Win8];
        pub fn layer(self) -> &'static str { "" }
        pub fn label(self) -> &'static str { "" }
    }
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Color { C256, C16Bit }
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Dpi { Application, System, SystemEnhanced }
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct Compat {
        pub mode: Option<Mode>,
        pub color: Option<Color>,
        pub res_640: bool,
        pub disable_fso: bool,
        pub run_as_admin: bool,
        pub register_restart: bool,
        pub legacy_icc: bool,
        pub dpi: Option<Dpi>,
        pub other: Vec<String>,
    }
    pub fn read(_exe: &Path) -> Compat { Compat::default() }
    pub fn read_all_users(_exe: &Path) -> Compat { Compat::default() }
    pub fn write(_exe: &Path, _c: &Compat) -> anyhow::Result<()> { Ok(()) }
}

pub mod ctxmenu {
    use std::path::{Path, PathBuf};
    pub const MAX_DEFERRED: usize = 4;

    #[derive(Clone)]
    pub struct ShellIcon {
        pub width: u32,
        pub height: u32,
        pub bgra: Vec<u8>,
        pub monochrome: bool,
    }

    #[derive(Clone)]
    pub struct ShellItem {
        pub id: u32,
        pub label: String,
        pub hint: Option<String>,
        pub mnemonic: Option<char>,
        pub verb: String,
        pub icon: Option<ShellIcon>,
        pub enabled: bool,
        pub separator: bool,
        pub children: Vec<ShellItem>,
        pub deferred: Option<u8>,
    }

    #[derive(Clone)]
    pub struct ExtraItem {
        pub id: u32,
        pub label: String,
        pub enabled: bool,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum MenuOutcome {
        Dismissed,
        Rename,
        Invoked(String),
        Custom(u32),
        OpenLocation(PathBuf),
    }

    #[derive(Clone)]
    pub enum ShellTarget {
        Items(Vec<PathBuf>),
        One(PathBuf),
        Background(PathBuf),
    }

    pub fn parse_label(s: &str) -> (String, Option<String>, Option<char>) {
        (s.replace('&', ""), None, None)
    }
    pub fn build(_owner: isize, _target: &ShellTarget, _extended: bool) -> anyhow::Result<(u64, Vec<ShellItem>)> {
        Ok((0, Vec::new()))
    }
    pub fn build_deferring(_owner: isize, _target: &ShellTarget) -> anyhow::Result<(u64, Vec<ShellItem>)> {
        Ok((0, Vec::new()))
    }
    pub fn fill_deferred(_session: u64) -> anyhow::Result<Vec<(u8, Vec<ShellItem>)>> {
        Ok(Vec::new())
    }
    pub fn invoke(_owner: isize, _session: u64, _id: u32, _screen: (i32, i32)) -> anyhow::Result<MenuOutcome> {
        Ok(MenuOutcome::Dismissed)
    }
    pub fn release(_session: u64) {}
    pub fn invoke_verb(_owner: isize, _target: &ShellTarget, _verb: &str, _screen: (i32, i32)) -> anyhow::Result<()> {
        Ok(())
    }
    pub fn show_for_items(_owner: isize, _paths: &[PathBuf], _pt: (i32, i32), _extended: bool, _extras: &[ExtraItem]) -> anyhow::Result<MenuOutcome> {
        Ok(MenuOutcome::Dismissed)
    }
    pub fn show_for_one(_owner: isize, _path: &Path, _pt: (i32, i32), _extended: bool, _extras: &[ExtraItem]) -> anyhow::Result<MenuOutcome> {
        Ok(MenuOutcome::Dismissed)
    }
    pub fn show_for_background(_owner: isize, _dir: &Path, _pt: (i32, i32), _extended: bool, _extras: &[ExtraItem]) -> anyhow::Result<MenuOutcome> {
        Ok(MenuOutcome::Dismissed)
    }
    pub fn show_simple(_owner: isize, _pt: (i32, i32), _extras: &[ExtraItem]) -> Option<u32> {
        None
    }
}

pub mod default_fm {
    use std::path::PathBuf;

    pub const APP_NAME: &str = "rustyfiles";
    pub const CLASSES: &str = "";

    #[derive(Debug, Clone)]
    pub struct OtherHandler {
        pub command: String,
        pub program: Option<PathBuf>,
        pub program_exists: bool,
    }

    // The default file manager on Linux is the program of `inode/directory` in mimeapps.list (xdg-mime), issue 2.
    pub const DESKTOP_ID: &str = "com.rustyfiles.linux.desktop";

    fn query() -> Option<String> {
        let out = std::process::Command::new("xdg-mime").args(["query", "default", "inode/directory"]).output().ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }
    pub fn is_enabled(_classes: &str) -> bool { query().is_some_and(|d| d == DESKTOP_ID) }

    fn installed_entry() -> bool {
        let mut roots = vec![dirs::data_dir().unwrap_or_default()];
        let sys = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
        roots.extend(sys.split(':').map(PathBuf::from));
        roots.iter().any(|d| d.join("applications").join(DESKTOP_ID).is_file())
    }

    /// The desktop entry, written for this user when no package installed one (a build run from its folder).
    pub fn entry_text(exe: &str) -> String {
        format!(
            "[Desktop Entry]\nType=Application\nName=RustyFiles\nGenericName=File Manager\nExec=\"{exe}\" %U\nIcon=rustyfiles\nTerminal=false\nCategories=System;FileTools;FileManager;Utility;Core;\nMimeType=inode/directory;\nStartupWMClass=com.rustyfiles.linux\n"
        )
    }

    pub fn enable(exe: &str, _classes: &str) -> anyhow::Result<()> {
        if !installed_entry() {
            let dir = dirs::data_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?.join("applications");
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join(DESKTOP_ID), entry_text(exe))?;
        }
        let ok = std::process::Command::new("xdg-mime").args(["default", DESKTOP_ID, "inode/directory"]).status()?.success();
        anyhow::ensure!(ok, "xdg-mime could not set the default file manager");
        Ok(())
    }

    /// mimeapps.list without our `inode/directory` default (another program's line is left alone).
    pub fn without_us(text: &str) -> String {
        text.lines()
            .filter(|l| {
                let l = l.trim();
                !(l.starts_with("inode/directory=") && l.trim_start_matches("inode/directory=").split(';').all(|d| d.is_empty() || d == DESKTOP_ID))
            })
            .map(|l| format!("{l}\n"))
            .collect()
    }

    pub fn disable(_classes: &str) -> anyhow::Result<()> {
        let Some(path) = dirs::config_dir().map(|d| d.join("mimeapps.list")) else { return Ok(()) };
        let Ok(text) = std::fs::read_to_string(&path) else { return Ok(()) };
        let new = without_us(&text);
        if new != text {
            std::fs::write(&path, new)?;
        }
        Ok(())
    }
    pub fn heal(_exe: &str, _classes: &str) -> bool { false }
    pub fn add_archives(_exe: &str, _classes: &str) -> bool { false }
    pub fn forwarded_recently(_arg: &str) -> bool { false }
    pub fn note_forward(_arg: &str) {}
    pub fn other_folder_handler(_classes: &str) -> Option<OtherHandler> { None }
    pub fn take_over_folders(exe: &str, classes: &str) -> anyhow::Result<()> { enable(exe, classes) }
}

pub mod desktop {
    pub mod cover {
        pub fn is_cover(_hwnd: isize) -> bool { false }
    }
    pub mod regnotify {
        use std::sync::Arc;
        pub struct RegWatch;
        pub fn watch_keys_with(_keys: &[&'static str], _subtree: bool, _on_change: Arc<dyn Fn(&'static str) + Send + Sync>) -> RegWatch {
            RegWatch
        }
    }
    pub mod shared_delete {
        pub const ARG: &str = "--delete-shared-desktop";
        pub fn helper_main(_args: &[String]) -> i32 { 0 }
    }
}

pub mod desktop_colour {
    use std::path::Path;
    pub fn give_back(_dir: &Path) -> bool { false }
}

pub mod dialog_reg {
    pub const CLASSES: &str = "";
    pub const DLL_NAME: &str = "rustyfiles_dialog.so";
    pub fn is_enabled(_classes: &str) -> bool { false }
    pub fn any_ours(_classes: &str) -> bool { false }
    pub fn enable(_dll: &str, _classes: &str) -> anyhow::Result<()> { Ok(()) }
    pub fn disable(_classes: &str) -> anyhow::Result<()> { Ok(()) }
    pub fn point_to(_dll: &str, _classes: &str) -> bool { false }
    pub fn drop_dangling(_classes: &str) -> bool { false }
    pub fn registered_paths(_classes: &str) -> Vec<String> { Vec::new() }
}

pub mod dnd {
    use std::path::{Path, PathBuf};
    use crate::fileops::Transfer;
    pub fn default_transfer(sources: &[PathBuf], dest_dir: &Path, ctrl: bool, shift: bool) -> Transfer {
        if ctrl && !shift {
            return Transfer::Copy;
        }
        if shift && !ctrl {
            return Transfer::Move;
        }
        use std::os::unix::fs::MetadataExt;
        let same_dev = sources.first().and_then(|s| std::fs::metadata(s).ok()).zip(std::fs::metadata(dest_dir).ok())
            .is_some_and(|(a, b)| a.dev() == b.dev());
        if same_dev { Transfer::Move } else { Transfer::Copy }
    }
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct DropEffect(pub u32);
    pub fn drag_asked() {}
    pub fn our_drag_running() -> bool { false }
    pub fn drag_out(_owner: isize, _ui_thread: u32, _paths: &[PathBuf]) -> anyhow::Result<DropEffect> { Ok(DropEffect(0)) }
    pub fn drag_out_copy_only(_owner: isize, _ui_thread: u32, _paths: &[PathBuf]) -> anyhow::Result<DropEffect> { Ok(DropEffect(0)) }
    pub fn is_invalid_drop(sources: &[PathBuf], dest: &Path) -> bool {
        if sources.is_empty() {
            return true;
        }
        sources.iter().any(|s| dest == s || dest.starts_with(s) || s.parent() == Some(dest))
    }
    pub fn is_invalid_drop_as(sources: &[PathBuf], dest: &Path, kind: Transfer) -> bool {
        if sources.is_empty() {
            return true;
        }
        if sources.iter().any(|s| dest == s || dest.starts_with(s)) {
            return true;
        }
        kind == Transfer::Move && sources.iter().all(|s| s.parent() == Some(dest))
    }
    pub fn set_plain_drag(_mode: u8) {}
    pub fn sweep_drag_images() {}
}

pub mod dock {
    pub fn foreground_root() -> isize { 0 }

    pub mod island {
        use super::layout::Rect;
        pub fn make_island(_hwnd: isize) -> anyhow::Result<()> { Ok(()) }
        pub fn make_popup(_hwnd: isize) -> anyhow::Result<()> { Ok(()) }
        pub fn place(_hwnd: isize, _r: Rect) -> bool { false }
        pub fn raise(_hwnd: isize) {}
        pub fn is_above(_above: isize, _below: isize) -> bool { false }
        pub fn set_visible(_hwnd: isize, _visible: bool) {}
        pub fn rect(_hwnd: isize) -> Option<Rect> { None }
    }

    pub mod startlist {
        use std::cmp::Ordering;
        pub fn compare(a: &str, b: &str, _turkish: bool) -> Ordering {
            a.to_lowercase().cmp(&b.to_lowercase())
        }

    }

    pub mod thin {
        pub const INTENT_SLACK: f32 = 5.0;
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct Intent;
        impl Intent {
            pub fn inside(&mut self, _now: u64, _x: i32, _y: i32, _slack: i32) -> bool { false }
            pub fn outside(&mut self) {}
        }
    }

    pub mod layout {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
        #[serde(rename_all = "lowercase")]
        pub enum DockEdge { #[default] Bottom, Top, Left, Right }
        #[derive(Debug, Clone, Copy, Default)]
        pub struct Rect { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }
        impl Rect {
            pub fn contains(&self, x: i32, y: i32) -> bool {
                x >= self.left && x < self.right && y >= self.top && y < self.bottom
            }
        }
        pub fn set_radius(_r: f32) {}
    }
    pub mod magnify {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
        #[serde(rename_all = "lowercase")]
        pub enum Strength { Off, Subtle, #[default] Full }
    }
    pub mod monitors {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
        #[serde(rename_all = "lowercase")]
        pub enum AppsWhere { #[default] Everywhere, WindowMonitor }
        pub fn monitor_of_window(_hwnd: isize) -> Option<isize> { None }
    }
    pub mod panel {
        use super::layout::Rect;
        pub fn any_button_down() -> bool { false }
        pub fn cursor() -> Option<(i32, i32)> { None }
        pub fn menu_orphaned(_outside: bool, _front_is_ours: bool, _ms: u64) -> bool { false }
        pub fn show_at(_hwnd: isize, _r: Rect) -> bool { false }
        pub fn hide(_hwnd: isize) {}
    }
    pub mod preview {
        pub fn set_size(_scale: f32) {}
    }
    pub mod spring {
        pub fn curve_with(t: f32, _bounce: f32) -> f32 {
            let x = t.clamp(0.0, 1.0);
            1.0 - (1.0 - x).powi(3)
        }
    }
    pub mod startrecent {
        use std::path::PathBuf;
        pub fn recent_dir() -> Option<PathBuf> { None }
        pub fn recent_tracking_on() -> bool { false }
    }
    pub mod startuser {
        pub fn current_sid() -> Option<String> { None }
    }
    pub mod status_order {
        pub const DEFAULT: &[&str] = &[];
    }
}

pub mod engine_guard {
    pub fn shell_present() -> bool { true }
    pub fn not_run_without_shell(_name: &str) -> bool { false }
}

pub mod ethernet {}

pub mod everything {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    pub fn available() -> bool { false }
    pub fn folder_sizes(_dirs: &[PathBuf]) -> HashMap<PathBuf, u64> { HashMap::new() }
    pub fn forget(_parent: &Path) {}
}

pub mod explorer_catch {
    use std::path::PathBuf;
    use std::time::Duration;

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Caught {
        pub folder: PathBuf,
        pub selected: Option<PathBuf>,
    }

    pub fn set(_on: bool, _cb: impl Fn(Caught) + Send + 'static) {}
    pub fn quiet_for(_d: Duration) {}
    pub fn args_for(_c: &Caught) -> Vec<String> { Vec::new() }
}

pub mod extpin {}

pub mod folder_custom {
    use std::path::Path;
    #[derive(Debug, Clone, Default)]
    pub struct FolderIcon {
        pub file: String,
        pub index: i32,
        pub localized: bool,
    }
    pub fn expand_env(s: &str) -> String { s.to_string() }
    pub fn folder_icon(_dir: &Path) -> Option<(String, i32)> { None }
    pub fn folder_icon_info(_dir: &Path) -> Option<FolderIcon> { None }
    pub fn pick_icon(_owner: isize, _file: &str, _index: i32) -> Option<(String, i32)> { None }
    pub fn set_folder_icon(_dir: &Path, _icon: Option<(&str, i32)>) -> anyhow::Result<()> { Ok(()) }
}

pub mod ftp {
    use std::path::Path;
    pub fn is_ftp(p: &Path) -> bool {
        let s = p.to_string_lossy().to_ascii_lowercase();
        s.starts_with("ftp://") || s.starts_with("ftps://")
    }
    pub fn is_remote(p: &Path) -> bool {
        is_ftp(p) || crate::sftp::is_sftp(p)
    }
    pub fn list(_url: &str) -> anyhow::Result<Vec<rf_core::Entry>> { anyhow::bail!("FTP not enabled yet") }
    pub fn download(_url: &str, _dest: &Path) -> anyhow::Result<()> { anyhow::bail!("FTP not enabled yet") }
    pub fn download_into(_url: &str, _is_dir: bool, _dest_dir: &Path) -> std::io::Result<std::path::PathBuf> {
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "FTP not enabled yet"))
    }
    pub fn upload(_src: &Path, _url: &str) -> anyhow::Result<()> { anyhow::bail!("FTP not enabled yet") }
    pub fn upload_tree(_src: &Path, _url: &str) -> anyhow::Result<()> { anyhow::bail!("FTP not enabled yet") }
    pub fn delete(_url: &str, _is_dir: bool) -> anyhow::Result<()> { anyhow::bail!("FTP not enabled yet") }
    pub fn make_dir(_url: &str, _name: &str) -> anyhow::Result<()> { anyhow::bail!("FTP not enabled yet") }
    pub fn rename(_url: &str, _new_name: &str) -> anyhow::Result<()> { anyhow::bail!("FTP not enabled yet") }
    pub fn wininet_message(e: &anyhow::Error) -> String { e.to_string() }
}

pub mod glass {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub enum CaptureMode { #[default] Off, Affinity, Legacy }
    #[derive(Debug, Clone, PartialEq, Eq, Default)]
    pub enum GlassState { #[default] Off, Starting, Running, Failed(String) }
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct LookParams {
        pub frost: f32,
        pub tint: f32,
        pub refraction: f32,
        pub saturation: f32,
    }
    impl LookParams {
        pub const DEFAULT: Self = Self { frost: 0.0, tint: 0.0, refraction: 0.0, saturation: 1.0 };
    }
    pub fn capture_mode() -> CaptureMode { CaptureMode::Off }
    pub fn state(_hwnd: isize) -> GlassState { GlassState::Off }
    pub fn attach(_hwnd: isize, _dark: bool) -> bool { false }
    pub fn detach(_hwnd: isize) {}
    pub fn set_dark(_hwnd: isize, _dark: bool) {}
    pub fn set_look(_look: LookParams) {}
    pub fn set_freezable(_hwnd: isize, _on: bool) {}
    pub fn set_freeze_when_behind(_on: bool) {}
    pub fn pointer_over(_hwnd: isize) {}
}

pub mod hotkey {
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum HotkeyError {
        Invalid,
        Taken,
    }
    impl std::fmt::Display for HotkeyError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "{self:?}")
        }
    }
    impl std::error::Error for HotkeyError {}
    pub fn set_handler(_f: impl Fn() + Send + 'static) {}
    pub fn set(_keys: Option<&str>) -> Result<(), HotkeyError> { Ok(()) }
}

pub mod indexer {
    use std::path::{Path, PathBuf};
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum State { Building, Ready, Failed }
    pub fn start(_roots: Vec<PathBuf>, _dir: PathBuf) {}
    pub fn stop() {}
    pub fn status() -> Vec<(PathBuf, State, usize, usize)> { Vec::new() }
    pub fn local_roots(_hard_drives: bool) -> Vec<PathBuf> { Vec::new() }
    pub fn network_roots() -> Vec<PathBuf> { Vec::new() }
    pub fn roots_for_letters(_letters: &[String]) -> Vec<PathBuf> { Vec::new() }
    pub fn running() -> bool { false }
    pub fn search(_query: &str, _under: &Path, _include_hidden: bool, _max: usize) -> Option<Vec<PathBuf>> { None }
    pub fn search_ranked(_query: &str, _under: &Path, _include_hidden: bool, _max: usize, _rank: &(dyn Fn(&str) -> Option<i32> + Sync)) -> Option<Vec<(i32, PathBuf)>> { None }
    pub fn release_drive(_letter: char) -> usize { 0 }
}

pub mod inputlang {
    pub const SETTINGS_ARG: &str = "--ime-settings";
    pub fn settings_helper_main(_args: &[String]) -> i32 { 0 }
}

pub mod internet_shortcut {
    use std::path::Path;
    #[derive(Debug, Clone, Default)]
    pub struct InternetShortcut {
        pub url: String,
    }
    pub fn read(path: &Path) -> Result<InternetShortcut, String> {
        let txt = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        for line in txt.lines() {
            if let Some(u) = line.trim().strip_prefix("URL=") {
                return Ok(InternetShortcut { url: u.trim().to_string() });
            }
        }
        Ok(InternetShortcut::default())
    }
    pub fn save(path: &Path, _shortcut: &InternetShortcut, url: &str) -> Result<InternetShortcut, String> {
        std::fs::write(path, format!("[InternetShortcut]\nURL={url}\n")).map_err(|e| e.to_string())?;
        Ok(InternetShortcut { url: url.to_string() })
    }
}

pub mod journal {}

pub mod jumplist {
    use std::path::{Path, PathBuf};
    pub const NEW_WINDOW_ARG: &str = "--new-window";
    pub type Category = (String, Vec<(String, PathBuf)>);
    pub fn set(_exe: &Path, _tasks: &[(&str, &str)], _categories: &[Category]) -> anyhow::Result<()> { Ok(()) }
}

pub mod jumplists {}

pub mod keys {
    pub fn shift_down() -> bool { false }
    pub fn ctrl_down() -> bool { false }
    pub fn alt_down() -> bool { false }
    pub fn left_button_down() -> bool { false }
    pub fn shifted_char(_vk: u16) -> Option<String> { None }
}

pub mod libraries {
    use std::path::PathBuf;
    #[derive(Debug, Clone)]
    pub struct Library {
        pub file: PathBuf,
        pub name: String,
        pub folders: Vec<PathBuf>,
        pub default_save: Option<PathBuf>,
    }
    pub fn list() -> Vec<Library> { Vec::new() }
    pub fn load(_path: &std::path::Path) -> Option<Library> { None }
}

pub mod localized {
    use std::path::{Path, PathBuf};
    pub fn expand_env(s: &str) -> String { s.to_string() }
    pub fn is_network(p: &Path) -> bool { crate::drives::is_network_path(p) }
    pub fn is_known(_p: &Path) -> bool { false }
    pub fn folder_label(_p: &Path, _attrs: Option<u32>) -> Option<std::sync::Arc<str>> { None }
    pub fn label_if_known(_p: &Path) -> Option<std::sync::Arc<str>> { None }
    pub fn warm<I: IntoIterator<Item = PathBuf>>(_dirs: I) -> usize { 0 }
}

pub mod lockers {
    use std::path::PathBuf;
    pub const MAX_FILES: usize = 2000;
    #[derive(Debug, Clone)]
    pub struct Locker {
        pub pid: u32,
        pub name: String,
    }

    /// Validate a `u32` PID before passing it to `libc::kill`.
    /// Rejects 0 (own process group), 1 (init), our own PID, and any value
    /// above `i32::MAX` (which would wrap negative and signal a process group).
    fn target_pid(pid: u32) -> Option<libc::pid_t> {
        if pid <= 1 || pid == std::process::id() {
            return None;
        }
        let raw = libc::pid_t::try_from(pid).ok()?;
        (raw > 1).then_some(raw)
    }

    pub fn who_holds(_paths: &[PathBuf]) -> anyhow::Result<Vec<Locker>> { Ok(Vec::new()) }
    pub fn working_in(_dirs: &[PathBuf]) -> Vec<Locker> { Vec::new() }
    pub fn can_close(l: &Locker) -> bool { target_pid(l.pid).is_some() }
    pub fn ask_to_close(pid: u32) -> usize {
        let Some(raw) = target_pid(pid) else { return 0; };
        if unsafe { libc::kill(raw, libc::SIGTERM) } == 0 { 1 } else { 0 }
    }
    pub fn end(pid: u32) -> anyhow::Result<()> {
        let Some(raw) = target_pid(pid) else {
            anyhow::bail!("refusing to terminate invalid or protected pid {pid}");
        };
        if unsafe { libc::kill(raw, libc::SIGKILL) } != 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() != Some(libc::ESRCH) {
                return Err(err.into());
            }
        }
        Ok(())
    }
    pub fn running(pid: u32) -> bool {
        let Some(raw) = target_pid(pid) else { return false; };
        if unsafe { libc::kill(raw, 0) } == 0 {
            true
        } else {
            std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
        }
    }
}

pub mod menu_theme {
    pub fn set_wanted(_dark: Option<bool>) {}
}

pub mod mft {}

pub mod nameindex {
    use std::path::PathBuf;
    pub fn default_excluded_names() -> &'static [&'static str] {
        &[".git", "node_modules", "target", ".cache", "__pycache__"]
    }
    pub fn set_excluded(_dirs: &[PathBuf]) {}
}

pub mod neighbours {
    pub const ARG: &str = "--open-with-folder";
    pub fn helper_main() -> i32 { 0 }
    pub fn opens_in_packaged_app(_p: &std::path::Path) -> bool { false }
    pub fn sort_property(_k: rf_core::sort::SortKey) -> &'static str { "" }
    pub fn launch(_file: &std::path::Path, _prop: &str, _all: bool) -> anyhow::Result<()> { Ok(()) }
}

pub mod netprobe {}

pub mod network {
    use std::path::{Path, PathBuf};
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum LinkType { Wifi, Ethernet, Other }
    #[derive(Debug, Clone)]
    pub struct Share {
        pub name: String,
        pub remark: String,
    }
    pub fn server_root(_p: &Path) -> Option<String> { None }
    pub fn shares(_server: &str) -> std::io::Result<Vec<Share>> { Ok(Vec::new()) }
    /// The link toward the outside and its rate in Mbit/s, as on Windows: the interface of the default route
    /// (/proc/net/route), Wi-Fi when it has a `wireless` folder in sysfs (its transmit rate from `iw`), else Ethernet's
    /// `speed`. Issue 2: Ferry's speed estimate had no link to start from on Linux.
    pub fn lan_link() -> Option<(LinkType, u32)> {
        let routes = std::fs::read_to_string("/proc/net/route").ok()?;
        let iface = default_route(&routes)?;
        let sys = Path::new("/sys/class/net").join(&iface);
        if sys.join("wireless").exists() {
            let out = std::process::Command::new("iw").args(["dev", &iface, "link"]).output().ok()?;
            return wifi_rate(&String::from_utf8_lossy(&out.stdout)).map(|m| (LinkType::Wifi, m));
        }
        let mbps = std::fs::read_to_string(sys.join("speed")).ok()?.trim().parse::<i64>().ok().filter(|m| *m > 0)?;
        let kind = if sys.join("device").exists() { LinkType::Ethernet } else { LinkType::Other };
        Some((kind, mbps.min(i64::from(u32::MAX)) as u32))
    }
    /// The interface of the first default route (destination 0.0.0.0) in /proc/net/route's text.
    fn default_route(table: &str) -> Option<String> {
        table.lines().skip(1).map(|l| l.split_whitespace().collect::<Vec<_>>()).find(|f| f.len() > 2 && f[1] == "00000000").map(|f| f[0].to_string())
    }
    /// "tx bitrate: 135.0 MBit/s ..." in `iw dev <if> link`'s text, in whole Mbit/s.
    fn wifi_rate(text: &str) -> Option<u32> {
        let rest = text.lines().find_map(|l| l.trim().strip_prefix("tx bitrate:"))?;
        let m = rest.split_whitespace().next()?.parse::<f32>().ok()?;
        (m >= 1.).then_some(m as u32)
    }
    #[cfg(test)]
    #[test]
    fn the_link_is_read_from_the_route_table_and_iw() {
        let table = "Iface\tDestination\tGateway\tFlags\nwlp3s0\t0044A8C0\t00000000\t0001\nwlp3s0\t00000000\t0144A8C0\t0003\n";
        assert_eq!(default_route(table).as_deref(), Some("wlp3s0"));
        assert_eq!(default_route("Iface\tDestination\n"), None);
        assert_eq!(wifi_rate("Connected to x\n\trx bitrate: 150.0 MBit/s\n\ttx bitrate: 135.0 MBit/s MCS 6\n"), Some(135));
        assert_eq!(wifi_rate("Not connected.\n"), None);
    }
    pub fn network_shortcuts() -> Vec<(String, PathBuf)> { Vec::new() }
    pub fn map_drive_dialog(_owner: isize) {}
    pub fn disconnect_drive_dialog(_owner: isize) {}
}

pub mod overlays {
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    pub fn indexes(_dir: &Path, _names: Vec<String>, _cancel: Arc<AtomicBool>) -> Vec<(String, i32)> { Vec::new() }
    pub fn picture(_index: i32, _size: u32) -> Option<crate::thumbs::Bgra> { None }
}

pub mod pkgverbs {
    use std::path::PathBuf;
    #[derive(Debug, Clone)]
    pub struct IconSpec {
        pub path: PathBuf,
        pub index: Option<i32>,
    }
    #[derive(Debug, Clone)]
    pub struct Shown {
        pub id: usize,
        pub title: String,
        pub icon: Option<IconSpec>,
        pub enabled: bool,
        pub sub: Vec<Shown>,
    }
    pub fn for_items(_paths: &[PathBuf], _background: bool) -> Vec<Shown> { Vec::new() }
    pub fn invoke(_id: usize) -> anyhow::Result<()> { Ok(()) }
    pub fn load_icon(_spec: &IconSpec, _size: u32) -> Option<crate::thumbs::Bgra> { None }
}

pub mod press_activate {
    pub fn install(_hwnd: isize) {}
    pub fn press_on_item() {}
}

pub mod preview_host {
    use std::path::Path;
    #[derive(Debug, Clone, Copy, Default)]
    pub struct Colors { pub background: u32, pub text: u32 }
    #[derive(Debug, Clone, Copy, PartialEq, Default)]
    pub struct MediaState {
        pub playing: bool,
        pub position: f64,
        pub duration: f64,
    }
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum MediaEvent { Playing(bool), DoubleClick }
    pub fn handler_for(_path: &Path) -> Option<u32> { None }
    pub fn is_playable(_path: &Path) -> bool { false }
    pub fn mf_decodes(_codec: &str) -> bool { false }
    pub fn begin_show(_hwnd: isize) -> u64 { 0 }
    pub fn show_gen(_epoch: u64, _hwnd: isize, _path: &Path, _rect: [i32; 4], _colors: &Colors) -> bool { false }
    pub fn reposition(_rect: [i32; 4]) {}
    pub fn hide() {}
    pub fn release_paths(_paths: &[std::path::PathBuf], _limit: std::time::Duration) -> bool { true }
    pub fn detach_for_hide() {}
    pub fn detach_from(_hwnd: isize) {}
    pub fn set_media_events(_cb: impl Fn(MediaEvent) + Send + 'static) {}
    pub fn media_play(_hwnd: isize, _path: &Path, _rect: Option<[i32; 4]>) {}
    pub fn media_play_from(_hwnd: isize, _path: &Path, _rect: Option<[i32; 4]>, _from: Option<f64>) {}
    pub fn media_pause() {}
    pub fn media_toggle() -> Option<bool> { None }
    pub fn media_seek(_fraction: f64) {}
    pub fn media_reposition(_rect: [i32; 4]) {}
    pub fn media_state() -> Option<MediaState> { None }
}

pub mod propcols {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;
    use rf_core::propcols::{PropCell, PropKind};

    #[derive(Debug, Clone)]
    pub struct PropInfo {
        pub canonical: String,
        pub display: String,
        pub kind: PropKind,
        pub default_width: u16,
        pub multiple: bool,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Listing { Viewable, Column }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ReadFail { Timeout, Unavailable, OnlineOnly }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum BatchEnd { Finished, Cancelled, Stalled }

    pub trait PropSource: Send + Sync {
        fn read(&self, path: &Path, names: &[Arc<str>]) -> Result<Vec<PropCell>, ReadFail>;
    }

    pub struct SystemSource;
    impl SystemSource {
        pub fn new(_limit: Duration) -> Self { Self }
        pub fn with_flags(_limit: Duration, _flags: i32) -> Self { Self }
    }
    impl PropSource for SystemSource {
        fn read(&self, _path: &Path, _names: &[Arc<str>]) -> Result<Vec<PropCell>, ReadFail> {
            Err(ReadFail::Unavailable)
        }
    }

    #[derive(Debug, Clone)]
    pub struct QueueJob {
        pub path: PathBuf,
        pub size: u64,
        pub modified_ms: i64,
    }

    pub struct Done {
        pub job: QueueJob,
        pub names: Arc<[Arc<str>]>,
        pub result: Result<Vec<PropCell>, ReadFail>,
    }

    pub struct ReadQueue;
    impl ReadQueue {
        pub fn new(_src: Arc<dyn PropSource>, _sink: impl Fn(Done) + Send + Sync + 'static) -> Self { Self }
        pub fn replace(&self, _names: Arc<[Arc<str>]>, _jobs: Vec<QueueJob>) {}
        pub fn clear(&self) {}
        pub fn waiting(&self) -> usize { 0 }
        pub fn paused(&self) -> bool { false }
    }

    pub fn list_properties(_which: Listing) -> Vec<PropInfo> { Vec::new() }
    pub fn describe(names: &[Arc<str>]) -> Vec<Option<PropInfo>> { vec![None; names.len()] }
    pub fn read_batch<T>(
        _src: &dyn PropSource,
        _jobs: impl IntoIterator<Item = (T, PathBuf)>,
        _names: &[Arc<str>],
        _cancel: &AtomicBool,
        _on_result: impl FnMut(T, Result<Vec<PropCell>, ReadFail>),
    ) -> BatchEnd {
        BatchEnd::Finished
    }
}

pub mod props {
    use std::path::Path;
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct Editable {
        pub title: String,
        pub subject: String,
        pub tags: String,
        pub comment: String,
        pub authors: String,
    }
    pub fn media_props(_path: &Path) -> Vec<(&'static str, String)> { Vec::new() }
    pub fn editable(_path: &Path) -> Option<Editable> { None }
    pub fn set_editable(_path: &Path, _old: &Editable, _new: &Editable) -> anyhow::Result<()> { Ok(()) }
}

pub mod recycle_settings {
    pub struct SystemBinSettings;
    impl rf_core::recycle_bin::BinSettingsStore for SystemBinSettings {
        fn read(&self) -> anyhow::Result<rf_core::recycle_bin::BinSettings> {
            Ok(rf_core::recycle_bin::BinSettings {
                volumes: Vec::new(),
                confirm_delete: false,
                confirm_locked: true,
            })
        }
        fn write(&self, _changes: &rf_core::recycle_bin::Changes) -> anyhow::Result<()> {
            Ok(())
        }
    }
}

pub mod removal {
    pub fn start(_on_eject: impl Fn(char, std::sync::mpsc::Sender<()>) + Send + 'static) {}
}

pub mod scrollbars {
    pub fn always_shown() -> bool { false }
}

pub mod security {
    use std::ffi::CStr;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use std::path::Path;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Right { Full, Modify, ReadExecute, List, Read, Write, Special }
    pub const RIGHTS: [Right; 7] = [Right::Full, Right::Modify, Right::ReadExecute, Right::List, Right::Read, Right::Write, Right::Special];
    #[derive(Debug, Clone, Default)]
    pub struct Entry {
        pub name: String,
        pub sid: String,
        pub allow: u32,
        pub deny: u32,
    }
    #[derive(Debug, Clone, Default)]
    pub struct Security {
        pub owner: Option<String>,
        pub group: Option<String>,
        pub uid: u32,
        pub gid: u32,
        pub mode: u32,
        pub entries: Vec<Entry>,
        pub null_dacl: bool,
        pub protected: bool,
    }

    fn user_name(uid: u32) -> String {
        unsafe {
            let pw = libc::getpwuid(uid as libc::uid_t);
            if !pw.is_null() && !(*pw).pw_name.is_null() {
                if let Ok(s) = CStr::from_ptr((*pw).pw_name).to_str() {
                    return format!("{s} ({uid})");
                }
            }
        }
        format!("uid:{uid}")
    }

    fn group_name(gid: u32) -> String {
        unsafe {
            let gr = libc::getgrgid(gid as libc::gid_t);
            if !gr.is_null() && !(*gr).gr_name.is_null() {
                if let Ok(s) = CStr::from_ptr((*gr).gr_name).to_str() {
                    return format!("{s} ({gid})");
                }
            }
        }
        format!("gid:{gid}")
    }

    /// Formats a POSIX mode bitmask as e.g. `rwxr-xr-x (0755)`.
    pub fn format_mode(mode: u32) -> String {
        let bits = mode & 0o7777;
        let mut s = String::with_capacity(9);
        for shift in [6, 3, 0] {
            s.push(if bits & (4 << shift) != 0 { 'r' } else { '-' });
            s.push(if bits & (2 << shift) != 0 { 'w' } else { '-' });
            s.push(if bits & (1 << shift) != 0 { 'x' } else { '-' });
        }
        format!("{s} ({bits:04o})")
    }

    pub fn read(path: &Path) -> anyhow::Result<Security> {
        let m = std::fs::metadata(path)?;
        let uid = m.uid();
        let gid = m.gid();
        let mode = m.mode() & 0o7777;
        Ok(Security {
            owner: Some(user_name(uid)),
            group: Some(group_name(gid)),
            uid,
            gid,
            mode,
            entries: Vec::new(),
            null_dacl: false,
            protected: false,
        })
    }

    pub fn set_mode(path: &Path, mode: u32) -> anyhow::Result<()> {
        let perms = std::fs::Permissions::from_mode(mode & 0o7777);
        std::fs::set_permissions(path, perms)?;
        Ok(())
    }

    pub fn ticks(_mask: u32, _is_dir: bool) -> Vec<Right> { Vec::new() }
}

pub mod sendto {
    use std::path::PathBuf;
    #[derive(Debug, Clone)]
    pub struct Target {
        pub name: String,
        pub path: PathBuf,
    }
    pub fn folder() -> Option<PathBuf> { None }
    pub fn targets() -> Vec<Target> { Vec::new() }
    pub fn send(_owner: isize, _target: &std::path::Path, _paths: &[PathBuf]) -> anyhow::Result<()> { Ok(()) }
    pub fn drop_on(_owner: isize, _target: &std::path::Path, _paths: &[PathBuf]) -> anyhow::Result<()> {
        anyhow::bail!("drop_on not implemented on Linux yet")
    }
}

pub mod settingscat {
    use std::path::Path;
    use std::sync::Arc;
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Launch {
        Page(String),
        Control(String),
        Command(String),
        Shell(String),
    }
    impl Launch {
        pub fn encode(&self) -> String { String::new() }
        pub fn decode(_s: &str) -> Option<Launch> { None }
        pub fn is_classic(&self) -> bool { false }
    }
    #[derive(Debug, Clone)]
    pub struct Entry {
        pub name: String,
        pub place: String,
        pub keywords: String,
        pub launch: Launch,
    }
    pub fn get_or_start(_cache_dir: &Path) -> Option<Arc<Vec<Entry>>> { None }
    pub fn open(_l: &Launch) -> anyhow::Result<()> { Ok(()) }
}

pub mod share {
    use std::path::PathBuf;
    pub struct Prepared;
    pub fn prepare(_paths: &[PathBuf]) -> anyhow::Result<Prepared> {
        anyhow::bail!("Windows share sheet is not available on Linux")
    }
    pub fn show(_hwnd: isize, _items: Prepared, _title: &str) -> anyhow::Result<()> { Ok(()) }
}

pub mod shell_switch {
    use std::path::{Path, PathBuf};
    pub fn is_on(_guard: &Path) -> bool { false }
    pub fn set(_guard: &Path, _on: bool) -> anyhow::Result<()> { Ok(()) }
    pub fn guard_next_to(_exe: &Path) -> Option<PathBuf> { None }
}

pub mod shell_window {
    use std::path::{Path, PathBuf};
    use std::time::Duration;
    pub fn wait_for_select(_dir: &Path, _timeout: Duration) -> Option<PathBuf> { None }
}

pub mod shellfolder {
    use std::path::PathBuf;
    pub const THIS_PC: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
    pub const NETWORK: &str = "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}";
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Place {
        pub parsing: String,
        pub name: String,
        pub fs_path: Option<PathBuf>,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ShellChild {
        pub name: String,
        pub parsing: String,
        pub is_folder: bool,
        pub fs_path: Option<PathBuf>,
        pub size: Option<u64>,
        pub modified_ms: Option<i64>,
        pub created_ms: Option<i64>,
    }
    pub fn is_namespace_name(_s: &str) -> bool { false }
    pub fn browsable(_s: &str) -> Option<Place> { None }
    pub fn display_name(_parsing: &str) -> Option<String> { None }
    pub fn parent(_parsing: &str) -> Option<Place> { None }
    pub fn devices() -> Vec<ShellChild> { Vec::new() }
    pub fn list(_parsing: &str, _cancel: &dyn Fn() -> bool, _on_batch: &mut dyn FnMut(Vec<ShellChild>)) -> anyhow::Result<usize> { Ok(0) }
    pub fn to_lines(_children: &[ShellChild]) -> String { String::new() }
    pub fn from_lines(_s: &str) -> Vec<ShellChild> { Vec::new() }
    pub fn copy_out(_sources: &[String], _dest: &std::path::Path) -> anyhow::Result<bool> { Ok(false) }
    pub fn open(_parsing: &str) -> anyhow::Result<()> { Ok(()) }
    pub fn last_segment(parsing: &str) -> &str { parsing.rsplit('/').next().unwrap_or(parsing) }
}

pub mod shellhost {
    pub mod mode {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum ShellMode { Beside, Shell }
        pub fn detect() -> ShellMode { ShellMode::Beside }
    }
    pub mod ready {
        pub const VAR: &str = "RUSTYFILES_SHELL_READY_EVENT";
    }
    pub use mode::ShellMode;
}

pub mod shortcut {
    use std::path::{Path, PathBuf};
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct ShortcutInfo {
        pub target: PathBuf,
        pub args: String,
        pub working_dir: PathBuf,
        pub icon: String,
        pub icon_index: i32,
    }
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct Details {
        pub target: String,
        pub args: String,
        pub working_dir: String,
        pub comment: String,
        pub show: i32,
        pub hotkey: u16,
        pub icon: String,
        pub icon_index: i32,
        pub run_as_admin: bool,
    }
    pub fn resolve(path: &Path) -> anyhow::Result<ShortcutInfo> {
        let target = std::fs::read_link(path)?;
        Ok(ShortcutInfo { target, ..Default::default() })
    }
    pub fn create(link_path: &Path, target: &Path) -> anyhow::Result<()> {
        std::os::unix::fs::symlink(target, link_path)?;
        Ok(())
    }
    pub fn details(_path: &Path) -> anyhow::Result<Details> { Ok(Details::default()) }
    pub fn save(_path: &Path, _d: &Details) -> anyhow::Result<()> { Ok(()) }
    pub fn hotkey_text(_hotkey: u16) -> String { String::new() }
    pub fn is_access_denied(_err: &anyhow::Error) -> bool { false }
}

pub mod signature {
    use std::path::Path;
    #[derive(Debug, Clone, Default)]
    pub struct Signature {
        pub signer: String,
        pub issuer: String,
        pub digest: String,
        pub timestamp_ms: Option<i64>,
    }
    #[derive(Debug, Clone)]
    pub struct Signatures {
        pub list: Vec<Signature>,
        pub verdict: Result<(), String>,
    }
    impl Default for Signatures {
        fn default() -> Self { Self { list: Vec::new(), verdict: Ok(()) } }
    }
    pub fn read(_path: &Path) -> Option<Signatures> { None }
}

pub mod snip {}

pub mod sound {
    pub fn notify() {}
    pub fn error() {}
}

pub mod startup {}

pub mod statepipe {
    use std::time::Duration;
    pub fn pipe_name() -> String { String::new() }
    pub fn serve(_answer: impl Fn() -> String + Send + 'static) -> bool { false }
    pub fn ask(_wait: Duration) -> Option<String> { None }
}

pub mod stayup {}

pub mod switcher {
    pub mod activate {
        pub trait ActivateOps {}
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Outcome { Done, Gone, Flashed }
        pub struct Win32Ops;
        impl ActivateOps for Win32Ops {}
        pub fn activate(_ops: &mut dyn ActivateOps, _hwnd: isize) -> Outcome { Outcome::Gone }
    }
    pub mod source {
        use std::path::PathBuf;
        pub fn exe_of(_pid: u32) -> Option<PathBuf> { None }
    }
}

pub mod syncroots {
    use std::path::PathBuf;
    #[derive(Debug, Clone)]
    pub struct SyncRoot {
        pub id: String,
        pub name: String,
        pub path: PathBuf,
    }
    pub fn list() -> Vec<SyncRoot> { Vec::new() }
    pub fn pinned_folders() -> Vec<SyncRoot> { Vec::new() }
}

pub mod sysparams {
    pub fn client_area_animation() -> bool { true }
    pub fn snap_to_default_button() -> bool { false }
    pub fn put_pointer_in(_hwnd: isize, _x: i32, _y: i32) -> bool { false }
}

pub mod sysstatus {}
pub mod taskbar_autohide {}
pub mod taskbar_hide {}

pub mod taskbar_progress {
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum State { None, Busy, Normal(f32), Paused(f32), Error(f32) }
    pub fn set(_hwnd: isize, _state: State) {}
}

pub mod tasklist {}
pub mod toasts {}

pub mod tray {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum TrayEvent { Open, NewWindow, Settings, Quit }
    #[derive(Debug, Clone, Default)]
    pub struct Labels {
        pub tooltip: String,
        pub open: String,
        pub new_window: String,
        pub settings: String,
        pub quit: String,
    }
    pub fn set_handler(_f: impl Fn(TrayEvent) + Send + 'static) {}
    pub fn show(_labels: Labels) {}
    pub fn hide() {}
    pub fn notify(title: &str, body: &str) {
        let _ = std::process::Command::new("notify-send").args(["--app-name=RustyFiles", title, body]).spawn();
    }
}

pub mod tray_wire {}
pub mod trayhost {}

pub mod ui_watch {
    pub fn start(_what: &'static str) {}
}

pub mod usn {
    #[derive(Debug, Clone, Copy)]
    pub struct Gap;
}

pub mod vfiles {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicBool;
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Clash { KeepBoth, Skip, Replace }
    #[derive(Debug, Clone, Default)]
    pub struct Progress<'a> {
        pub bytes: (u64, u64),
        pub files: (usize, usize),
        pub current: Option<&'a str>,
    }
    #[derive(Debug, Clone, Default)]
    pub struct Pasted {
        pub arrived: Vec<PathBuf>,
        pub failed: usize,
        pub first_error: Option<String>,
        pub cancelled: bool,
    }
    pub fn clipboard_has() -> bool { false }
    pub fn clipboard_clashes(_dest: &Path) -> anyhow::Result<Vec<String>> { Ok(Vec::new()) }
    pub fn paste_clipboard_with(_dest: &Path, _clash: Clash, _progress: &mut dyn FnMut(Progress), _cancel: &AtomicBool) -> anyhow::Result<Pasted> {
        Ok(Pasted::default())
    }
    pub fn drag_paths(_data: *mut std::ffi::c_void, _fetch: bool) -> Option<Vec<PathBuf>> { None }
    pub fn keep_dropped(paths: Vec<PathBuf>) -> Vec<PathBuf> { paths }
}

pub mod weather {}

pub mod weather_location {
    pub fn windows_permission_cached() -> bool { false }
}

pub mod winkey {}
pub mod workfit {}

pub mod wsearch {
    use std::path::{Path, PathBuf};
    #[derive(Debug, Clone)]
    pub struct Hit {
        pub path: PathBuf,
        pub entry: rf_core::Entry,
    }
    pub fn is_indexed(_root: &Path) -> bool { false }
    pub fn search(
        _root: &Path,
        _query: &str,
        _max: usize,
        _cancel: &dyn Fn() -> bool,
        _on_batch: &mut dyn FnMut(Vec<Hit>),
    ) -> anyhow::Result<u64> {
        Ok(0)
    }
}

pub mod package {
    use std::path::{Path, PathBuf};
    pub fn full_name() -> Option<String> { None }
    pub fn store_update_available() -> anyhow::Result<bool> { Ok(false) }
    pub fn launch_path(exe: &Path) -> PathBuf { exe.to_path_buf() }
    pub fn is_packaged() -> bool { false }
}

pub mod collate {
    use std::cmp::Ordering;
    pub fn compare_chars(a: char, b: char) -> Ordering { a.to_lowercase().cmp(b.to_lowercase()) }
    pub fn compare_strs(a: &str, b: &str) -> Ordering { a.to_lowercase().cmp(&b.to_lowercase()) }
}

pub mod folder_procs {
    use std::path::{Path, PathBuf};
    use std::time::Duration;
    pub fn lies_in(exe: &Path, dir: &Path) -> bool { exe.starts_with(dir) }
    pub fn running_in(_dir: &Path) -> Vec<(u32, PathBuf)> { Vec::new() }
    pub fn end_in(_dir: &Path, _wait: Duration) -> usize { 0 }
}

pub mod holders {
    pub fn own_handles_on(_letter: char) -> Vec<String> { Vec::new() }
    pub fn all_handles_on(_letter: char) -> (Vec<String>, Vec<String>) { (Vec::new(), Vec::new()) }
}

pub mod duplicates {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
    use crate::diskusage::DiskTree;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[repr(u8)]
    pub enum Phase {
        Sizes = 0,
        Starts = 1,
        Whole = 2,
        Done = 3,
    }

    #[derive(Default)]
    pub struct Progress {
        phase: AtomicU8,
        pub files_done: AtomicU64,
        pub files_total: AtomicU64,
        pub bytes_done: AtomicU64,
        pub bytes_total: AtomicU64,
    }
    impl Progress {
        pub fn phase(&self) -> Phase {
            match self.phase.load(Ordering::Relaxed) {
                0 => Phase::Sizes,
                1 => Phase::Starts,
                2 => Phase::Whole,
                _ => Phase::Done,
            }
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Dup {
        pub path: PathBuf,
        pub modified: u64,
        pub links: Vec<PathBuf>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Group {
        pub size: u64,
        pub files: Vec<Dup>,
    }
    impl Group {
        pub fn wasted(&self) -> u64 {
            let plain = self.files.iter().filter(|d| d.links.is_empty()).count() as u64;
            let keep = if plain as usize == self.files.len() { 1 } else { 0 };
            self.size * plain.saturating_sub(keep)
        }
    }

    #[derive(Debug, Default, Clone)]
    pub struct Outcome {
        pub groups: Vec<Group>,
        pub skipped: u32,
        pub cancelled: bool,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Candidate {
        pub path: PathBuf,
        pub size: u64,
    }

    pub struct DupScan {
        progress: Arc<Progress>,
        outcome: Option<Outcome>,
    }
    impl DupScan {
        pub fn start(_tree: Arc<DiskTree>, _under: u32, _min: u64) -> DupScan {
            let progress = Arc::new(Progress::default());
            progress.phase.store(Phase::Done as u8, Ordering::Relaxed);
            DupScan { progress, outcome: Some(Outcome::default()) }
        }
        pub fn progress(&self) -> &Progress { &self.progress }
        pub fn take(&self) -> Option<Outcome> { self.outcome.clone() }
        pub fn cancel(&self) {}
    }

    pub fn unchanged(_path: &Path, _size: u64, _modified: u64) -> bool { false }
    pub fn readers_for(_root: &Path) -> usize { 1 }
}

pub mod convert {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicBool;
    use rf_convert::{PictureFormat, PictureOptions};

    pub struct Outcome {
        pub source: PathBuf,
        pub result: anyhow::Result<PathBuf>,
    }

    pub fn picture(_source: &Path, _format: PictureFormat, _options: &PictureOptions) -> anyhow::Result<PathBuf> {
        anyhow::bail!("picture conversion is not implemented on Linux yet")
    }
    pub fn pictures(
        sources: &[PathBuf],
        _format: PictureFormat,
        _options: &PictureOptions,
        _cancel: &AtomicBool,
        _progress: &(dyn Fn(u32, u32, &str) + Sync),
    ) -> Vec<Outcome> {
        sources.iter().map(|s| Outcome {
            source: s.clone(),
            result: Err(anyhow::anyhow!("picture conversion is not implemented on Linux yet")),
        }).collect()
    }
}

pub mod convert_audio {
    use std::path::{Path, PathBuf};
    use rf_convert::{AudioFormat, AudioOptions};

    pub fn convert_file(
        _source: &Path,
        _format: AudioFormat,
        _options: &AudioOptions,
        _on_dest: &dyn Fn(&Path),
        _progress: &mut dyn FnMut(f32),
        _cancel: &dyn Fn() -> bool,
    ) -> anyhow::Result<Option<PathBuf>> {
        anyhow::bail!("audio conversion is not implemented on Linux yet")
    }
}

pub mod convert_documents {
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;
    use rf_convert::{PictureFormat, PictureOptions};
    use crate::convert::Outcome;

    pub struct PdfMade {
        pub path: PathBuf,
        pub skipped: Vec<(PathBuf, String)>,
        pub pages: usize,
    }

    pub struct PagesOutcome {
        pub source: PathBuf,
        pub result: anyhow::Result<Vec<PathBuf>>,
    }

    pub fn pictures_to_pdf(
        _sources: &[PathBuf],
        _options: &PictureOptions,
        _cancel: &AtomicBool,
        _progress: &(dyn Fn(u32, u32, &str) + Sync),
    ) -> anyhow::Result<Option<PdfMade>> {
        anyhow::bail!("document conversion is not implemented on Linux yet")
    }

    pub fn pictures_to_pdfs(
        sources: &[PathBuf],
        _options: &PictureOptions,
        _cancel: &AtomicBool,
        _progress: &(dyn Fn(u32, u32, &str) + Sync),
    ) -> Vec<Outcome> {
        sources.iter().map(|s| Outcome {
            source: s.clone(),
            result: Err(anyhow::anyhow!("document conversion is not implemented on Linux yet")),
        }).collect()
    }

    pub fn pdf_pages(
        sources: &[PathBuf],
        _format: PictureFormat,
        _options: &PictureOptions,
        _dpi: u32,
        _cancel: &AtomicBool,
        _progress: &(dyn Fn(u32, u32, &str) + Sync),
    ) -> Vec<PagesOutcome> {
        sources.iter().map(|s| PagesOutcome {
            source: s.clone(),
            result: Err(anyhow::anyhow!("PDF conversion is not implemented on Linux yet")),
        }).collect()
    }
}

pub mod convert_video {
    pub fn encoders() -> rf_convert::Encoders { rf_convert::Encoders::default() }
    pub fn encoders_cached() -> rf_convert::Encoders { rf_convert::Encoders::default() }
    pub fn default_options() -> rf_convert::VideoOptions { rf_convert::VideoOptions::default() }
}

pub mod thumb_disk {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use crate::thumbs::Bgra;

    #[derive(Clone, Debug, PartialEq, Eq, Hash)]
    pub struct Key;
    pub struct Store;

    pub fn configure(_dir: Option<PathBuf>, _enabled: bool, _limit_mb: u64) {}
    pub fn store() -> Option<Arc<Store>> { None }
    pub fn usage() -> Option<(u64, u64)> { None }
    pub fn clear_async(_dir: Option<PathBuf>) {}
    pub fn key_for(_path: &Path, _px: u32, _fit: u32, _kind: u8) -> Option<(Arc<Store>, Key)> { None }
    pub fn get_safe(_store: &Store, _key: &Key) -> Option<Bgra> { None }
    pub fn put_safe(_store: &Store, _key: &Key, _b: &Bgra) {}
}

pub mod embedded_thumb {
    use std::path::Path;
    use crate::thumbs::Bgra;
    pub fn set_enabled(_on: bool) {}
    pub fn handles(_path: &Path) -> bool { false }
    pub fn thumbnail(_path: &Path, _size: u32) -> Option<Bgra> { None }
}

pub mod tr {
    pub fn set_translator(_f: fn(&'static str) -> &'static str) {}
    pub fn tr(text: &'static str) -> &'static str { text }
}

pub mod wt_profiles {
    use crate::thumbs::Bgra;
    #[derive(Clone)]
    pub struct Profile {
        pub name: String,
        pub id: String,
        pub icon: Option<Bgra>,
    }
    pub fn profiles(_px: u32) -> Vec<Profile> { Vec::new() }
}

pub mod sftp {
    use std::path::Path;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SftpUrl {
        pub host: String,
        pub port: u16,
        pub user: Option<String>,
        pub path: String,
    }

    pub fn is_sftp(p: &Path) -> bool {
        p.to_str().is_some_and(|s| s.len() > 7 && s.as_bytes()[..7].eq_ignore_ascii_case(b"sftp://"))
    }

    impl SftpUrl {
        pub fn parse(_s: &str) -> Option<SftpUrl> { None }
        pub fn user_name(&self) -> String { self.user.clone().unwrap_or_default() }
        pub fn target(&self) -> String { format!("{}@{}:{}", self.user_name(), self.host, self.port) }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Question {
        UnknownKey { target: String, algorithm: String, fingerprint: String },
        Password { target: String, wrong: bool, keys: bool },
    }

    impl Question {
        pub fn encode(&self) -> String { String::new() }
        pub fn decode(_error: &str) -> Option<Question> { None }
    }

    pub fn set_password(_target: &str, _password: String) {}
    pub fn trust(_target: &str, _fingerprint: &str) -> std::io::Result<()> { Ok(()) }
    pub fn list(_url: &str) -> std::io::Result<Vec<rf_core::Entry>> {
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "SFTP is not implemented on Linux yet"))
    }
}
