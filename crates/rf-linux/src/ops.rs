//! The file operations behind `fileops`, `fastcopy`, `fastdelete`, `fastrecycle`, `recycle`, `shell`
//! and `clipboard` on Linux (issue 2: Linux support). Plain `std::fs` plus a few syscalls: no shell
//! engine to hand over to, so this is the whole engine. It keeps the Windows contract the app relies
//! on: undo pairs in `tracker.results`, progress through `on_progress` and `bytes`, `Ok(false)` when
//! the user cancelled, conflicts asked in one list through `tracker.ask`.

use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::fastcopy::{Conflict, Resolve};
use crate::fileops::{Tracker, Transfer};

// ---------------------------------------------------------------------------------------------------------------------
// Copy and move
// ---------------------------------------------------------------------------------------------------------------------

/// What the walk found: files (and links) to count, bytes to show.
#[derive(Default)]
struct Totals {
    items: u32,
    bytes: u64,
}

fn measure(p: &Path, t: &mut Totals) {
    let Ok(md) = std::fs::symlink_metadata(p) else { return };
    if md.is_dir() {
        t.items += 1;
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                measure(&e.path(), t);
            }
        }
    } else {
        t.items += 1;
        t.bytes += md.len();
    }
}

struct Run<'a> {
    tracker: &'a Tracker,
    done_items: u32,
    total_items: u32,
    done_bytes: u64,
    total_bytes: u64,
    errors: Vec<String>,
}

impl Run<'_> {
    fn cancelled(&self) -> bool {
        // a paused operation waits here (the Status Center's pause button)
        while self.tracker.paused.load(Ordering::Relaxed) && !self.tracker.cancel.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
        }
        self.tracker.cancel.load(Ordering::Relaxed)
    }
    fn step(&mut self, name: &Path) {
        self.done_items = (self.done_items + 1).min(self.total_items.max(1));
        let label = name.file_name().map(|n| n.to_string_lossy().into_owned());
        (self.tracker.on_progress)(self.done_items, self.total_items.max(1), label);
    }
    fn add_bytes(&mut self, n: u64) {
        self.done_bytes += n;
        self.tracker.bytes.set(self.done_bytes, self.total_bytes);
    }
    fn fail(&mut self, p: &Path, e: &std::io::Error) {
        self.tracker.failures.lock().unwrap().push((e.raw_os_error().unwrap_or(-1), Some(p.to_path_buf())));
        self.errors.push(format!("{}: {e}", p.display()));
    }
}

/// `name (2).ext`, `name (3).ext`… the first one free in `dir`.
fn keep_both_name(dir: &Path, name: &str, is_dir: bool) -> PathBuf {
    let (stem, ext) = if is_dir { (name, "") } else { split_ext(name) };
    for n in 2..100_000 {
        let candidate = if ext.is_empty() { format!("{stem} ({n})") } else { format!("{stem} ({n}).{ext}") };
        let p = dir.join(candidate);
        if std::fs::symlink_metadata(&p).is_err() {
            return p;
        }
    }
    dir.join(name)
}

fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i + 1..]),
        _ => (name, ""),
    }
}

