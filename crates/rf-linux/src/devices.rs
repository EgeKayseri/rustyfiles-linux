//! Drives on Linux (issue 2): what the sidebar, This PC and the drive menus show.
//!
//! Read straight from the kernel and udev, no program started and no D-Bus round trip, so the list is
//! there at once and the 3-second poll of `drive_mask` costs a few hundred microseconds:
//! - `/sys/class/block`: every partition (and every whole disk with a file system on it), its size,
//!   whether its disk is removable or spinning;
//! - `/run/udev/data/b<major>:<minor>`: the file system, its label and UUID, the bus, the model;
//! - `/proc/self/mountinfo`: where each one is mounted, and the network and FUSE mounts.
//!
//! The app names drives by a letter (Windows' `C:`); here the root file system is `C` and the rest get
//! `D`, `E`… in a stable order (internal before removable, then by device name), so a hidden drive stays
//! hidden across restarts. A partition that is not mounted is listed at the place udisks2 will mount it
//! (`/run/media/$USER/<label or UUID>`); opening it mounts it there through `udisksctl` (a password
//! prompt from the polkit agent for an internal disk). Eject unmounts, and powers a USB disk off.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::drives::{Drive, DriveKind};

#[derive(Debug, Clone, Default)]
pub struct Volume {
    /// `sda1`, `nvme0n1p2`, `dm-0`; empty for a network mount
    pub dev: String,
    pub disk: String,
    pub mount: Option<PathBuf>,
    pub fs: String,
    pub label: String,
    pub uuid: String,
    pub size: u64,
    pub removable: bool,
    pub rotational: bool,
    pub usb: bool,
    pub model: String,
    pub network: bool,
    pub source: String,
}

impl Volume {
    /// Where it is (or will be, once udisks2 mounts it).
    pub fn root(&self) -> PathBuf {
        if let Some(m) = &self.mount {
            return m.clone();
        }
        let user = std::env::var("USER").unwrap_or_default();
        let name = if !self.label.is_empty() { self.label.clone() } else if !self.uuid.is_empty() { self.uuid.clone() } else { self.dev.clone() };
        PathBuf::from("/run/media").join(user).join(name)
    }
}

/// Mount points of the system itself: shown through the root entry (or Home), not as drives of their own.
const SYSTEM_MOUNTS: &[&str] = &["/boot", "/boot/efi", "/efi", "/home", "/var", "/usr", "/tmp", "/srv", "/opt", "/root", "/nix", "/gnu", "/recovery"];
/// File systems that are not for files (or are only the container of one).
const NOT_FILES: &[&str] = &["swap", "crypto_LUKS", "LVM2_member", "linux_raid_member", "zfs_member", "bcache", "ddf_raid_member", "isw_raid_member", "BitLocker"];
const NETWORK_FS: &[&str] = &["nfs", "nfs4", "cifs", "smb3", "smbfs", "fuse.sshfs", "fuse.rclone", "davfs", "fuse.davfs2", "9p", "virtiofs", "afpfs", "fuse.s3fs"];
/// The EFI system partition and Microsoft's reserved one, by GPT type.
const HIDDEN_PART_TYPES: &[&str] = &["c12a7328-f81f-11d2-ba4b-00a0c93ec93b", "e3c9e316-0b5c-4db8-817d-f92df00215ae", "de94bba4-06d1-4d40-a16a-bfd50179d6ac", "21686148-6449-6e6f-744e-656564454649"];

fn read(p: impl AsRef<Path>) -> String {
    std::fs::read_to_string(p).map(|s| s.trim().to_string()).unwrap_or_default()
}

