//! Hızlı Bakış (QuickLook): Boşluk ile açılan önizleme penceresi ve pencere yöneticisi.

pub mod app;
pub mod config;
pub mod geometry;
pub mod ipc;
pub mod trace;
pub mod lyrics;
pub mod stream;
pub mod system;
pub mod viewer;
pub mod viewers;
pub mod window;

use std::path::PathBuf;

use gpui_kit::component::TitleBar;
use gpui_kit::*;

use crate::look::config::LookSettings;
use crate::settings::LookBackdrop;
use geometry::Rect;
use window::LookWindow;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShowOpts {
    pub topmost: bool,
    pub pin: bool,
}

/// Önizleme pencereleri: sabitlenmemiş tek bir etkin pencere ve sabitlenmişler.
#[derive(Default)]
pub struct LookManager {
    active: Option<WindowHandle<LookWindow>>,
    pinned: Vec<WindowHandle<LookWindow>>,
    /// Küçük resim/simge önbelleği (önizleme pencereleri paylaşır).
    images: Option<Entity<crate::image_cache::ImageCache>>,
}

impl Global for LookManager {}


fn rect(r: [f32; 4]) -> Rect {
    Rect { x: r[0], y: r[1], w: r[2], h: r[3] }
}

fn backdrop(s: &LookSettings) -> WindowBackgroundAppearance {
    // (opaque with "ClearType text" while rustyfiles' material is Solid)
    crate::theme::cleartype_material(match s.look_backdrop {
        LookBackdrop::Mica => WindowBackgroundAppearance::MicaBackdrop,
        LookBackdrop::Acrylic => WindowBackgroundAppearance::Blurred,
        LookBackdrop::Tabbed => WindowBackgroundAppearance::MicaAltBackdrop,
        LookBackdrop::None => WindowBackgroundAppearance::Opaque,
    })
}

/// The path in the platform's own separators. Windows: the shell's APIs cannot parse `C:/a/b` (properties and thumbnails came
/// back empty), so `/` becomes `\`. Elsewhere `\` is a letter of a name and `/` the separator: turning them made every file
/// "not found" on Linux (issue 2).
fn native(path: PathBuf) -> PathBuf {
    if cfg!(windows) { PathBuf::from(path.to_string_lossy().replace('/', "\\")) } else { path }
}

impl LookManager {
    fn global(cx: &mut App) -> &mut LookManager {
        cx.default_global::<LookManager>()
    }

    pub fn images(cx: &mut App) -> Entity<crate::image_cache::ImageCache> {
        if let Some(i) = &Self::global(cx).images {
            return i.clone();
        }
        let i = cx.new(crate::image_cache::ImageCache::new);
        Self::global(cx).images = Some(i.clone());
        i
    }

    /// Etkin pencere hâlâ açıksa onu günceller; kapanmışsa unutur.
    fn with_active<R>(cx: &mut App, f: impl FnOnce(&mut LookWindow, &mut Window, &mut Context<LookWindow>) -> R) -> Option<R> {
        let h = Self::global(cx).active?;
        match h.update(cx, f) {
            Ok(r) => Some(r),
            Err(_) => {
                Self::global(cx).active = None;
                Self::report_windows(cx);
                None
            }
        }
    }

    /// Kancaya kendi pencerelerimizi bildirir (öndeyken tuşlar geçerli olsun).
    fn report_windows(cx: &mut App) {
        let m = Self::global(cx);
        let handles: Vec<_> = m.active.iter().chain(m.pinned.iter()).copied().collect();
        let mut hwnds = Vec::new();
        let mut alive = Vec::new();
        for h in handles {
            if let Ok(hw) = h.read_with(cx, |v, _| v.hwnd) {
                hwnds.push(hw);
                alive.push(h);
            }
        }
        let m = Self::global(cx);
        m.pinned.retain(|h| alive.contains(h));
        if m.active.is_some_and(|h| !alive.contains(&h)) {
            m.active = None;
        }
        rf_win::look::hook::set_own_windows(hwnds);
    }

    pub fn show(path: PathBuf, opts: ShowOpts, cx: &mut App) {
        trace::start();
        let path = native(path);
        if opts.pin {
            Self::pin_current(cx);
        } else if Self::with_active(cx, |v, w, cx| v.set_path(path.clone(), w, cx)).is_some() {
            if opts.topmost {
                Self::with_active(cx, |v, _, cx| v.set_topmost(true, cx));
            }
            return;
        }
        Self::open(path, opts, None, cx);
        if opts.pin {
            Self::pin_current(cx);
        }
    }