fn exists(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

/// Copies one file's bytes, permissions and times; a link as a link.
fn copy_file(src: &Path, dst: &Path, run: &mut Run) -> std::io::Result<bool> {
    let md = std::fs::symlink_metadata(src)?;
    if md.file_type().is_symlink() {
        let target = std::fs::read_link(src)?;
        if exists(dst) {
            std::fs::remove_file(dst)?;
        }
        std::os::unix::fs::symlink(target, dst)?;
        return Ok(true);
    }
    let mut from = std::fs::File::open(src)?;
    let tmp = dst.with_file_name(format!(".{}.rf-part", dst.file_name().unwrap_or_default().to_string_lossy()));
    let mut to = std::fs::OpenOptions::new().write(true).create(true).truncate(true).open(&tmp)?;
    let mut buf = vec![0u8; 1 << 20];
    let limit = run.tracker.limit.load(Ordering::Relaxed);
    let started = std::time::Instant::now();
    let mut copied: u64 = 0;
    loop {
        if run.cancelled() {
            drop(to);
            let _ = std::fs::remove_file(&tmp);
            return Ok(false);
        }
        let n = from.read(&mut buf)?;
        if n == 0 {
            break;
        }
        to.write_all(&buf[..n])?;
        copied += n as u64;
        run.add_bytes(n as u64);
        // the speed limit from Settings (bytes per second, 0 = none)
        if limit > 0 {
            let should = Duration::from_secs_f64(copied as f64 / limit as f64);
            if let Some(wait) = should.checked_sub(started.elapsed()) {
                std::thread::sleep(wait);
            }
        }
    }
    to.set_permissions(std::fs::Permissions::from_mode(md.mode() & 0o7777))?;
    if let (Ok(a), Ok(m)) = (md.accessed(), md.modified()) {
        let _ = to.set_times(std::fs::FileTimes::new().set_accessed(a).set_modified(m));
    }
    to.sync_all().ok();
    drop(to);
    std::fs::rename(&tmp, dst)?;
    Ok(true)
}

/// Copies `src` (file or folder) to `dst`, merging into a folder that is there. `Ok(false)`: cancelled.
fn copy_tree(src: &Path, dst: &Path, run: &mut Run) -> bool {
    if run.cancelled() {
        return false;
    }
    let md = match std::fs::symlink_metadata(src) {
        Ok(m) => m,
        Err(e) => {
            run.fail(src, &e);
            return true;
        }
    };
    if md.is_dir() {
        if !dst.is_dir() {
            if exists(dst) {
                if let Err(e) = std::fs::remove_file(dst) {
                    run.fail(dst, &e);
                    return true;
                }
            }
            if let Err(e) = std::fs::create_dir(dst) {
                run.fail(dst, &e);
                return true;
            }
        }
        run.step(src);
        let entries: Vec<_> = match std::fs::read_dir(src) {
            Ok(rd) => rd.flatten().map(|e| e.path()).collect(),
            Err(e) => {
                run.fail(src, &e);
                return true;
            }
        };
        for child in entries {
            let Some(name) = child.file_name() else { continue };
            if !copy_tree(&child, &dst.join(name), run) {
                return false;
            }
        }
        let _ = std::fs::set_permissions(dst, std::fs::Permissions::from_mode(md.mode() & 0o7777));
        true
    } else {
        if dst.is_dir() && !md.file_type().is_symlink() {
            if let Err(e) = std::fs::remove_dir_all(dst) {
                run.fail(dst, &e);
                return true;
            }
        }
        match copy_file(src, dst, run) {
            Ok(true) => {
                run.step(src);
                true
            }
            Ok(false) => false,
            Err(e) => {
                run.fail(src, &e);
                true
            }
        }
    }
}

fn remove_any(p: &Path) -> std::io::Result<()> {
    let md = std::fs::symlink_metadata(p)?;
    if md.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) }
}