/// mountinfo escapes space, tab, newline and backslash as `\040` and so on.
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() && b[i + 1..i + 4].iter().all(|c| (b'0'..=b'7').contains(c)) {
            out.push(((b[i + 1] - b'0') << 6) | ((b[i + 2] - b'0') << 3) | (b[i + 3] - b'0'));
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// udev's `\x20` escapes in `ID_FS_LABEL_ENC`.
fn unescape_udev(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() && b[i + 1] == b'x' {
            if let Ok(v) = u8::from_str_radix(&s[i + 2..i + 4], 16) {
                out.push(v);
                i += 4;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub struct Mount {
    pub majmin: String,
    pub point: PathBuf,
    pub fstype: String,
    pub source: String,
}

pub fn parse_mountinfo(text: &str) -> Vec<Mount> {
    text.lines()
        .filter_map(|l| {
            let (left, right) = l.split_once(" - ")?;
            let f: Vec<&str> = left.split(' ').collect();
            let r: Vec<&str> = right.split(' ').collect();
            Some(Mount { majmin: f.get(2)?.to_string(), point: PathBuf::from(unescape(f.get(4)?)), fstype: r.first()?.to_string(), source: unescape(r.get(1).unwrap_or(&"")) })
        })
        .collect()
}

fn udev(majmin: &str) -> HashMap<String, String> {
    read(format!("/run/udev/data/b{majmin}"))
        .lines()
        .filter_map(|l| l.strip_prefix("E:")?.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Every volume there is now (mounted or not), in letter order.
pub fn scan() -> Vec<Volume> {
    let mounts = parse_mountinfo(&read("/proc/self/mountinfo"));
    let mut by_dev: HashMap<String, Vec<&Mount>> = HashMap::new();
    for m in &mounts {
        by_dev.entry(m.majmin.clone()).or_default().push(m);
    }
    let mut out = Vec::new();
    let mut entries: Vec<String> = std::fs::read_dir("/sys/class/block").map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    entries.sort();
    for dev in entries {
        // snaps and AppImages (loop), memory (ram, zram) and floppies are no drives to show
        if ["loop", "ram", "zram", "fd"].iter().any(|p| dev.starts_with(p)) {
            continue;
        }
        let sys = PathBuf::from("/sys/class/block").join(&dev);
        let majmin = read(sys.join("dev"));
        if majmin.is_empty() {
            continue;
        }
        let props = udev(&majmin);
        let fs = props.get("ID_FS_TYPE").cloned().unwrap_or_default();
        let is_part = sys.join("partition").exists();
        // a whole disk counts only when it carries a file system itself (a USB stick without a partition table, a CD)
        if fs.is_empty() || NOT_FILES.contains(&fs.as_str()) {
            continue;
        }
        if props.get("ID_PART_ENTRY_TYPE").is_some_and(|t| HIDDEN_PART_TYPES.contains(&t.to_ascii_lowercase().as_str())) {
            continue;
        }
        // the disk the partition is on (for removable, spinning, the model)
        let disk = if is_part {
            std::fs::canonicalize(&sys).ok().and_then(|p| p.parent().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| dev.clone())
        } else {
            dev.clone()
        };
        let dsys = PathBuf::from("/sys/block").join(&disk);
        let dprops = if disk != dev { udev(&read(dsys.join("dev"))) } else { props.clone() };
        let bus = props.get("ID_BUS").or(dprops.get("ID_BUS")).cloned().unwrap_or_default();
        let mounts_here = by_dev.get(&majmin).cloned().unwrap_or_default();
        // the shortest mount point is the one to show (a bind mount or a btrfs subvolume mounted again is the same drive)
        let mount = mounts_here.iter().map(|m| m.point.clone()).min_by_key(|p| p.as_os_str().len());
        let system_only = !mounts_here.is_empty() && mounts_here.iter().all(|m| m.point != Path::new("/") && SYSTEM_MOUNTS.iter().any(|s| m.point == Path::new(s)));
        if system_only {
            continue;
        }
        let mount = if mounts_here.iter().any(|m| m.point == Path::new("/")) { Some(PathBuf::from("/")) } else { mount };
        let label = props.get("ID_FS_LABEL_ENC").map(|l| unescape_udev(l)).or_else(|| props.get("ID_FS_LABEL").cloned()).unwrap_or_default();
        out.push(Volume {
            dev: dev.clone(),
            disk: disk.clone(),
            mount,
            fs,
            label,
            uuid: props.get("ID_FS_UUID").cloned().unwrap_or_default(),
            size: read(sys.join("size")).parse::<u64>().unwrap_or(0) * 512,
            removable: read(dsys.join("removable")) == "1" || bus == "usb" || dev.starts_with("mmcblk") || dev.starts_with("sr"),
            rotational: read(dsys.join("queue/rotational")) == "1",
            usb: bus == "usb",
            model: dprops.get("ID_MODEL").map(|m| m.replace('_', " ")).unwrap_or_default(),
            network: false,
            source: format!("/dev/{dev}"),
        });
    }
    for m in &mounts {
        if NETWORK_FS.contains(&m.fstype.as_str()) {
            out.push(Volume { mount: Some(m.point.clone()), fs: m.fstype.clone(), network: true, source: m.source.clone(), ..Default::default() });
        }
    }
    // the root first, then fixed, removable, network; stable within each
    out.sort_by_key(|v| (v.mount.as_deref() != Some(Path::new("/")), v.network, v.removable, v.dev.clone(), v.source.clone()));
    out
}

pub fn free_and_total(p: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statvfs(c.as_ptr(), &mut st) } == 0).then(|| (st.f_bavail as u64 * st.f_frsize as u64, st.f_blocks as u64 * st.f_frsize as u64))
}

fn letter_of(i: usize) -> char {
    // C for the root, then D… Z; past Z (very rare) the last letters repeat, which only merges their hide switch
    (b'C' + (i.min(23) as u8)) as char
}

fn human(bytes: u64) -> String {
    let gb = bytes as f64 / 1e9;
    if gb >= 1000.0 { format!("{:.1} TB", gb / 1000.0) } else if gb >= 1.0 { format!("{gb:.0} GB") } else { format!("{:.0} MB", bytes as f64 / 1e6) }
}

/// The volumes as the app's drives, with their letters.
pub fn drives() -> Vec<(Drive, Volume)> {
    scan()
        .into_iter()
        .enumerate()
        .map(|(i, v)| {
            let root = v.root();
            let (free, total) = match &v.mount {
                Some(m) => free_and_total(m).unwrap_or((0, v.size)),
                None => (0, v.size),
            };
            let label = if v.mount.as_deref() == Some(Path::new("/")) {
                // the app names it (rf_app::places::drive_name), in the user's language
                String::new()
            } else if !v.label.is_empty() {
                v.label.clone()
            } else if v.network {
                format!("{} ({})", v.mount.as_ref().and_then(|m| m.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), v.source)
            } else if let Some(name) = v.mount.as_ref().and_then(|m| m.file_name()) {
                name.to_string_lossy().into_owned()
            } else if !v.model.is_empty() {
                format!("{} ({})", v.model, human(v.size))
            } else {
                human(v.size)
            };
            let kind = if v.network {
                DriveKind::Network
            } else if v.dev.starts_with("sr") {
                DriveKind::Optical
            } else if v.removable {
                DriveKind::Removable
            } else {
                DriveKind::Fixed
            };
            let d = Drive { root, letter: letter_of(i), label, kind, total, free, fs: v.fs.clone(), external: v.usb, no_media: false };
            (d, v)
        })
        .collect()
}

/// Cheap fingerprint for the 3-second poll: the letters there are (bits 0..26) and a hash of the mounts and block devices
/// (bits 26..32), so a mount or an unmount is noticed as well as a device coming or going.
pub fn mask() -> u32 {
    use std::hash::{Hash, Hasher};
    static LAST: parking_lot::Mutex<(u64, u32)> = parking_lot::Mutex::new((0, 0));
    let mut h = std::collections::hash_map::DefaultHasher::new();
    read("/proc/self/mountinfo").hash(&mut h);
    if let Ok(rd) = std::fs::read_dir("/sys/class/block") {
        let mut names: Vec<_> = rd.flatten().map(|e| e.file_name()).collect();
        names.sort();
        names.hash(&mut h);
    }
    let fingerprint = h.finish();
    let mut last = LAST.lock();
    // nothing changed: the full scan (udev files of every partition) is not done again (this runs on the UI thread)
    if last.0 == fingerprint && last.1 != 0 {
        return last.1;
    }
    let n = scan().len();
    let letters: u32 = (0..n).fold(0, |m, i| m | (1 << (letter_of(i) as u32 - 'A' as u32)));
    let m = letters | ((fingerprint as u32) & 0xFC00_0000);
    *last = (fingerprint, m);
    m
}

fn volume_of_letter(letter: char) -> Option<Volume> {
    drives().into_iter().find(|(d, _)| d.letter.eq_ignore_ascii_case(&letter)).map(|(_, v)| v)
}

fn udisksctl(args: &[&str]) -> anyhow::Result<String> {
    let out = Command::new("udisksctl").args(args).stdin(Stdio::null()).output().map_err(|e| anyhow::anyhow!("udisksctl: {e} (install udisks2)"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        anyhow::bail!("{}", String::from_utf8_lossy(&out.stderr).trim())
    }
}

/// Mounts the volume that will be at `path` (a drive listed but not mounted yet). `Ok(None)`: `path` is no such place.
pub fn mount_for(path: &Path) -> anyhow::Result<Option<PathBuf>> {
    let Some(v) = scan().into_iter().find(|v| v.mount.is_none() && !v.network && path.starts_with(v.root())) else { return Ok(None) };
    let said = udisksctl(&["mount", "-b", &v.source])?;
    // "Mounted /dev/sdb1 at /run/media/user/LABEL"
    let at = said.trim().rsplit_once(" at ").map(|(_, p)| PathBuf::from(p.trim_end_matches('.')));
    Ok(Some(at.unwrap_or_else(|| v.root())))
}

pub fn eject(letter: char) -> anyhow::Result<()> {
    let Some(v) = volume_of_letter(letter) else { anyhow::bail!("no such drive") };
    if v.mount.as_deref() == Some(Path::new("/")) {
        anyhow::bail!("the system drive cannot be ejected");
    }
    if v.network {
        let point = v.mount.clone().unwrap_or_default();
        let ok = Command::new("umount").arg(&point).status().is_ok_and(|s| s.success())
            || Command::new("fusermount3").arg("-u").arg(&point).status().is_ok_and(|s| s.success());
        anyhow::ensure!(ok, "could not unmount {}", point.display());
        return Ok(());
    }
    if v.mount.is_some() {
        udisksctl(&["unmount", "-b", &v.source])?;
    }
    // a USB disk is switched off as well (safe to pull out); its other partitions must be unmounted first
    if v.removable && !v.dev.starts_with("sr") {
        let others: Vec<Volume> = scan().into_iter().filter(|o| o.disk == v.disk && o.mount.is_some()).collect();
        for o in others {
            udisksctl(&["unmount", "-b", &o.source])?;
        }
        let _ = udisksctl(&["power-off", "-b", &format!("/dev/{}", v.disk)]);
    } else if v.dev.starts_with("sr") {
        let _ = Command::new("eject").arg(&v.source).status();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mountinfo_lines_are_read_with_their_escapes() {
        let t = "36 35 8:1 / /mnt/my\\040disk rw,relatime shared:1 - ext4 /dev/sda1 rw\n40 1 0:50 / /net rw - nfs4 nas:/share rw\n";
        let m = parse_mountinfo(t);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].point, PathBuf::from("/mnt/my disk"));
        assert_eq!((m[0].majmin.as_str(), m[0].fstype.as_str(), m[0].source.as_str()), ("8:1", "ext4", "/dev/sda1"));
        assert_eq!((m[1].fstype.as_str(), m[1].source.as_str()), ("nfs4", "nas:/share"));
    }

    #[test]
    fn udev_labels_are_unescaped() {
        assert_eq!(unescape_udev("My\\x20Disk"), "My Disk");
    }

    #[test]
    fn this_machine_has_a_root_drive_first() {
        let d = drives();
        assert!(!d.is_empty());
        assert_eq!(d[0].0.root, PathBuf::from("/"));
        assert_eq!(d[0].0.letter, 'C');
        assert!(d[0].0.total > 0);
    }
}
