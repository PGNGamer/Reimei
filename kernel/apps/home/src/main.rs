//! The Reimei home screen: pick a game and play. Uses no CPU time while idle.
#![no_std]
#![no_main]

use core::sync::atomic::Ordering::SeqCst;
use reimei_sdk::abi::{key, EV_KEY};
use reimei_sdk::gfx::{self, Frame, Weight::*};
use reimei_sdk::{app_name, input, log, shared, text, time};

static LOGO: &[u8] = include_bytes!("../../../sdk/assets/logo.bin");

const BG_TOP: (u32, u32, u32) = (8, 14, 28);
const BG_BOTTOM: (u32, u32, u32) = (14, 30, 56);
const BLUE: u32 = 0x1E9BE0;
const PALE: u32 = 0x8FD4F5;
const WHITE: u32 = 0xF2F6FA;
const GREY: u32 = 0x7C8CA3;
const PANEL: u32 = 0x16243C;

fn background(f: &mut Frame) {
    for y in 0..f.h {
        let mix = |a: u32, b: u32| a + (b - a) * y as u32 / f.h as u32;
        let c = mix(BG_TOP.0, BG_BOTTOM.0) << 16 | mix(BG_TOP.1, BG_BOTTOM.1) << 8 | mix(BG_TOP.2, BG_BOTTOM.2);
        f.px[y * f.w..(y + 1) * f.w].fill(c);
    }
}

fn title(name: &str) -> reimei_sdk::Text<160> {
    let mut t = text!("{}", name);
    let _ = &mut t;
    let mut out = reimei_sdk::Text::<160>::new();
    for (i, c) in t.as_str().chars().enumerate() {
        let _ = core::fmt::Write::write_char(&mut out, if i == 0 { c.to_ascii_uppercase() } else { c });
    }
    out
}

fn vendor(id: u16) -> &'static str {
    match id {
        0x8086 => "Intel",
        0x1002 => "AMD",
        0x1022 => "AMD",
        0x10DE => "NVIDIA",
        0x10EC => "Realtek",
        0x14E4 => "Broadcom",
        0x1B21 => "ASMedia",
        0x1234 | 0x1AF4 | 0x1B36 => "Emulator",
        _ => "Other",
    }
}
fn class(c: u8, sub: u8) -> &'static str {
    match (c, sub) {
        (1, 6) => "SATA storage",
        (1, 8) => "NVMe storage",
        (1, _) => "Storage",
        (2, _) => "Network",
        (3, _) => "Graphics",
        (4, _) => "Audio",
        (6, _) => "Bridge",
        (0xC, 3) => "USB controller",
        (0xC, 5) => "SMBus",
        _ => "Other device",
    }
}

/// One line of the game list, 72 units high, with its top at `y`.
fn row(f: &mut Frame, unit: f32, y: i32, name: &str, selected: bool) {
    let u = |n: i32| (n as f32 * unit + 0.5) as i32;
    let (tw, th) = (u(720), u(72));
    let x = (f.w as i32 - tw) / 2;
    if selected {
        let b = u(5);
        f.rect(x - b, y - b, tw + 2 * b, th + 2 * b, BLUE);
    }
    f.rect(x, y, tw, th, PANEL);
    let text_y = y + (th - u(32)) / 2;
    f.label(x + u(32), text_y, 29.0 * unit, Semibold, if selected { WHITE } else { GREY }, name);
    if selected {
        let (px, hint) = (29.0 * unit, "Enter");
        f.label(x + tw - u(32) - gfx::label_width(px, Regular, hint), text_y, px, Regular, PALE, hint);
    }
}