/// Copy or move `sources` into `dest_dir`. Returns like `fileops::transfer_tracked`.
pub fn transfer(kind: Transfer, sources: &[PathBuf], dest_dir: &Path, tracker: &Tracker) -> anyhow::Result<bool> {
    std::fs::create_dir_all(dest_dir)?;
    // what goes where; a copy into its own folder keeps both without asking (Explorer's "- Copy")
    let mut plan: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut conflicts: Vec<Conflict> = Vec::new();
    for src in sources {
        let Some(name) = src.file_name() else { continue };
        let dst = dest_dir.join(name);
        if dst == *src {
            if kind == Transfer::Move {
                continue;
            }
            let is_dir = src.is_dir();
            plan.push((src.clone(), keep_both_name(dest_dir, &name.to_string_lossy(), is_dir)));
            continue;
        }
        if dest_dir.starts_with(src) {
            anyhow::bail!("cannot put a folder inside itself: {}", src.display());
        }
        if exists(&dst) {
            let (sm, dm) = (std::fs::symlink_metadata(src).ok(), std::fs::symlink_metadata(&dst).ok());
            conflicts.push(Conflict {
                src: src.clone(),
                dst: dst.clone(),
                src_dir: sm.as_ref().is_some_and(|m| m.is_dir()),
                dst_dir: dm.as_ref().is_some_and(|m| m.is_dir()),
                src_size: sm.as_ref().map_or(0, |m| m.len()),
                dst_size: dm.as_ref().map_or(0, |m| m.len()),
                src_time: sm.and_then(|m| m.modified().ok()),
                dst_time: dm.and_then(|m| m.modified().ok()),
            });
        }
        plan.push((src.clone(), dst));
    }
    // the conflicts in one question (no question asked: the existing items are replaced, as the shell would after asking)
    if !conflicts.is_empty() {
        let answers = match &tracker.ask {
            Some(ask) => match ask(&conflicts) {
                Some(a) => a,
                None => return Ok(false),
            },
            None => vec![Resolve::Replace; conflicts.len()],
        };
        for (c, r) in conflicts.iter().zip(answers) {
            let Some(i) = plan.iter().position(|(s, d)| *s == c.src && *d == c.dst) else { continue };
            match r {
                Resolve::Replace => {
                    // a folder over a folder merges; anything else is replaced
                    if c.src_dir != c.dst_dir {
                        if let Err(e) = remove_any(&c.dst) {
                            anyhow::bail!("{}: {e}", c.dst.display());
                        }
                    }
                }
                Resolve::Skip => {
                    plan.remove(i);
                }
                Resolve::KeepBoth => {
                    let name = c.dst.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    plan[i].1 = keep_both_name(dest_dir, &name, c.src_dir);
                }
                Resolve::As(name) => {
                    plan[i].1 = dest_dir.join(name);
                }
            }
        }
    }

    let mut totals = Totals::default();
    for (src, _) in &plan {
        measure(src, &mut totals);
    }
    let mut run = Run { tracker, done_items: 0, total_items: totals.items, done_bytes: 0, total_bytes: totals.bytes, errors: Vec::new() };
    tracker.bytes.set(0, totals.bytes);
    (tracker.on_progress)(0, totals.items.max(1), None);

    for (src, dst) in &plan {
        if run.cancelled() {
            return Ok(false);
        }
        if kind == Transfer::Move {
            // the same file system: a rename, at once (into an existing folder of the same name: merged below)
            if !dst.is_dir() || !src.is_dir() {
                if dst.is_dir() != src.is_dir() || (exists(dst) && !src.is_dir()) {
                    let _ = remove_any(dst);
                }
                match std::fs::rename(src, dst) {
                    Ok(()) => {
                        let mut t = Totals::default();
                        measure(dst, &mut t);
                        run.add_bytes(t.bytes);
                        run.done_items = run.done_items.saturating_add(t.items.saturating_sub(1));
                        run.step(dst);
                        tracker.results.lock().unwrap().push((src.clone(), dst.clone()));
                        continue;
                    }
                    Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {}
                    Err(e) => {
                        run.fail(src, &e);
                        continue;
                    }
                }
            }
        }
        let before = run.errors.len();
        if !copy_tree(src, dst, &mut run) {
            return Ok(false);
        }
        tracker.results.lock().unwrap().push((src.clone(), dst.clone()));
        // a move across file systems removes the source only when all of it arrived
        if kind == Transfer::Move && run.errors.len() == before {
            if let Err(e) = remove_any(src) {
                run.fail(src, &e);
            }
        }
    }
    if !run.errors.is_empty() {
        anyhow::bail!("{} item(s) failed:\n{}", run.errors.len(), run.errors.join("\n"));
    }
    Ok(true)
}

// ---------------------------------------------------------------------------------------------------------------------
// Delete and trash
// ---------------------------------------------------------------------------------------------------------------------

