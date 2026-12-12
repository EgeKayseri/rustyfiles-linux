//! Moving files to the trash on Linux, the freedesktop.org way (issue 2: Linux support).
//!
//! The Windows side has its own bin (`rf_win::recycle` and `rf_win::fastrecycle`, the
//! `$Recycle.Bin` `$R`/`$I` pair); this is the Linux counterpart, written against the
//! freedesktop.org Trash specification (version 1.0): a trashed item is the item itself
//! moved into `<trash>/files/`, next to a small `<trash>/info/<name>.trashinfo` file
//! that says where it came from and when it was deleted.
//!
//! Only the home trash is handled here: `$XDG_DATA_HOME/Trash`, or
//! `~/.local/share/Trash` when that variable is not set. A file on another device has
//! its own trash at that device's top directory (`.Trash/$uid`), which this module
//! does not do yet: such a file is moved across to the home trash instead (a copy
//! followed by a delete), and the limitation is stated in the pull request.
//!
//! The pure parts (escaping, the `.trashinfo` format, collision naming) need no
//! operating system and are tested on any platform. The `Trash` type itself, which
//! moves files around, is Linux-only (`#[cfg(target_os = "linux")]`); `rf-linux`
//! will wire it into the app later, the way `rf_win::recycle::ShellBin` is wired in
//! on Windows. Nothing here is used by the interface yet.

use std::path::{Path, PathBuf};

/// One item in the trash, in the shape of `rf_win::recycle::RecycleItem` so the
/// interface can show it the same way once `rf-linux` wires this in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashItem {
    /// The name inside the trash's `files/` directory.
    pub name: String,
    /// Where the item was deleted from (absolute path, from the `.trashinfo` file).
    pub original_path: PathBuf,
    /// The deletion time as written in the `.trashinfo` file (`YYYY-MM-DDTHH:MM:SS`, local time).
    pub deletion_date: String,
    /// The deletion time, Unix milliseconds; 0 when the `.trashinfo` date cannot be read.
    pub deleted_ms: i64,
    /// The size in bytes (a folder: the files under it added up, best effort).
    pub size: u64,
    /// Where the item sits now: `<trash>/files/<name>`; also the key `restore` uses.
    pub trashed_path: PathBuf,
    pub is_dir: bool,
}

