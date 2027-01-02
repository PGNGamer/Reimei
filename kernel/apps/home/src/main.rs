//! The Reimei home screen: pick a game and play. Uses no CPU time while idle.
#![no_std]
#![no_main]

use core::sync::atomic::Ordering::SeqCst;
use reimei_sdk::abi::{key, EV_KEY};
use reimei_sdk::gfx::{self, Frame};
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

fn draw(games: &[usize], selected: usize, system: bool) {
    let s = shared();
    let mut f = gfx::frame();
    background(&mut f);
    let big = if f.w >= 1100 { 2 } else { 1 };
    let (w, h) = (f.w as i32, f.h as i32);

    if system {
        f.text(40, 30, big * 2, WHITE, "This PC");
        let cpu = core::str::from_utf8(&s.cpu_name).unwrap_or("").trim_matches(|c: char| c == '\0' || c == ' ');
        let mut y = 30 + 48 * big as i32;
        let lines = [
            text!("Processor   {}", cpu),
            text!("Cores       {} ({} for games, 1 for the system)", s.cores, s.game_cores),
            text!("Memory      {} MiB, {} MiB free", s.mem_total >> 20, s.mem_free.load(SeqCst) >> 20),
            text!("Screen      {}x{}, games drawn at {}x{}", s.screen_width, s.screen_height, s.width, s.height),
            text!("Clock       {} MHz", s.tsc_hz / 1_000_000),
        ];
        for l in &lines {
            f.text(40, y, big, PALE, l.as_str());
            y += 20 * big as i32;
        }
        y += 12;
        f.text(40, y, big, WHITE, "Devices found");
        y += 22 * big as i32;
        let rows = ((h - y - 40) / (17 * big as i32)).max(1) as usize;
        for (i, d) in s.pci[..s.pci_count as usize].iter().enumerate() {
            let (col, row) = (i / rows, i % rows);
            let l = text!("{:04x}:{:04x}  {} {}", d.vendor, d.device, vendor(d.vendor), class(d.class, d.subclass));
            let color = if d.class == 3 { WHITE } else { GREY };
            f.text(40 + col as i32 * (w / 2 - 40), y + row as i32 * 17 * big as i32, big, color, l.as_str());
        }
        f.text(40, h - 30, 1, GREY, "Tab: back");
    } else {
        let (lw, lh) = gfx::picture_size(LOGO);
        let shrink = if f.w >= 1100 { 2 } else { 3 };
        let (lw, lh) = ((lw / shrink) as i32, (lh / shrink) as i32);
        let top = h / 9;
        f.picture((w - lw) / 2, top, LOGO, shrink);
        f.text_centered(top + lh + 18, big * 2, WHITE, "REIMEI");
        let mut y = top + lh + 18 + 32 * big as i32 * 2 + 10;
        let (tw, th) = (360 * big as i32, 34 * big as i32);
        if games.is_empty() {
            f.text_centered(y, big, GREY, "No games on this disk yet.");
        }
        for (i, &g) in games.iter().enumerate() {
            let x = (w - tw) / 2;
            if i == selected {
                f.rect(x - 3, y - 3, tw + 6, th + 6, BLUE);
            }
            f.rect(x, y, tw, th, PANEL);
            f.text(x + 16, y + (th - 16 * big as i32) / 2, big, if i == selected { WHITE } else { GREY }, title(app_name(g)).as_str());
            if i == selected {
                f.text(x + tw - 16 - 40 * big as i32, y + (th - 16 * big as i32) / 2, big, PALE, "Enter");
            }
            y += th + 12;
        }
        let cpu = core::str::from_utf8(&s.cpu_name).unwrap_or("").trim_matches(|c: char| c == '\0' || c == ' ');
        let gpu = s.pci[..s.pci_count as usize].iter().find(|d| d.class == 3);
        let line = text!("{}   {} cores   {} MiB   {}x{}", cpu, s.cores, s.mem_total >> 20, s.screen_width, s.screen_height);
        f.text_centered(h - 74, 1, GREY, line.as_str());
        if let Some(d) = gpu {
            let line = text!("Graphics card {:04x}:{:04x} ({}), drawn by the processor for now", d.vendor, d.device, vendor(d.vendor));
            f.text_centered(h - 54, 1, GREY, line.as_str());
        }
        f.text_centered(h - 30, 1, GREY, "Up / Down: choose    Enter: play    F12 in a game: back here    Tab: this PC");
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
