//! Thumbnails, picture decoding and file hashes on Linux (issue 2).
//!
//! Thumbnails come, fastest first, from:
//! 1. the freedesktop.org thumbnail cache (`~/.cache/thumbnails/{normal,large,x-large,xx-large}/<md5 of the URI>.png`), which
//!    every Linux file manager shares: a folder another program has shown already is there at once, and ours are there for them;
//! 2. our own decoders (`image`: PNG, JPEG, GIF, WebP, BMP, ICO, TIFF, QOI, with the EXIF orientation applied), written back to
//!    that cache;
//! 3. the video engine the app registers (`set_video_thumbnail`, rustdecoder: pure Rust);
//! 4. the system's thumbnailers (`/usr/share/thumbnailers/*.thumbnailer`: PDF, office files, fonts, HEIF, whatever is installed).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::thumbs::Bgra;

// ---------------------------------------------------------------------------------------------------------------------
// Pictures
// ---------------------------------------------------------------------------------------------------------------------

pub const DECODABLE: &[&str] = &["png", "jpg", "jpeg", "jpe", "jfif", "gif", "webp", "bmp", "ico", "tif", "tiff", "qoi"];

pub fn decodable(path: &Path) -> bool {
    ext_of(path).is_some_and(|e| DECODABLE.contains(&e.as_str()))
}

fn ext_of(path: &Path) -> Option<String> {
    path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase())
}

/// The picture, turned the way its EXIF says, as RGBA.
pub fn open_oriented(path: &Path) -> anyhow::Result<image::RgbaImage> {
    use image::ImageDecoder;
    let mut decoder = image::ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
    let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    Ok(img.into_rgba8())
}

pub fn dimensions(path: &Path) -> Option<(u32, u32)> {
    image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_dimensions().ok()
}

/// Fits within `max_side` (never made larger); a fast filter for big steps, a good one for the last.
pub fn fit(img: image::RgbaImage, max_side: u32) -> image::RgbaImage {
    let (w, h) = img.dimensions();
    let longest = w.max(h);
    if max_side == 0 || longest <= max_side {
        return img;
    }
    let scale = max_side as f64 / longest as f64;
    let (nw, nh) = (((w as f64 * scale).round() as u32).max(1), ((h as f64 * scale).round() as u32).max(1));
    // `thumbnail` is image's fast box-filter resize, made for exactly this
    image::imageops::thumbnail(&img, nw, nh)
}

pub fn to_bgra(img: &image::RgbaImage) -> Bgra {
    let mut data = img.as_raw().clone();
    for px in data.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    Bgra { width: img.width(), height: img.height(), data }
}

/// The picture at `max_side`, for the preview pane and DirectLook.
pub fn decode(path: &Path, max_side: u32) -> anyhow::Result<Bgra> {
    Ok(to_bgra(&fit(open_oriented(path)?, max_side)))
}

/// All frames of an animated GIF or WebP (with their delays in ms); one frame for anything else.
pub fn decode_frames(path: &Path, max_side: u32) -> anyhow::Result<Vec<(Bgra, u32)>> {
    use image::AnimationDecoder;
    let ext = ext_of(path).unwrap_or_default();
    let frames: Option<Vec<image::Frame>> = match ext.as_str() {
        "gif" => image::codecs::gif::GifDecoder::new(std::io::BufReader::new(std::fs::File::open(path)?)).ok().and_then(|d| d.into_frames().collect_frames().ok()),
        "webp" => image::codecs::webp::WebPDecoder::new(std::io::BufReader::new(std::fs::File::open(path)?))
            .ok()
            .filter(|d| d.has_animation())
            .and_then(|d| d.into_frames().collect_frames().ok()),
        _ => None,
    };
    match frames {
        Some(f) if f.len() > 1 => Ok(f
            .into_iter()
            .take(500)
            .map(|fr| {
                let (n, d) = fr.delay().numer_denom_ms();
                let ms = if d == 0 { 100 } else { (n / d).max(20) };
                (to_bgra(&fit(fr.into_buffer(), max_side)), ms)
            })
            .collect()),
        _ => Ok(vec![(decode(path, max_side)?, 0)]),
    }
}