    /// `other`: a second file, compared with `path` (see [`LookManager::compare`]).
    fn open(path: PathBuf, opts: ShowOpts, other: Option<PathBuf>, cx: &mut App) {
        let s = cx.global::<LookSettings>().clone();
        let work = rect(rf_win::look::win::work_area_at_cursor());
        // a file in a slow place (a network drive) opens off the UI thread, in the window (two compared files always do)
        let slow = other.is_none() && rf_win::drives::slow_to_read(&path);
        let (viewer, prepared): (Box<dyn viewer::Viewer>, _) = match &other {
            Some(o) => viewers::compare::open(&path, o, cx),
            None if slow => (Box::new(window::Opening), window::Opening::prepared(&path)),
            None => window::prepare_viewer(&path, cx),
        };
        let size = geometry::fit(prepared.preferred, work, prepared.fit_ratio);
        let r = geometry::first_rect(size, work);
        let topmost = opts.topmost || s.look_topmost;
        // imlecin monitörü: GPUI koordinatları o monitörün ölçeğiyle çevirsin (çok monitörlü, farklı DPI)
        let display_id = cx
            .displays()
            .into_iter()
            .find(|d| {
                let b = d.visible_bounds();
                (f32::from(b.origin.x) - work.x).abs() < 2.0 && (f32::from(b.origin.y) - work.y).abs() < 2.0
            })
            .map(|d| d.id());
        let options = WindowOptions {
            display_id,
            window_bounds: Some(WindowBounds::Windowed(Bounds { origin: point(px(r.x), px(r.y)), size: gpui_kit::size(px(r.w), px(r.h)) })),
            window_min_size: Some(gpui_kit::size(px(320.), px(180.))),
            window_background: backdrop(&s),
            focus: s.look_focus_on_open,
            ..TitleBar::window_options()
        };
        // (a name of its own on Linux: the compositor's rules can float the preview instead of tiling it beside the list, issue 2)
        #[cfg(target_os = "linux")]
        let options = WindowOptions { app_id: Some("com.rustyfiles.directlook".into()), ..options };
        let show_in_taskbar = s.look_show_in_taskbar;
        match cx.open_window(options, move |window, cx| {
            let hwnd = window::hwnd_of(window);
            rf_win::look::win::set_show_in_taskbar(hwnd, show_in_taskbar);
            if topmost {
                rf_win::look::win::set_topmost(hwnd, true);
            }
            cx.new(|cx| {
                let mut w = LookWindow::new(path, topmost, viewer, prepared, window, cx);
                w.other = other;
                w
            })
        }) {
            Ok(h) => {
                // opened without focus and not kept on top: in front of the window it was opened from all the same, without taking
                // the keyboard from the list (issue 1197). After the first frame, when the window is on the screen.
                if !s.look_focus_on_open && !topmost {
                    let _ = h.update(cx, |_, window, _| {
                        let hwnd = window::hwnd_of(window);
                        window.on_next_frame(move |_, _| rf_win::look::win::raise_without_focus(hwnd));
                    });
                }
                Self::global(cx).active = Some(h);
                Self::report_windows(cx);
                if slow {
                    let _ = h.update(cx, |v, window, cx| v.load_in_background(true, window, cx));
                }
            }
            Err(e) => log::error!("look window: {e:#}"),
        }
    }

    /// Two files side by side (Space on two selected files in rustyfiles): in the open window,
    /// else in a new one.
    pub fn compare(left: PathBuf, right: PathBuf, cx: &mut App) {
        trace::start();
        let (left, right) = (native(left), native(right));
        if Self::with_active(cx, |v, w, cx| v.set_pair(left.clone(), right.clone(), w, cx)).is_some() {
            return;
        }
        Self::open(left, ShowOpts::default(), Some(right), cx);
    }

    pub fn close(cx: &mut App) {
        Self::with_active(cx, |_, w, _| w.remove_window());
        Self::global(cx).active = None;
        Self::report_windows(cx);
    }

    pub fn reload(cx: &mut App) {
        Self::with_active(cx, |v, w, cx| v.reload(w, cx));
    }

    pub fn fullscreen(cx: &mut App) {
        Self::with_active(cx, |_, w, _| w.toggle_fullscreen());
    }

    /// Seçim değişti: açık pencere yeni dosyayı gösterir.
    pub fn switch(path: PathBuf, cx: &mut App) {
        let path = native(path);
        if Self::current_path(cx).as_ref() == Some(&path) {
            return;
        }
        Self::with_active(cx, |v, w, cx| v.set_path(path, w, cx));
    }

    pub fn run_and_close(cx: &mut App) {
        if let Some(p) = Self::current_path(cx) {
            rf_win::sta::run(move |_| {
                crate::open_rules_page::follow_file();
                if let Err(e) = rf_win::openrules::open(&p) {
                    log::warn!("look run: {e:#}");
                }
            });
        }
        Self::close(cx);
    }

    /// Etkin pencereyi sabitler: açık kalır, bir sonraki önizleme yeni pencere açar.
    pub fn pin_current(cx: &mut App) {
        let Some(h) = Self::global(cx).active.take() else { return };
        if h
            .update(cx, |v, _, cx| {
                v.pinned = true;
                cx.notify();
            })
            .is_ok()
        {
            Self::global(cx).pinned.push(h);
        }
        Self::report_windows(cx);
    }

    pub fn is_visible(cx: &mut App) -> bool {
        Self::with_active(cx, |_, _, _| ()).is_some()
    }

    pub fn current_path(cx: &mut App) -> Option<PathBuf> {
        Self::with_active(cx, |v, _, _| v.path.clone())
    }
}