fn delete_tree(p: &Path, run: &mut Run) -> bool {
    if run.cancelled() {
        return false;
    }
    let md = match std::fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                run.fail(p, &e);
            }
            return true;
        }
    };
    if md.is_dir() {
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                if !delete_tree(&e.path(), run) {
                    return false;
                }
            }
        }
        if let Err(e) = std::fs::remove_dir(p) {
            run.fail(p, &e);
        }
    } else if let Err(e) = std::fs::remove_file(p) {
        run.fail(p, &e);
    } else {
        run.add_bytes(md.len());
    }
    run.step(p);
    true
}

pub fn delete_permanent(paths: &[PathBuf], tracker: &Tracker) -> anyhow::Result<bool> {
    let mut totals = Totals::default();
    for p in paths {
        measure(p, &mut totals);
    }
    let mut run = Run { tracker, done_items: 0, total_items: totals.items, done_bytes: 0, total_bytes: totals.bytes, errors: Vec::new() };
    for p in paths {
        if !delete_tree(p, &mut run) {
            return Ok(false);
        }
    }
    if !run.errors.is_empty() {
        anyhow::bail!("{} item(s) could not be deleted:\n{}", run.errors.len(), run.errors.join("\n"));
    }
    Ok(true)
}

fn home_trash() -> anyhow::Result<rf_core::freedesktop_trash::Trash> {
    rf_core::freedesktop_trash::Trash::from_env().ok_or_else(|| anyhow::anyhow!("no home trash folder ($HOME is not set)"))
}

/// Moves `paths` to the home trash; returns those that could not go (for the caller's error).
pub fn trash(paths: &[PathBuf], tracker: &Tracker) -> Vec<(PathBuf, String)> {
    let Ok(bin) = home_trash() else {
        return paths.iter().map(|p| (p.clone(), "no trash folder".to_string())).collect();
    };
    let total = paths.len() as u32;
    let mut left = Vec::new();
    for (i, p) in paths.iter().enumerate() {
        if tracker.cancel.load(Ordering::Relaxed) {
            break;
        }
        for (orig, r) in bin.trash(std::slice::from_ref(p)) {
            match r {
                Ok(made) => tracker.results.lock().unwrap().push((orig, made)),
                Err(e) => left.push((orig, e.to_string())),
            }
        }
        (tracker.on_progress)(i as u32 + 1, total.max(1), p.file_name().map(|n| n.to_string_lossy().into_owned()));
    }
    left
}

pub fn delete_tracked(paths: &[PathBuf], permanent: bool, tracker: &Tracker) -> anyhow::Result<bool> {
    if permanent {
        return delete_permanent(paths, tracker);
    }
    let left = trash(paths, tracker);
    if tracker.cancel.load(Ordering::Relaxed) {
        return Ok(false);
    }
    if !left.is_empty() {
        let lines: Vec<String> = left.iter().map(|(p, e)| format!("{}: {e}", p.display())).collect();
        anyhow::bail!("could not move to the trash:\n{}", lines.join("\n"));
    }
    Ok(true)
}