/// Turns the picture a quarter clockwise (`clockwise`) or counter-clockwise, in place.
pub fn rotate(path: &Path, clockwise: bool) -> anyhow::Result<()> {
    let img = image::open(path)?;
    let turned = if clockwise { img.rotate90() } else { img.rotate270() };
    let tmp = path.with_file_name(format!(".{}.rf-rotate", path.file_name().unwrap_or_default().to_string_lossy()));
    turned.save_with_format(&tmp, image::ImageFormat::from_path(path)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------------
// The freedesktop thumbnail cache
// ---------------------------------------------------------------------------------------------------------------------

fn cache_root() -> Option<PathBuf> {
    std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache"))).map(|c| c.join("thumbnails"))
}

/// The cache's size folder for a wanted size, and its pixel size.
fn bucket(size: u32) -> (&'static str, u32) {
    match size {
        0..=128 => ("normal", 128),
        129..=256 => ("large", 256),
        257..=512 => ("x-large", 512),
        _ => ("xx-large", 1024),
    }
}

fn md5_hex(s: &str) -> String {
    use md5::Digest;
    let d = md5::Md5::digest(s.as_bytes());
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn mtime_secs(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs())
}

fn cache_file(path: &Path, size: u32) -> Option<(PathBuf, String)> {
    let abs = if path.is_absolute() { path.to_path_buf() } else { std::env::current_dir().ok()?.join(path) };
    let uri = crate::ops::uri_of(&abs);
    let (dir, _) = bucket(size);
    Some((cache_root()?.join(dir).join(format!("{}.png", md5_hex(&uri))), uri))
}

/// A cached thumbnail that is still the file's (its Thumb::MTime is the file's modification time).
fn read_cached(path: &Path, size: u32) -> Option<image::RgbaImage> {
    let want = mtime_secs(path)?;
    // a bigger bucket serves a smaller size too (scaled down)
    let (_, px) = bucket(size);
    for s in [px, 256, 512, 1024].into_iter().filter(|s| *s >= px) {
        let (file, _) = cache_file(path, s)?;
        let Ok(f) = std::fs::File::open(&file) else { continue };
        let decoder = png::Decoder::new(std::io::BufReader::new(f));
        let Ok(mut reader) = decoder.read_info() else { continue };
        let mtime = reader.info().uncompressed_latin1_text.iter().find(|t| t.keyword == "Thumb::MTime").and_then(|t| t.text.parse::<u64>().ok());
        if mtime != Some(want) {
            continue;
        }
        let Some(buf_size) = reader.output_buffer_size() else { continue };
        let mut buf = vec![0; buf_size];
        let Ok(info) = reader.next_frame(&mut buf) else { continue };
        buf.truncate(info.buffer_size());
        let rgba: Vec<u8> = match info.color_type {
            png::ColorType::Rgba => buf,
            png::ColorType::Rgb => buf.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
            png::ColorType::GrayscaleAlpha => buf.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
            png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            _ => continue,
        };
        if info.bit_depth != png::BitDepth::Eight {
            continue;
        }
        return image::RgbaImage::from_raw(info.width, info.height, rgba);
    }
    None
}

/// Writes the thumbnail the way the spec asks (a temporary file renamed over, mode 0600, with its URI and mtime).
fn write_cached(path: &Path, size: u32, img: &image::RgbaImage) {
    let (Some((file, uri)), Some(mtime)) = (cache_file(path, size), mtime_secs(path)) else { return };
    // the cache's own folder holds nothing worth a thumbnail of a thumbnail
    if cache_root().is_some_and(|r| path.starts_with(r)) {
        return;
    }
    let Some(dir) = file.parent() else { return };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let tmp = dir.join(format!(".{}.{}.tmp", file.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    let ok = (|| -> anyhow::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        let f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), img.width(), img.height());
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        enc.add_text_chunk("Thumb::URI".into(), uri.clone())?;
        enc.add_text_chunk("Thumb::MTime".into(), mtime.to_string())?;
        enc.add_text_chunk("Software".into(), "rustyfiles".into())?;
        let mut w = enc.write_header()?;
        w.write_image_data(img.as_raw())?;
        w.finish()?;
        Ok(())
    })()
    .is_ok();
    if ok {
        let _ = std::fs::rename(&tmp, &file);
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// System thumbnailers
// ---------------------------------------------------------------------------------------------------------------------

struct Thumbnailer {
    exec: String,
    mimes: Vec<String>,
}

fn data_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = dirs::data_dir() {
        v.push(d);
    }
    let sys = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    v.extend(sys.split(':').filter(|s| !s.is_empty()).map(PathBuf::from));
    v
}

fn thumbnailers() -> &'static [Thumbnailer] {
    static T: std::sync::OnceLock<Vec<Thumbnailer>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut out = Vec::new();
        for d in data_dirs() {
            let Ok(rd) = std::fs::read_dir(d.join("thumbnailers")) else { continue };
            for e in rd.flatten() {
                let Ok(text) = std::fs::read_to_string(e.path()) else { continue };
                let (mut exec, mut mimes) = (String::new(), Vec::new());
                for line in text.lines() {
                    if let Some(v) = line.strip_prefix("Exec=") {
                        exec = v.trim().to_string();
                    } else if let Some(v) = line.strip_prefix("MimeType=") {
                        mimes = v.split(';').filter(|m| !m.is_empty()).map(str::to_string).collect();
                    }
                }
                if !exec.is_empty() && !mimes.is_empty() {
                    out.push(Thumbnailer { exec, mimes });
                }
            }
        }
        out
    })
}

