//! Frames and simple drawing. Pixels are 0x00RRGGBB.
use crate::abi::{sys, BUFFERS, BUF_FREE, DISPLAY_VA};
use crate::{shared, sync, syscall};
use core::sync::atomic::Ordering::SeqCst;

static FONT: &[u8] = include_bytes!("../assets/font.bin");
pub const CHAR_W: usize = 8;
pub const CHAR_H: usize = 16;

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
            let (w, h) = (s.width as usize, s.height as usize);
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
    /// Draw text with its top-left corner at (x, y); each font pixel is
    /// `size` screen pixels wide.
    pub fn text(&mut self, x: i32, y: i32, size: usize, color: u32, s: &str) {
        let mut cx = x;
        for ch in s.bytes() {
            let g = (ch.clamp(32, 126) - 32) as usize * CHAR_H;
            for row in 0..CHAR_H {
                let bits = FONT[g + row];
                for col in 0..CHAR_W {
                    if bits & 0x80 >> col != 0 {
                        self.rect(cx + (col * size) as i32, y + (row * size) as i32, size as i32, size as i32, color);
                    }
                }
            }
            cx += (CHAR_W * size) as i32;
        }
    }
    pub fn text_centered(&mut self, y: i32, size: usize, color: u32, s: &str) {
        self.text((self.w as i32 - (s.len() * CHAR_W * size) as i32) / 2, y, size, color, s);
    }
    /// Draw a picture stored as width, height, then (coverage, r, g, b) per
    /// pixel, shrunk by a whole-number factor.
    pub fn picture(&mut self, x: i32, y: i32, data: &[u8], shrink: usize) {
        let w = u32::from_le_bytes(data[0..4].try_into().unwrap()) as usize;
        let h = u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize;
        for py in 0..h / shrink {
            let ty = y + py as i32;
            if ty < 0 || ty as usize >= self.h {
                continue;
            }
            for px in 0..w / shrink {
                let tx = x + px as i32;
                if tx < 0 || tx as usize >= self.w {
                    continue;
                }
                let p = &data[8 + (py * shrink * w + px * shrink) * 4..][..4];
                let a = p[0] as u32;
                if a == 0 {
                    continue;
                }
                let d = &mut self.px[ty as usize * self.w + tx as usize];
                let mix = |s: u8, d: u32| (s as u32 * a + d * (255 - a)) / 255;
                *d = mix(p[1], *d >> 16 & 255) << 16 | mix(p[2], *d >> 8 & 255) << 8 | mix(p[3], *d & 255);
            }
        }
    }
}
pub fn picture_size(data: &[u8]) -> (usize, usize) {
    (u32::from_le_bytes(data[0..4].try_into().unwrap()) as usize, u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize)
}
