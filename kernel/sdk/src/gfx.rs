//! Frames and simple drawing. Pixels are 0x00RRGGBB.
use crate::abi::{sys, BUFFERS, BUF_FREE, DISPLAY_VA};
use crate::font;
pub use crate::font::Weight;
use crate::{shared, sync, syscall};
use core::sync::atomic::Ordering::SeqCst;

/// The size letters are drawn at for `Frame::text` with size 1.
const TEXT_PX: f32 = 14.0;

/// One of the three display buffers, yours to draw in until you present it.
pub struct Frame {
    index: usize,
    pub w: usize,
    pub h: usize,
    pub px: &'static mut [u32],
}

/// Get a buffer to draw the next frame in. Does not wait for the screen.
pub fn frame() -> Frame {
    let s = shared();
    loop {
        let shown = s.shown.load(SeqCst);
        if let Some(index) = (0..BUFFERS).find(|&i| s.buf_state[i].load(SeqCst) == BUF_FREE) {
            // The kernel changes these when the program asks for another size.
            let size = |p: &u32| unsafe { core::ptr::read_volatile(p) } as usize;
            let (w, h) = (size(&s.width), size(&s.height));
            let at = DISPLAY_VA + index as u64 * s.buffer_stride;
            return Frame { index, w, h, px: unsafe { core::slice::from_raw_parts_mut(at as *mut u32, w * h) } };
        }
        sync::wait(&s.shown, shown, 0);
    }
}
/// Sleep until a frame newer than `shown` is on the screen.
pub fn wait_shown(shown: u32, deadline: u64) {
    let s = shared();
    while s.shown.load(SeqCst) == shown {
        if sync::wait(&s.shown, shown, deadline) == crate::abi::ERR_TIMEOUT {
            break;
        }
    }
}

impl Frame {
    /// Hand the frame to the kernel to show. Returns immediately.
    pub fn present(self) {
        unsafe { syscall(sys::PRESENT, self.index as u64, 0, 0) };
    }
    pub fn clear(&mut self, color: u32) {
        self.px.fill(color);
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let (x0, y0) = (x.max(0) as usize, y.max(0) as usize);
        let (x1, y1) = (((x + w).max(0) as usize).min(self.w), ((y + h).max(0) as usize).min(self.h));
        for row in y0..y1 {
            if x0 < x1 {
                self.px[row * self.w + x0..row * self.w + x1].fill(color);
            }
        }
    }
    /// Draw text for a game's own screens: `size` 1 is 16 pixels from line to
    /// line, 2 is 32, and so on. (x, y) is the top left corner.
    pub fn text(&mut self, x: i32, y: i32, size: usize, color: u32, s: &str) {
        self.label(x, y, size as f32 * TEXT_PX, Weight::Semibold, color, s);
    }
    pub fn text_centered(&mut self, y: i32, size: usize, color: u32, s: &str) {
        self.text((self.w as i32 - text_width(size, s)) / 2, y, size, color, s);
    }
    /// Draw text at any size, `px` being the letter size in pixels. (x, y) is
    /// the top left corner. Returns the width.
    pub fn label(&mut self, x: i32, y: i32, px: f32, weight: Weight, color: u32, s: &str) -> i32 {
        font::draw(self, x as f32, y + (px * 0.9 + 0.5) as i32, px, weight, color, s)
    }
    pub fn label_centered(&mut self, y: i32, px: f32, weight: Weight, color: u32, s: &str) {
        self.label((self.w as i32 - label_width(px, weight, s)) / 2, y, px, weight, color, s);
    }
    /// Mix a colour into one pixel; `a` is how much of it, 0 to 255.
    #[inline]
    pub fn blend(&mut self, x: usize, y: usize, color: u32, a: u32) {
        let d = &mut self.px[y * self.w + x];
        let mix = |at: u32| ((color >> at & 255) * a + (*d >> at & 255) * (255 - a) + 127) / 255 << at;
        *d = mix(16) | mix(8) | mix(0);
    }
    /// Draw a picture stored as width, height, then (coverage, r, g, b) per
    /// pixel, resized to `tw` pixels wide.
    pub fn picture(&mut self, x: i32, y: i32, data: &[u8], tw: usize) {
        const N: usize = 3; // samples across and down in each pixel
        let (w, h) = picture_size(data);
        let th = h * tw / w;
        for py in 0..th {
            let ty = y + py as i32;
            if ty < 0 || ty as usize >= self.h {
                continue;
            }
            for px in 0..tw {
                let tx = x + px as i32;
                if tx < 0 || tx as usize >= self.w {
                    continue;
                }
                let mut sum = [0u32; 4];
                for i in 0..N * N {
                    let sx = (px * 2 * N + 2 * (i % N) + 1) * w / (tw * 2 * N);
                    let sy = ((py * 2 * N + 2 * (i / N) + 1) * h / (th * 2 * N)).min(h - 1);
                    let p = &data[8 + (sy * w + sx) * 4..][..4];
                    sum[0] += p[0] as u32;
                    for c in 1..4 {
                        sum[c] += p[c] as u32 * p[0] as u32;
                    }
                }
                if sum[0] != 0 {
                    let c = |i: usize| sum[i] / sum[0];
                    self.blend(tx as usize, ty as usize, c(1) << 16 | c(2) << 8 | c(3), sum[0] / (N * N) as u32);
                }
            }
        }
    }
}
/// How wide `Frame::text` will draw this.
pub fn text_width(size: usize, s: &str) -> i32 {
    label_width(size as f32 * TEXT_PX, Weight::Semibold, s)
}
/// How wide `Frame::label` will draw this.
pub fn label_width(px: f32, weight: Weight, s: &str) -> i32 {
    font::width(px, weight, s)
}
/// Draw at the screen's own size instead of the smaller size games use. Sharp,
/// but there are up to nine times as many pixels to fill. Call it before the
/// first frame, or when no frame is waiting to be shown. Returns whether it worked.
pub fn full_resolution(on: bool) -> bool {
    unsafe { syscall(sys::FULL_RES, on as u64, 0, 0) == crate::abi::OK }
}
pub fn picture_size(data: &[u8]) -> (usize, usize) {
    (u32::from_le_bytes(data[0..4].try_into().unwrap()) as usize, u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize)
}