fn draw(games: &[usize], selected: usize, system: bool) {
    let s = shared();
    let mut f = gfx::frame();
    background(&mut f);
    let (w, h) = (f.w as i32, f.h as i32);
    // Sizes below are for a screen 1080 pixels high. Small screens get slightly
    // larger text than that would give, so that it stays readable.
    let unit = (h as f32 / 1080.0).max(0.75).min(w as f32 / 1000.0);
    let u = |n: i32| (n as f32 * unit + 0.5) as i32;
    let px = |n: i32| n as f32 * unit;
    let cpu = core::str::from_utf8(&s.cpu_name).unwrap_or("").trim_matches(|c: char| c == '\0' || c == ' ');

    if system {
        let x = u(80);
        f.label(x, u(56), px(56), Semibold, WHITE, "This PC");
        let mut y = u(154);
        let lines = [
            ("Processor", text!("{}", cpu)),
            ("Cores", text!("{} ({} for games, 1 for the system)", s.cores, s.game_cores)),
            ("Memory", text!("{} MiB, {} MiB free", s.mem_total >> 20, s.mem_free.load(SeqCst) >> 20)),
            ("Screen", text!("{}×{}, games drawn at {}×{}", s.screen_width, s.screen_height, s.screen_width / s.scale, s.screen_height / s.scale)),
            ("Clock", text!("{} MHz", s.tsc_hz / 1_000_000)),
        ];
        for (name, value) in &lines {
            f.label(x, y, px(28), Regular, PALE, name);
            f.label(x + u(190), y, px(28), Regular, WHITE, value.as_str());
            y += u(42);
        }
        y += u(28);
        f.label(x, y, px(28), Semibold, WHITE, "Devices found");
        y += u(48);
        let step = u(36);
        let rows = ((h - y - u(90)) / step).max(1) as usize;
        for (i, d) in s.pci[..s.pci_count as usize].iter().enumerate() {
            let (cx, cy) = (x + (i / rows) as i32 * (w / 2 - x), y + (i % rows) as i32 * step);
            let (color, weight) = if d.class == 3 { (WHITE, Semibold) } else { (GREY, Regular) };
            f.label(cx, cy, px(25), weight, color, text!("{:04x}:{:04x}", d.vendor, d.device).as_str());
            f.label(cx + u(190), cy, px(25), weight, color, text!("{} {}", vendor(d.vendor), class(d.class, d.subclass)).as_str());
        }
        f.label(x, h - u(60), px(24), Regular, GREY, "Tab: back");
    } else {
        let (lw, lh) = gfx::picture_size(LOGO);
        let tw = u(320);
        let top = h / 9;
        f.picture((w - tw) / 2, top, LOGO, tw as usize);
        let mut y = top + tw * lh as i32 / lw as i32 + u(38);
        f.label_centered(y, px(64), Semibold, WHITE, "Reimei");
        y += u(138);
        if games.is_empty() {
            f.label_centered(y, px(28), Regular, GREY, "No games on this disk yet.");
        }
        for (i, &g) in games.iter().enumerate() {
            row(&mut f, unit, y, title(app_name(g)).as_str(), i == selected);
            y += u(96);
        }
        let gpu = s.pci[..s.pci_count as usize].iter().find(|d| d.class == 3);
        let line = text!("{}   ·   {} cores   ·   {} MiB   ·   {}×{}", cpu, s.cores, s.mem_total >> 20, s.screen_width, s.screen_height);
        f.label_centered(h - u(150), px(24), Regular, GREY, line.as_str());
        if let Some(d) = gpu {
            let line = text!("Graphics card {:04x}:{:04x} ({}), drawn by the processor for now", d.vendor, d.device, vendor(d.vendor));
            f.label_centered(h - u(112), px(24), Regular, GREY, line.as_str());
        }
        f.label_centered(h - u(62), px(24), Regular, GREY, "Up / Down: choose      Enter: play      F12 in a game: back here      Tab: this PC");
    }
    let before = s.shown.load(SeqCst);
    f.present();
    gfx::wait_shown(before, time::now() + time::from_us(500_000));
}

fn main() {
    let s = shared();
    let games: [usize; 16] = core::array::from_fn(|i| i);
    let mut list = [0usize; 16];
    let mut n = 0;
    for &g in games.iter().take(s.app_count as usize) {
        if g != s.app as usize && app_name(g) != "autorun" {
            list[n] = g;
            n += 1;
        }
    }
    let games = &list[..n];
    let (mut selected, mut system) = (0usize, false);
    let mut events = input::Events::new();
    // Mostly text and drawn only when something changes: use every pixel.
    gfx::full_resolution(true);
    draw(games, selected, system);
    log!("home: ready");
    loop {
        events.wait(0);
        let mut changed = false;
        while let Some(e) = events.poll() {
            if e.kind != EV_KEY || e.value != 1 {
                continue;
            }
            changed = true;
            match e.code as u8 {
                key::UP | key::W if selected > 0 => selected -= 1,
                key::DOWN | key::S if selected + 1 < n => selected += 1,
                key::TAB => system = !system,
                key::ENTER | key::SPACE if !system && n > 0 => reimei_sdk::launch(games[selected]),
                _ => {}
            }
        }
        if changed {
            draw(games, selected, system);
        }
    }
}
reimei_sdk::entry!(main);
