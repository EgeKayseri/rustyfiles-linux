//! Önizleme için saf Rust oynatıcı: FilmCraft çözücüleriyle açma ve çözme, ses çıkışı, video çizimi.

mod audio_out;
mod clock;
mod convert;
mod player;
#[cfg(windows)]
mod png;
#[cfg(not(windows))]
mod png {
    pub(crate) fn register() {}
}
#[cfg(windows)]
mod present;
#[cfg(not(windows))]
mod present {
    use crate::source::Frame;

    pub struct Presenter;

    impl Presenter {
        pub fn new(_hwnd: isize) -> anyhow::Result<Presenter> {
            anyhow::bail!("D3D11 video presenter is Windows-only")
        }
        pub fn resize(&mut self, _w: u32, _h: u32) {}
        pub fn present(&mut self, _frame: &Frame) {}
        pub fn redraw(&mut self) {}
    }

    pub fn render_offscreen(_frame: &Frame, _w: u32, _h: u32) -> anyhow::Result<Vec<u8>> {
        anyhow::bail!("D3D11 video presenter is Windows-only")
    }
}
mod source;
mod stream;

pub use audio_out::{AudioSink, NullSink, wasapi_sink};
pub use clock::Clock;
pub use convert::to_bgra;
pub use player::{Player, PlayerState};
pub use present::{Presenter, render_offscreen};
pub use source::{Frame, Media, Planes, can_open, open};
pub use stream::{HttpReader, head as stream_head, open_stream};