/// Extension to MIME type, from the shared MIME database's glob list (read once).
pub fn mime_of(path: &Path) -> Option<&'static str> {
    static GLOBS: std::sync::OnceLock<std::collections::HashMap<String, String>> = std::sync::OnceLock::new();
    let map = GLOBS.get_or_init(|| {
        let mut m = std::collections::HashMap::new();
        for d in data_dirs().into_iter().rev() {
            let Ok(text) = std::fs::read_to_string(d.join("mime/globs2")) else { continue };
            for line in text.lines().filter(|l| !l.starts_with('#')) {
                let mut parts = line.splitn(3, ':');
                let (_, mime, glob) = (parts.next(), parts.next(), parts.next());
                if let (Some(mime), Some(glob)) = (mime, glob) {
                    if let Some(ext) = glob.split(':').next().and_then(|g| g.strip_prefix("*.")) {
                        if !ext.contains(['*', '[', '?']) {
                            m.entry(ext.to_ascii_lowercase()).or_insert_with(|| mime.to_string());
                        }
                    }
                }
            }
        }
        m
    });
    map.get(&ext_of(path)?).map(String::as_str)
}

pub fn has_system_thumbnailer(path: &Path) -> bool {
    mime_of(path).is_some_and(|m| thumbnailers().iter().any(|t| t.mimes.iter().any(|x| x == m)))
}

fn run_thumbnailer(path: &Path, px: u32) -> Option<image::RgbaImage> {
    let mime = mime_of(path)?;
    let t = thumbnailers().iter().find(|t| t.mimes.iter().any(|x| x == mime))?;
    let out = std::env::temp_dir().join(format!("rf-thumb-{}-{:x}.png", std::process::id(), {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        path.hash(&mut h);
        h.finish()
    }));
    let uri = crate::ops::uri_of(path);
    let args: Vec<String> = crate::ops::split_args(&t.exec)
        .into_iter()
        .map(|a| {
            a.replace("%i", &path.to_string_lossy()).replace("%u", &uri).replace("%o", &out.to_string_lossy()).replace("%s", &px.to_string()).replace("%%", "%")
        })
        .collect();
    let (prog, rest) = args.split_first()?;
    let mut child = Command::new(prog).args(rest).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()?;
    // a thumbnailer that hangs (a broken file) is given up on: the worker is not held for longer
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < Duration::from_secs(10) => std::thread::sleep(Duration::from_millis(15)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(&out);
                return None;
            }
        }
    }
    let img = image::open(&out).ok().map(|i| i.into_rgba8());
    let _ = std::fs::remove_file(&out);
    img
}

// ---------------------------------------------------------------------------------------------------------------------
// The thumbnail of a file
// ---------------------------------------------------------------------------------------------------------------------

pub static VIDEO: std::sync::OnceLock<fn(&Path, u32) -> Option<Bgra>> = std::sync::OnceLock::new();