impl TrashItem {
    /// The folder the item was deleted from, as the Recycle Bin page shows it.
    pub fn original_location(&self) -> String {
        self.original_path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The .trashinfo format (pure: no file system)
// ---------------------------------------------------------------------------------------------------------------------

/// The path as it goes into a `.trashinfo` file: every byte that is not an
/// unreserved character is percent-encoded, so a space becomes `%20` and a
/// non-ASCII name becomes its UTF-8 bytes as `%XX`. The `/` separators stay,
/// and `+` is a literal plus, not a space (this is a path, not a form value).
pub fn escape_path(path: &Path) -> String {
    let mut out = String::new();
    for &b in path.as_os_str().as_encoded_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The reverse of [`escape_path`]: `%XX` becomes the byte, anything else is
/// kept as it is, and the bytes are read back as UTF-8 (a broken sequence is
/// replaced, never a panic).
pub fn unescape_path(escaped: &str) -> PathBuf {
    let bytes = escaped.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    PathBuf::from(String::from_utf8_lossy(&out).into_owned())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// The content of a `.trashinfo` file for an item deleted from `original` at
/// `deletion_date` (already in `YYYY-MM-DDTHH:MM:SS` form, see [`deletion_date_now`]).
pub fn format_trashinfo(original: &Path, deletion_date: &str) -> String {
    format!("[Trash Info]\nPath={}\nDeletionDate={deletion_date}\n", escape_path(original))
}

/// Reads a `.trashinfo` file back: the original path and the deletion date.
/// `None` when the text is not a trashinfo file at all (wrong header, no `Path=`
/// line, or a path that unescapes to nothing); a missing `DeletionDate=` line
/// leaves the date empty rather than failing the whole item, so an old or
/// hand-written info file still lists.
pub fn parse_trashinfo(text: &str) -> Option<(PathBuf, String)> {
    let mut lines = text.lines();
    if lines.next()?.trim() != "[Trash Info]" {
        return None;
    }
    let mut path: Option<PathBuf> = None;
    let mut date = String::new();
    for line in lines {
        let line = line.trim();
        if let Some(p) = line.strip_prefix("Path=") {
            let p = unescape_path(p.trim());
            if !p.as_os_str().is_empty() {
                path = Some(p);
            }
        } else if let Some(d) = line.strip_prefix("DeletionDate=") {
            date = d.trim().to_string();
        }
    }
    Some((path?, date))
}

/// The deletion date for a `.trashinfo` file written now: the local time, as
/// the specification asks for (not UTC).
pub fn deletion_date_now() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// Parses a `YYYY-MM-DDTHH:MM:SS` deletion date, local time.
pub fn parse_deletion_date(text: &str) -> Option<chrono::NaiveDateTime> {
    chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S").ok()
}

/// A deletion date as Unix milliseconds (local time), or 0 when it cannot be
/// read — the same "0 when unknown" as `rf_win::recycle::RecycleItem::deleted_ms`.
pub fn deletion_date_to_unix_ms(text: &str) -> i64 {
    use chrono::TimeZone;
    parse_deletion_date(text)
        .and_then(|d| chrono::Local.from_local_datetime(&d).single())
        .map(|d| d.timestamp_millis())
        .unwrap_or(0)
}

/// The name an item gets in the trash's `files/` directory when its own name
/// is taken: `report.txt` becomes `report 1.txt`, then `report 2.txt`, and so
/// on. WHY a space and a number, before the extension: that is what the
/// common implementations do (trash-cli does the same), so a name made here
/// reads sensibly in another file manager's trash, and nothing already in the
/// trash is ever silently overwritten. `exists` is asked, not the disk, so the
/// naming itself is testable without a trash directory.
pub fn unique_name(name: &str, exists: &dyn Fn(&str) -> bool) -> String {
    let mut n = 0u32;
    loop {
        let candidate = numbered_name(name, n);
        if !exists(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// The name itself for `n == 0`, then `report 1.txt`, `report 2.txt`, ...
fn numbered_name(name: &str, n: u32) -> String {
    if n == 0 {
        return name.to_string();
    }
    let path = Path::new(name);
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    format!("{stem} {n}{ext}")
}

// ---------------------------------------------------------------------------------------------------------------------
// The trash directory itself (Linux only: this moves files around)
// ---------------------------------------------------------------------------------------------------------------------

/// The home trash directory for the given environment, per the specification:
/// `$XDG_DATA_HOME/Trash` when that variable is set to an absolute path (a
/// relative one is ignored, as the base directory specification says),
/// otherwise `~/.local/share/Trash`. `None` when neither can be worked out.
/// Kept apart from the environment so it can be tested without touching the
/// process's variables (tests run in parallel threads).
pub fn home_trash_dir_from(xdg_data_home: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    if let Some(xdg) = xdg_data_home {
        if !xdg.is_empty() && xdg.starts_with('/') {
            return Some(PathBuf::from(xdg).join("Trash"));
        }
    }
    home.filter(|h| !h.is_empty()).map(|h| PathBuf::from(h).join(".local/share/Trash"))
}

/// The home trash directory, from the process's own environment.
#[cfg(target_os = "linux")]
pub fn home_trash_dir() -> Option<PathBuf> {
    home_trash_dir_from(std::env::var("XDG_DATA_HOME").ok().as_deref(), std::env::var("HOME").ok().as_deref())
}

/// The home trash: a directory holding `files/` and `info/`.
#[cfg(target_os = "linux")]
#[derive(Debug, Clone)]
pub struct Trash {
    root: PathBuf,
}

#[cfg(target_os = "linux")]
impl Trash {
    /// A trash at an explicit directory (tests use a temporary one, never the
    /// user's real trash).
    pub fn new(root: PathBuf) -> Self {
        Trash { root }
    }

    /// The trash from the environment (`$XDG_DATA_HOME` or `~/.local/share/Trash`).
    /// `None` when no home directory can be worked out.
    pub fn from_env() -> Option<Self> {
        home_trash_dir().map(Trash::new)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn files_dir(&self) -> PathBuf {
        self.root.join("files")
    }

    pub fn info_dir(&self) -> PathBuf {
        self.root.join("info")
    }

    /// Makes `files/` and `info/` when they are not there yet.
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(self.files_dir())?;
        std::fs::create_dir_all(self.info_dir())
    }

    /// Moves `paths` into the trash, one `.trashinfo` file each, and says for
    /// each path where it went (or why it did not go). A path that is already
    /// inside this trash, or the trash directory itself, is refused rather
    /// than trashed into itself. A name already in the trash is never
    /// overwritten: it gets a numbered name (see [`unique_name`]).
    pub fn trash(&self, paths: &[PathBuf]) -> Vec<(PathBuf, std::io::Result<PathBuf>)> {
        let mut out = Vec::with_capacity(paths.len());
        for path in paths {
            out.push((path.clone(), self.trash_one(path)));
        }
        out
    }

    fn trash_one(&self, path: &Path) -> std::io::Result<PathBuf> {
        let original = absolute(path);
        if original == self.root || original.starts_with(self.files_dir()) || original.starts_with(self.info_dir()) {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "path is inside the trash already"));
        }
        self.ensure_dirs()?;
        let name = path.file_name().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "path has no file name"))?.to_string_lossy().into_owned();
        let files = self.files_dir();
        let info = self.info_dir();
        // The specification has the `.trashinfo` created first, with O_EXCL:
        // that both writes the record before the item moves and reserves the
        // name, so two trashes of the same name at once cannot race for it —
        // whoever loses the create takes the next numbered name. A stale file
        // in `files/` with no info file is skipped the same way, never
        // overwritten.
        let text = format_trashinfo(&original, &deletion_date_now());
        let mut n = 0u32;
        let (unique, info_path) = loop {
            let candidate = numbered_name(&name, n);
            n += 1;
            if std::fs::symlink_metadata(files.join(&candidate)).is_ok() {
                continue;
            }
            let info_path = info.join(format!("{candidate}.trashinfo"));
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&info_path) {
                Ok(mut file) => {
                    use std::io::Write;
                    if let Err(e) = file.write_all(text.as_bytes()) {
                        drop(file);
                        let _ = std::fs::remove_file(&info_path);
                        return Err(e);
                    }
                    break (candidate, info_path);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        };
        let dest = files.join(&unique);
        if let Err(e) = move_path(path, &dest) {
            // The record was made but the item did not move: take the record
            // back rather than leaving an info file no listing can explain.
            let _ = std::fs::remove_file(&info_path);
            return Err(e);
        }
        Ok(dest)
    }

    /// Everything in the trash now, newest first. An `info/` file that is
    /// missing or cannot be read, or whose file is gone from `files/`, is
    /// skipped rather than failing the whole listing: a hand-edited or
    /// half-written trash must not hide the rest of it.
    pub fn list(&self) -> std::io::Result<Vec<TrashItem>> {
        let mut items = Vec::new();
        let info_dir = self.info_dir();
        let entries = match std::fs::read_dir(&info_dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(items),
            Err(e) => return Err(e),
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "trashinfo") {
                continue;
            }
            let Some((original, date)) = std::fs::read_to_string(&path).ok().and_then(|t| parse_trashinfo(&t)) else {
                continue;
            };
            let Some(name) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            let trashed = self.files_dir().join(&name);
            let Ok(meta) = std::fs::symlink_metadata(&trashed) else {
                continue;
            };
            items.push(TrashItem {
                name,
                original_path: original,
                deletion_date: date.clone(),
                deleted_ms: deletion_date_to_unix_ms(&date),
                size: dir_size(&trashed, &meta),
                trashed_path: trashed,
                is_dir: meta.is_dir(),
            });
        }
        items.sort_by(|a, b| b.deleted_ms.cmp(&a.deleted_ms).then(a.name.cmp(&b.name)));
        Ok(items)
    }

    /// Moves `items` back to where they came from and removes their
    /// `.trashinfo` files. A destination that is taken already is left alone:
    /// restoring over it would destroy the file that is there now, so that
    /// item comes back as an error and stays in the trash for the user to sort
    /// out. A trashed file that is gone already is an error too.
    pub fn restore(&self, items: &[TrashItem]) -> Vec<(TrashItem, std::io::Result<PathBuf>)> {
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            out.push((item.clone(), self.restore_one(item)));
        }
        out
    }

    fn restore_one(&self, item: &TrashItem) -> std::io::Result<PathBuf> {
        if !item.trashed_path.exists() && std::fs::symlink_metadata(&item.trashed_path).is_err() {
            return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "trashed file is gone"));
        }
        if item.original_path.exists() || std::fs::symlink_metadata(&item.original_path).is_ok() {
            return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "a file is already at the original path"));
        }
        if let Some(parent) = item.original_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        move_path(&item.trashed_path, &item.original_path)?;
        let info_path = self.info_dir().join(format!("{}.trashinfo", item.name));
        let _ = std::fs::remove_file(info_path);
        Ok(item.original_path.clone())
    }

    /// Deletes every item in the trash for good (its file and its `.trashinfo`
    /// file). A failure on one item does not stop the rest; the first error is
    /// reported at the end. An empty or missing trash is not an error.
    pub fn empty(&self) -> std::io::Result<()> {
        let mut first_err: Option<std::io::Error> = None;
        for dir in [self.files_dir(), self.info_dir()] {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                let r = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
                if let Err(e) = r {
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
            }
        }
        match first_err {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    /// Deletes exactly these items for good (their files and their
    /// `.trashinfo` files). The counterpart of `list`, for the "delete for
    /// good" command in the bin's page.
    pub fn delete(&self, items: &[TrashItem]) -> std::io::Result<()> {
        for item in items {
            if item.trashed_path.is_dir() {
                std::fs::remove_dir_all(&item.trashed_path)?;
            } else {
                let _ = std::fs::remove_file(&item.trashed_path);
            }
            let _ = std::fs::remove_file(self.info_dir().join(format!("{}.trashinfo", item.name)));
        }
        Ok(())
    }
}

/// An absolute path without resolving links: a relative path is joined to the
/// working directory, an absolute one is used as it is. `canonicalize` would
/// not do here: it resolves a symlink to its target, and trashing the link
/// would then move the target instead of the link.
#[cfg(target_os = "linux")]
fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join(path)
    }
}