pub fn trash_list() -> anyhow::Result<Vec<rf_core::freedesktop_trash::TrashItem>> {
    let bin = home_trash()?;
    match bin.list() {
        Ok(l) => Ok(l),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

/// Undo of a trash: each (original, trashed) pair goes back, its `.trashinfo` goes.
pub fn untrash_pairs(pairs: &[(PathBuf, PathBuf)], cancel: &dyn Fn() -> bool) -> (usize, usize, Vec<(PathBuf, PathBuf)>) {
    let Ok(bin) = home_trash() else { return (0, pairs.len(), Vec::new()) };
    let (mut done, mut gone, mut taken) = (0, 0, Vec::new());
    for (orig, trashed) in pairs {
        if cancel() {
            break;
        }
        if !exists(trashed) {
            gone += 1;
            continue;
        }
        let target = if exists(orig) {
            let name = orig.file_name().unwrap_or_default().to_string_lossy().into_owned();
            keep_both_name(orig.parent().unwrap_or(Path::new("/")), &name, trashed.is_dir())
        } else {
            orig.clone()
        };
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let moved = std::fs::rename(trashed, &target).or_else(|_| {
            let t = Tracker::new(Box::new(|_, _, _| {}), Default::default());
            transfer(Transfer::Move, std::slice::from_ref(trashed), target.parent().unwrap_or(Path::new("/")), &t).map(|_| ()).map_err(std::io::Error::other)
        });
        if moved.is_ok() {
            if let Some(name) = trashed.file_name() {
                let _ = std::fs::remove_file(bin.info_dir().join(format!("{}.trashinfo", name.to_string_lossy())));
            }
            done += 1;
            if target != *orig {
                taken.push((orig.clone(), target));
            }
        } else {
            gone += 1;
        }
    }
    (done, gone, taken)
}

pub fn trash_restore_paths(trashed: &[String]) -> anyhow::Result<()> {
    let bin = home_trash()?;
    let items: Vec<_> = trash_list()?.into_iter().filter(|i| trashed.iter().any(|k| Path::new(k) == i.trashed_path)).collect();
    let errs: Vec<String> = bin.restore(&items).into_iter().filter_map(|(i, r)| r.err().map(|e| format!("{}: {e}", i.original_path.display()))).collect();
    if errs.is_empty() { Ok(()) } else { anyhow::bail!(errs.join("\n")) }
}

pub fn trash_delete_paths(trashed: &[String]) -> anyhow::Result<()> {
    let bin = home_trash()?;
    let items: Vec<_> = trash_list()?.into_iter().filter(|i| trashed.iter().any(|k| Path::new(k) == i.trashed_path)).collect();
    bin.delete(&items)?;
    Ok(())
}

pub fn trash_empty() -> anyhow::Result<()> {
    home_trash()?.empty()?;
    Ok(())
}

pub fn in_trash(p: &Path) -> bool {
    home_trash().is_ok_and(|b| p.starts_with(b.root()))
}

// ---------------------------------------------------------------------------------------------------------------------
// Launching
// ---------------------------------------------------------------------------------------------------------------------

/// Starts a program detached from us: its own session, no inherited output, reaped on a thread.
pub fn spawn_detached(mut cmd: Command) -> anyhow::Result<()> {
    use std::os::unix::process::CommandExt;
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = cmd.spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub fn which(program: &str) -> Option<PathBuf> {
    if program.contains('/') {
        return Path::new(program).is_file().then(|| PathBuf::from(program));
    }
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths).map(|d| d.join(program)).find(|p| {
            p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
    })
}

/// Opens with the default program (`xdg-open`, or `gio open` where there is no xdg-utils).
pub fn open(path: &Path) -> anyhow::Result<()> {
    if which("xdg-open").is_some() {
        let mut c = Command::new("xdg-open");
        c.arg(path);
        return spawn_detached(c);
    }
    if which("gio").is_some() {
        let mut c = Command::new("gio");
        c.arg("open").arg(path);
        return spawn_detached(c);
    }
    anyhow::bail!("neither xdg-open nor gio is installed")
}

/// The user's terminal: `$TERMINAL`, `xdg-terminal-exec`, then the common ones.
pub fn terminal() -> Option<String> {
    if let Ok(t) = std::env::var("TERMINAL") {
        if !t.is_empty() && which(t.split_whitespace().next().unwrap_or("")).is_some() {
            return Some(t);
        }
    }
    ["xdg-terminal-exec", "kitty", "foot", "alacritty", "wezterm", "ghostty", "konsole", "gnome-terminal", "xfce4-terminal", "xterm"]
        .into_iter()
        .find(|t| which(t).is_some())
        .map(str::to_string)
}

pub fn open_terminal(dir: &Path) -> anyhow::Result<()> {
    let Some(term) = terminal() else { anyhow::bail!("no terminal found (set $TERMINAL)") };
    let mut words = term.split_whitespace();
    let mut c = Command::new(words.next().unwrap_or("xterm"));
    c.args(words).current_dir(dir);
    spawn_detached(c)
}

/// Runs a program with its arguments (split like a shell would, quotes kept together).
pub fn run_program(program: &Path, args: &str, dir: Option<&Path>) -> anyhow::Result<()> {
    let mut c = Command::new(program);
    c.args(split_args(args));
    if let Some(d) = dir {
        c.current_dir(d);
    } else if let Some(d) = program.parent().filter(|d| d.is_dir()) {
        c.current_dir(d);
    }
    spawn_detached(c)
}

pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut any = false;
    for ch in s.chars() {
        match (quote, ch) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(ch);
                any = true;
            }
            (None, c) if c.is_whitespace() => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------------
// Clipboard (files)
// ---------------------------------------------------------------------------------------------------------------------

/// The files cut or copied in this program. Copied out to the desktop's clipboard too (`wl-copy`, as
/// `text/uri-list` and GNOME's `x-special/gnome-copied-files`) so other file managers can paste them.
pub static FILES: parking_lot::Mutex<Option<(Vec<PathBuf>, Transfer)>> = parking_lot::Mutex::new(None);
pub static SEQUENCE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

pub fn uri_of(p: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut s = String::from("file://");
    for &b in p.as_os_str().as_bytes() {
        // the characters GLib leaves as they are (g_filename_to_uri): the thumbnail cache is keyed by this exact text
        if b.is_ascii_alphanumeric() || b"/-_.~!$&'()*+,;=:@".contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

pub fn path_of_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.trim().strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    Some(rf_core::freedesktop_trash::unescape_path(rest))
}

pub fn set_files(paths: &[PathBuf], kind: Transfer) {
    *FILES.lock() = Some((paths.to_vec(), kind));
    SEQUENCE.fetch_add(1, Ordering::Relaxed);
    if std::env::var_os("WAYLAND_DISPLAY").is_some() && which("wl-copy").is_some() {
        // (wl-copy offers one type per call: text/uri-list is the one other programs ask for)
        let list = paths.iter().map(|p| uri_of(p)).collect::<Vec<_>>().join("\r\n") + "\r\n";
        std::thread::spawn(move || {
            if let Ok(mut child) = Command::new("wl-copy").args(["--type", "text/uri-list"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(list.as_bytes());
                }
                let _ = child.wait();
            }
        });
    }
}

/// Files another program put on the desktop's clipboard (a short `wl-paste`, never waited on for long).
pub fn foreign_files() -> Option<(Vec<PathBuf>, Transfer)> {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() || which("wl-paste").is_none() {
        return None;
    }
    let types = output_with_timeout(Command::new("wl-paste").arg("--list-types"), Duration::from_millis(300))?;
    let (mime, gnome) = if types.lines().any(|l| l == "x-special/gnome-copied-files") {
        ("x-special/gnome-copied-files", true)
    } else if types.lines().any(|l| l == "text/uri-list") {
        ("text/uri-list", false)
    } else {
        return None;
    };
    let body = output_with_timeout(Command::new("wl-paste").args(["--no-newline", "--type", mime]), Duration::from_millis(500))?;
    let mut lines = body.lines();
    let kind = if gnome { if lines.next()? == "cut" { Transfer::Move } else { Transfer::Copy } } else { Transfer::Copy };
    let paths: Vec<PathBuf> = lines.filter(|l| !l.starts_with('#')).filter_map(path_of_uri).collect();
    (!paths.is_empty()).then_some((paths, kind))
}

fn output_with_timeout(cmd: &mut Command, limit: Duration) -> Option<String> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut s = String::new();
    child.stdout.take()?.read_to_string(&mut s).ok()?;
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn tracker() -> Tracker {
        Tracker::new(Box::new(|_, _, _| {}), Arc::new(Default::default()))
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rf-linux-ops-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn copy_into_same_folder_keeps_both() {
        let d = scratch("same");
        std::fs::write(d.join("a.txt"), b"x").unwrap();
        let t = tracker();
        assert!(transfer(Transfer::Copy, &[d.join("a.txt")], &d, &t).unwrap());
        assert_eq!(std::fs::read(d.join("a (2).txt")).unwrap(), b"x");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn copy_and_move_a_tree_with_a_link() {
        let d = scratch("tree");
        std::fs::create_dir_all(d.join("src/inner")).unwrap();
        std::fs::write(d.join("src/inner/f"), b"hello").unwrap();
        std::os::unix::fs::symlink("inner/f", d.join("src/link")).unwrap();
        std::fs::create_dir(d.join("out")).unwrap();
        let t = tracker();
        assert!(transfer(Transfer::Copy, &[d.join("src")], &d.join("out"), &t).unwrap());
        assert_eq!(std::fs::read(d.join("out/src/inner/f")).unwrap(), b"hello");
        assert_eq!(std::fs::read_link(d.join("out/src/link")).unwrap(), PathBuf::from("inner/f"));
        assert_eq!(t.results.lock().unwrap().len(), 1);
        std::fs::create_dir(d.join("moved")).unwrap();
        assert!(transfer(Transfer::Move, &[d.join("src")], &d.join("moved"), &tracker()).unwrap());
        assert!(!d.join("src").exists());
        assert!(d.join("moved/src/inner/f").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn conflicts_are_asked_and_skip_is_kept() {
        let d = scratch("conflict");
        std::fs::create_dir(d.join("out")).unwrap();
        std::fs::write(d.join("a"), b"new").unwrap();
        std::fs::write(d.join("out/a"), b"old").unwrap();
        let mut t = tracker();
        t.ask = Some(Box::new(|c| {
            assert_eq!(c.len(), 1);
            Some(vec![Resolve::Skip])
        }));
        assert!(transfer(Transfer::Copy, &[d.join("a")], &d.join("out"), &t).unwrap());
        assert_eq!(std::fs::read(d.join("out/a")).unwrap(), b"old");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn delete_permanent_removes_a_tree() {
        let d = scratch("del");
        std::fs::create_dir_all(d.join("x/y")).unwrap();
        std::fs::write(d.join("x/y/z"), b"1").unwrap();
        assert!(delete_permanent(&[d.join("x")], &tracker()).unwrap());
        assert!(!d.join("x").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    // run with XDG_DATA_HOME pointing at a scratch folder (it trashes for real): `RF_TRASH_TEST=1`
    #[test]
    fn trash_then_undo_puts_it_back() {
        if std::env::var_os("RF_TRASH_TEST").is_none() {
            return;
        }
        let d = scratch("trash");
        std::fs::write(d.join("gone.txt"), b"bye").unwrap();
        let t = tracker();
        assert!(delete_tracked(&[d.join("gone.txt")], false, &t).unwrap());
        assert!(!d.join("gone.txt").exists());
        let pairs = t.results.lock().unwrap().clone();
        assert_eq!(pairs.len(), 1);
        assert!(trash_list().unwrap().iter().any(|i| i.trashed_path == pairs[0].1));
        let (done, gone, _) = untrash_pairs(&pairs, &|| false);
        assert_eq!((done, gone), (1, 0));
        assert_eq!(std::fs::read(d.join("gone.txt")).unwrap(), b"bye");
        assert!(trash_list().unwrap().iter().all(|i| i.trashed_path != pairs[0].1));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn args_split_like_a_shell() {
        assert_eq!(split_args(r#"-a "b c" 'd' """#), vec!["-a", "b c", "d", ""]);
    }

    #[test]
    fn uris_round_trip() {
        let p = PathBuf::from("/tmp/a b/ç.txt");
        assert_eq!(path_of_uri(&uri_of(&p)).unwrap(), p);
    }
}