pub fn is_video(path: &Path) -> bool {
    mime_of(path).is_some_and(|m| m.starts_with("video/"))
}

/// The file's own picture at about `size` px (the longest side), or `None` when it has none we can make.
pub fn thumbnail(path: &Path, size: u32) -> Option<Bgra> {
    let size = size.max(16);
    if let Some(img) = read_cached(path, size) {
        return Some(to_bgra(&fit(img, size)));
    }
    let (_, px) = bucket(size);
    let made = if decodable(path) {
        open_oriented(path).ok().map(|i| fit(i, px))
    } else if is_video(path) {
        if let Some(f) = VIDEO.get() {
            // (the video engine hands back BGRA; it is cached as RGBA)
            f(path, px).map(|b| {
                let mut d = b.data;
                for p in d.chunks_exact_mut(4) {
                    p.swap(0, 2);
                }
                image::RgbaImage::from_raw(b.width, b.height, d).unwrap_or_default()
            })
        } else {
            run_thumbnailer(path, px)
        }
        .filter(|i| i.width() > 0)
    } else if has_system_thumbnailer(path) {
        run_thumbnailer(path, px).map(|i| fit(i, px))
    } else {
        None
    }?;
    write_cached(path, size, &made);
    Some(to_bgra(&fit(made, size)))
}

pub fn has_provider(path_or_ext: &str) -> bool {
    let p = Path::new("x").with_extension(path_or_ext);
    decodable(&p) || is_video(&p) || has_system_thumbnailer(&p)
}

// ---------------------------------------------------------------------------------------------------------------------
// Hashes
// ---------------------------------------------------------------------------------------------------------------------

pub fn hashes(reader: &mut dyn Read, total: u64, on_progress: &mut dyn FnMut(u64, u64), cancel: &dyn Fn() -> bool) -> anyhow::Result<crate::hash::Hashes> {
    use sha2::Digest;
    let (mut md5, mut sha1, mut s256, mut s384, mut s512) = (md5::Md5::new(), sha1::Sha1::new(), sha2::Sha256::new(), sha2::Sha384::new(), sha2::Sha512::new());
    let mut crc = crc32fast::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    loop {
        if cancel() {
            return Err(crate::hash::Cancelled.into());
        }
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        let b = &buf[..n];
        md5.update(b);
        sha1.update(b);
        s256.update(b);
        s384.update(b);
        s512.update(b);
        crc.update(b);
        done += n as u64;
        on_progress(done, total.max(done));
    }
    let hex = |d: &[u8]| d.iter().map(|b| format!("{b:02x}")).collect::<String>();
    Ok(crate::hash::Hashes {
        md5: hex(&md5.finalize()),
        sha1: hex(&sha1.finalize()),
        sha256: hex(&s256.finalize()),
        sha384: hex(&s384.finalize()),
        sha512: hex(&s512.finalize()),
        crc32: format!("{:08x}", crc.finalize()),
        size: done,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnails_are_made_cached_and_read_back() {
        let d = std::env::temp_dir().join(format!("rf-pictures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // (the cache goes under this test's folder, not the user's)
        let img = image::RgbaImage::from_fn(400, 200, |x, _| image::Rgba([(x % 256) as u8, 0, 0, 255]));
        let p = d.join("pic.png");
        img.save(&p).unwrap();
        let t = fit(open_oriented(&p).unwrap(), 128);
        assert_eq!(t.dimensions(), (128, 64));
        let b = to_bgra(&t);
        assert_eq!(b.data.len(), 128 * 64 * 4);
        assert_eq!(dimensions(&p), Some((400, 200)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn hashes_of_abc() {
        let h = hashes(&mut &b"abc"[..], 3, &mut |_, _| {}, &|| false).unwrap();
        assert_eq!(h.md5, "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(h.sha256, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(h.crc32, "352441c2");
        assert_eq!(h.size, 3);
    }

    #[test]
    fn cache_buckets_follow_the_spec() {
        assert_eq!(bucket(96), ("normal", 128));
        assert_eq!(bucket(200), ("large", 256));
        assert_eq!(bucket(1000), ("xx-large", 1024));
        assert_eq!(md5_hex("file:///home/jens/photos/me.png"), "c6ee772d9e49320e97ec29a7eb5b1697");
    }
}