/// Moves a file or a whole folder: a rename where that works, and a copy
/// followed by a delete where the two live on different filesystems (a rename
/// across devices fails with `CrossesDevices`). Only that error takes the copy
/// path: any other failure is reported as it is, so a permission problem is
/// not hidden behind a half-copied tree.
#[cfg(target_os = "linux")]
fn move_path(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
            copy_tree(from, to)?;
            // `symlink_metadata`, not `is_dir`: a link to a folder is removed
            // as a link, never as the folder it points at.
            let is_dir = std::fs::symlink_metadata(from).map(|m| m.is_dir()).unwrap_or(false);
            if is_dir { std::fs::remove_dir_all(from) } else { std::fs::remove_file(from) }
        }
        Err(e) => Err(e),
    }
}

/// Copies a file, or a folder with everything under it, to `to`. A symbolic
/// link is copied as a link, pointing where it pointed: `is_dir` and
/// `fs::copy` follow links, so without this a link trashed across devices
/// would turn into a copy of its target (and a dangling link would fail).
#[cfg(target_os = "linux")]
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    if meta.file_type().is_symlink() {
        std::os::unix::fs::symlink(std::fs::read_link(from)?, to)
    } else if meta.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(from, to).map(|_| ())
    }
}

/// The size of a trashed item: a file's length, a folder's files added up
/// (best effort — a file that cannot be read counts as nothing, not as a
/// failure of the whole listing).
#[cfg(target_os = "linux")]
fn dir_size(path: &Path, meta: &std::fs::Metadata) -> u64 {
    if !meta.is_dir() {
        return meta.len();
    }
    let mut total = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(m) = entry.metadata() else {
                continue;
            };
            if m.is_dir() {
                stack.push(entry.path());
            } else {
                total = total.saturating_add(m.len());
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn a_path_with_spaces_and_non_ascii_round_trips_through_the_trashinfo() {
        let original = PathBuf::from("/home/sijan/My Photos/çiçek & çay.txt");
        let date = "2026-12-11T00:53:36";
        let text = format_trashinfo(&original, date);
        assert_eq!(text, "[Trash Info]\nPath=/home/sijan/My%20Photos/%C3%A7i%C3%A7ek%20%26%20%C3%A7ay.txt\nDeletionDate=2026-12-11T00:53:36\n");
        assert_eq!(parse_trashinfo(&text), Some((original, date.to_string())));
    }

    #[test]
    fn a_percent_in_a_name_is_not_mistaken_for_an_escape() {
        let original = PathBuf::from("/home/sijan/100% sure.txt");
        let text = format_trashinfo(&original, "2026-12-11T00:00:00");
        assert!(text.contains("100%25%20sure.txt"));
        assert_eq!(parse_trashinfo(&text).map(|(p, _)| p), Some(original));
        // a lone % that is not an escape stays a % (no panic, no dropped byte)
        assert_eq!(unescape_path("/home/100% sure"), PathBuf::from("/home/100% sure"));
        assert_eq!(unescape_path("/home/100%zz"), PathBuf::from("/home/100%zz"));
    }

    #[test]
    fn a_trashinfo_file_that_is_not_one_is_not_parsed() {
        assert_eq!(parse_trashinfo(""), None);
        assert_eq!(parse_trashinfo("[Trash Info]\nDeletionDate=2026-12-11T00:00:00\n"), None);
        assert_eq!(parse_trashinfo("[Something Else]\nPath=/home/x\n"), None);
        // a missing date leaves the date empty rather than losing the item
        assert_eq!(
            parse_trashinfo("[Trash Info]\nPath=/home/x/file.txt\n"),
            Some((PathBuf::from("/home/x/file.txt"), String::new()))
        );
        // lines in the other order, and Windows line endings, still parse
        assert_eq!(
            parse_trashinfo("[Trash Info]\r\nDeletionDate=2026-12-11T00:00:00\r\nPath=/home/x/file.txt\r\n"),
            Some((PathBuf::from("/home/x/file.txt"), "2026-12-11T00:00:00".to_string()))
        );
    }

    #[test]
    fn a_taken_name_gets_a_number_before_its_extension() {
        let taken = ["report.txt", "report 1.txt"];
        let exists = |n: &str| taken.contains(&n);
        assert_eq!(unique_name("report.txt", &exists), "report 2.txt");
        assert_eq!(unique_name("fresh.txt", &exists), "fresh.txt");
        // a name without an extension, and a dotfile, keep their shape
        assert_eq!(unique_name("notes", &|n: &str| n == "notes"), "notes 1");
        assert_eq!(unique_name(".bashrc", &|n: &str| n == ".bashrc"), ".bashrc 1");
        assert_eq!(unique_name("archive.tar.gz", &|n: &str| n == "archive.tar.gz"), "archive.tar 1.gz");
    }

    #[test]
    fn a_deletion_date_reads_back_as_unix_milliseconds() {
        assert!(deletion_date_to_unix_ms("2026-12-11T00:53:36") > 0);
        assert_eq!(deletion_date_to_unix_ms("not a date"), 0);
        assert_eq!(deletion_date_to_unix_ms(""), 0);
        // the date written now parses back
        let now = deletion_date_now();
        assert_eq!(now.len(), 19);
        assert!(parse_deletion_date(&now).is_some());
    }
}

#[cfg(all(test, target_os = "linux"))]
mod linux_tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn test_trash(name: &str) -> (Trash, PathBuf) {
        let root = std::env::temp_dir().join(format!("rf-freedesktop-trash-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        (Trash::new(root.join("Trash")), root)
    }

    fn write_file(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn trash_list_restore_and_empty_work_on_a_real_directory() {
        let (trash, root) = test_trash("roundtrip");
        let file = root.join("notes.txt");
        write_file(&file, "hello");
        let dir = root.join("photos");
        write_file(&dir.join("a.jpg"), "fake-jpeg");

        let done = trash.trash(&[file.clone(), dir.clone()]);
        assert_eq!(done.len(), 2);
        assert!(done[0].1.is_ok(), "{}", done[0].1.as_ref().unwrap_err());
        assert!(done[1].1.is_ok());
        assert!(!file.exists() && !dir.exists());
        assert!(trash.files_dir().join("notes.txt").exists());
        assert!(trash.files_dir().join("photos").join("a.jpg").exists());
        assert!(trash.info_dir().join("notes.txt.trashinfo").exists());

        let items = trash.list().unwrap();
        assert_eq!(items.len(), 2);
        let notes = items.iter().find(|i| i.name == "notes.txt").unwrap();
        assert_eq!(notes.original_path, absolute(&file));
        assert_eq!(notes.size, 5);
        assert!(!notes.is_dir);
        assert!(notes.deleted_ms > 0);
        let photos = items.iter().find(|i| i.name == "photos").unwrap();
        assert!(photos.is_dir && photos.size == 9);

        let back = trash.restore(&items);
        assert!(back.iter().all(|(_, r)| r.is_ok()));
        assert!(file.exists() && dir.join("a.jpg").exists());
        assert!(trash.list().unwrap().is_empty());

        // empty() on an empty trash is not an error
        assert!(trash.empty().is_ok());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_second_file_with_the_same_name_gets_a_numbered_name() {
        let (trash, root) = test_trash("collision");
        let a = root.join("a");
        let b = root.join("b");
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        write_file(&a.join("report.txt"), "one");
        write_file(&b.join("report.txt"), "two");
        let done = trash.trash(&[a.join("report.txt"), b.join("report.txt")]);
        assert!(done.iter().all(|(_, r)| r.is_ok()));
        assert!(trash.files_dir().join("report.txt").exists());
        assert!(trash.files_dir().join("report 1.txt").exists());
        assert_eq!(fs::read_to_string(trash.files_dir().join("report 1.txt")).unwrap(), "two");
        let items = trash.list().unwrap();
        assert_eq!(items.len(), 2);
        let second = items.iter().find(|i| i.name == "report 1.txt").unwrap();
        assert_eq!(second.original_path, absolute(&b.join("report.txt")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn restoring_over_an_existing_file_is_refused_and_the_item_stays_trashed() {
        let (trash, root) = test_trash("restore-conflict");
        let file = root.join("keep.txt");
        write_file(&file, "original");
        assert!(trash.trash(&[file.clone()])[0].1.is_ok());
        write_file(&file, "a newer file with the same name");
        let items = trash.list().unwrap();
        let back = trash.restore(&items);
        assert_eq!(back.len(), 1);
        assert!(back[0].1.is_err());
        assert_eq!(back[0].1.as_ref().unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
        // nothing was overwritten, and the trashed item is still there
        assert_eq!(fs::read_to_string(&file).unwrap(), "a newer file with the same name");
        assert!(trash.files_dir().join("keep.txt").exists());
        assert!(trash.info_dir().join("keep.txt.trashinfo").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_missing_or_corrupt_trashinfo_hides_only_that_item() {
        let (trash, root) = test_trash("corrupt");
        trash.ensure_dirs().unwrap();
        write_file(&trash.files_dir().join("good.txt"), "good");
        fs::write(trash.info_dir().join("good.txt.trashinfo"), format_trashinfo(&root.join("good.txt"), "2026-12-11T00:00:00")).unwrap();
        // a file with no info file at all, and one with a corrupt info file
        write_file(&trash.files_dir().join("orphan.txt"), "orphan");
        fs::write(trash.info_dir().join("broken.txt.trashinfo"), "this is not a trashinfo file").unwrap();
        write_file(&trash.files_dir().join("broken.txt"), "broken");
        let items = trash.list().unwrap();
        assert_eq!(items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), vec!["good.txt"]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn empty_removes_everything_and_delete_removes_one_item() {
        let (trash, root) = test_trash("empty");
        let file = root.join("one.txt");
        let other = root.join("two.txt");
        write_file(&file, "1");
        write_file(&other, "2");
        assert!(trash.trash(&[file, other])[0].1.is_ok());
        let items = trash.list().unwrap();
        assert_eq!(items.len(), 2);
        trash.delete(&items[..1]).unwrap();
        assert_eq!(trash.list().unwrap().len(), 1);
        assert!(trash.empty().is_ok());
        assert!(trash.list().unwrap().is_empty());
        assert!(trash.files_dir().read_dir().unwrap().next().is_none());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn copying_across_devices_keeps_a_symlink_a_symlink() {
        let (trash, root) = test_trash("symlink-copy");
        let _ = trash;
        let target = root.join("target.txt");
        write_file(&target, "the real file");
        let link = root.join("link.txt");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let copied = root.join("copied-link.txt");
        copy_tree(&link, &copied).unwrap();
        assert!(fs::symlink_metadata(&copied).unwrap().file_type().is_symlink());
        assert_eq!(fs::read_link(&copied).unwrap(), target);

        // a dangling link copies too, and a link inside a copied folder stays a link
        let dangling = root.join("dangling.txt");
        std::os::unix::fs::symlink(root.join("gone.txt"), &dangling).unwrap();
        let dir = root.join("folder");
        fs::create_dir_all(&dir).unwrap();
        std::os::unix::fs::symlink(&target, dir.join("inside.txt")).unwrap();
        let copied_dir = root.join("folder-copy");
        copy_tree(&dir, &copied_dir).unwrap();
        assert!(fs::symlink_metadata(copied_dir.join("inside.txt")).unwrap().file_type().is_symlink());
        let copied_dangling = root.join("dangling-copy.txt");
        copy_tree(&dangling, &copied_dangling).unwrap();
        assert!(fs::symlink_metadata(&copied_dangling).unwrap().file_type().is_symlink());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_reserved_trashinfo_name_is_never_overwritten() {
        let (trash, root) = test_trash("reserved-name");
        trash.ensure_dirs().unwrap();
        // a stale info file with no file beside it still holds its name
        let stale = trash.info_dir().join("report.txt.trashinfo");
        fs::write(&stale, "someone else's record").unwrap();
        let file = root.join("report.txt");
        write_file(&file, "mine");
        let done = trash.trash(&[file]);
        assert!(done[0].1.is_ok(), "{}", done[0].1.as_ref().unwrap_err());
        assert_eq!(fs::read_to_string(&stale).unwrap(), "someone else's record");
        assert!(trash.files_dir().join("report 1.txt").exists());
        assert!(trash.info_dir().join("report 1.txt.trashinfo").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_home_trash_comes_from_xdg_data_home_or_home() {
        // XDG_DATA_HOME wins when it is absolute
        assert_eq!(
            home_trash_dir_from(Some("/home/sijan/.local/share"), Some("/home/sijan")),
            Some(PathBuf::from("/home/sijan/.local/share/Trash"))
        );
        // a relative XDG_DATA_HOME is ignored, HOME is used instead
        assert_eq!(
            home_trash_dir_from(Some("relative/path"), Some("/home/sijan")),
            Some(PathBuf::from("/home/sijan/.local/share/Trash"))
        );
        assert_eq!(home_trash_dir_from(None, Some("/home/sijan")), Some(PathBuf::from("/home/sijan/.local/share/Trash")));
        assert_eq!(home_trash_dir_from(None, None), None);
        assert_eq!(home_trash_dir_from(Some(""), Some("")), None);
    }
}
