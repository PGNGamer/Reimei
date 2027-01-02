//! Daybreak: find the five lights in the maze before the sun comes up.
//!
//! A small first-person game drawn entirely by the CPU, written to exercise
//! what the kernel is for: it spreads drawing over every game core, paces its
//! frames with exact sleeps, never waits for the screen, and shows on screen how
//! long a frame takes and how old an input is when its frame appears.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use reimei_sdk::abi::{key, EV_KEY, EV_MOUSE};
use reimei_sdk::math::{cos, floor, sin, sqrt};
use reimei_sdk::sync::{wait, wake};
use reimei_sdk::{gfx, input, log, shared, text, thread, time};

const MAP: [&[u8; 16]; 16] = [
    b"################",
    b"#......#......o#",
    b"#.##...#..##...#",
    b"#.#....#...#...#",
    b"#.#..###...#.#.#",
    b"#...o#.......#.#",
    b"###..#..####.#.#",
    b"#....#..#....#.#",
    b"#.####..#.####.#",
    b"#......o#......#",
    b"#..##########..#",
    b"#..#....o...#..#",
    b"#..#..####..#..#",
    b"#.....#..#....o#",
    b"#..#........#..#",
    b"################",
];
const TEX: usize = 64;
const SECONDS: f32 = 150.0;

fn wall(x: i32, y: i32) -> bool {
    !(0..16).contains(&x) || !(0..16).contains(&y) || MAP[y as usize][x as usize] == b'#'
}
fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^ x >> 16
}
fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r.min(255) << 16 | g.min(255) << 8 | b.min(255)
}
#[inline]
fn shade(c: u32, f: u32) -> u32 {
    ((c & 0xFF00FF) * f >> 8) & 0xFF00FF | ((c & 0x00FF00) * f >> 8) & 0x00FF00
}
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let f = |s: u32| (((a >> s & 255) as f32) * (1.0 - t) + ((b >> s & 255) as f32) * t) as u32;
    rgb(f(16), f(8), f(0))
}

/// Three wall textures, made up on the spot: stone blocks, panels with a
/// glowing strip, and rough rock.
fn textures() -> Vec<u32> {
    let mut t = alloc::vec![0u32; 3 * TEX * TEX];
    for y in 0..TEX {
        for x in 0..TEX {
            let n = hash((x + y * TEX) as u32) % 24;
            let row = y / 16;
            let bx = (x + if row % 2 == 1 { 16 } else { 0 }) % 32;
            let mortar = y % 16 == 0 || bx == 0;
            let tone = 70 + hash(((x + if row % 2 == 1 { 16 } else { 0 }) / 32 + row * 7) as u32) % 40;
            t[y * TEX + x] = if mortar { rgb(28, 34, 48) } else { rgb(tone + n / 2, tone + 14 + n / 2, tone + 44 + n) };
            let strip = (28..36).contains(&y);
            let edge = x % 32 < 2 || y < 2 || y >= TEX - 2;
            t[TEX * TEX + y * TEX + x] = if strip {
                rgb(40 + n, 170 + n * 2, 235)
            } else if edge {
                rgb(22, 28, 40)
            } else {
                rgb(52 + n, 62 + n, 84 + n)
            };
            let r = hash((x / 4 + (y / 4) * 64 + 999) as u32) % 50;
            t[2 * TEX * TEX + y * TEX + x] = rgb(60 + r + n, 56 + r + n, 70 + r + n);
        }
    }
    t
}

#[derive(Clone, Copy, Default)]
struct Column {
    top: i32,
    bot: i32,
    tex0: u32,
    step: u32,
    tx: u16,
    id: u8,
    light: u8,
}

/// What the drawing threads need for one frame. The main thread fills it in,
/// then wakes them; nobody writes while they draw.
struct Scene {
    px: *mut u32,
    w: usize,
    h: usize,
    cols: Vec<Column>,
    sky: Vec<u32>,
    floor: Vec<u32>,
    tex: Vec<u32>,
    threads: usize,
}
struct Shared(UnsafeCell<Scene>);
unsafe impl Sync for Shared {}
static SCENE: Shared = Shared(UnsafeCell::new(Scene {
    px: core::ptr::null_mut(),
    w: 0,
    h: 0,
    cols: Vec::new(),
    sky: Vec::new(),
    floor: Vec::new(),
    tex: Vec::new(),
    threads: 1,
}));
static FRAME_NO: AtomicU32 = AtomicU32::new(0);
static DONE: AtomicU32 = AtomicU32::new(0);

/// Draw one thread's share of the rows.
fn draw_band(part: usize) {
    let s = unsafe { &*SCENE.0.get() };
    let (y0, y1) = (s.h * part / s.threads, s.h * (part + 1) / s.threads);
    for y in y0..y1 {
        let row = unsafe { core::slice::from_raw_parts_mut(s.px.add(y * s.w), s.w) };
        let (sky, floor, yi) = (s.sky[y], s.floor[y], y as i32);
        for (px, c) in row.iter_mut().zip(s.cols.iter()) {
            *px = if yi < c.top {
                sky
            } else if yi >= c.bot {
                floor
            } else {
                let ty = (c.tex0.wrapping_add((yi - c.top) as u32 * c.step) >> 16) as usize & (TEX - 1);
                shade(s.tex[c.id as usize * TEX * TEX + ty * TEX + c.tx as usize], c.light as u32)
            };
        }
    }
}

struct Game {
    x: f32,
    y: f32,
    angle: f32,
    lights: Vec<(f32, f32, bool)>,
    left: f32,
    over: Option<bool>,
}
impl Game {
    fn new() -> Game {
        let mut lights = Vec::new();
        for (y, row) in MAP.iter().enumerate() {
            for (x, &c) in row.iter().enumerate() {
                if c == b'o' {
                    lights.push((x as f32 + 0.5, y as f32 + 0.5, false));
                }
            }
        }
        Game { x: 1.5, y: 1.5, angle: 0.12, lights, left: SECONDS, over: None }
    }
    fn walk(&mut self, dx: f32, dy: f32) {
        let r = 0.22;
        let nx = self.x + dx;
        if !wall(floor(nx + if dx > 0.0 { r } else { -r }) as i32, floor(self.y) as i32) {
            self.x = nx;
        }
        let ny = self.y + dy;
        if !wall(floor(self.x) as i32, floor(ny + if dy > 0.0 { r } else { -r }) as i32) {
            self.y = ny;
        }
    }
}

/// A note to play: pitch in Hz (low 16 bits) and length in ms (next 16 bits).
static NOTE: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
fn note(hz: u32, ms: u32) {
    NOTE.store(ms << 16 | hz, core::sync::atomic::Ordering::SeqCst);
}
/// The sound thread: keeps about 15 ms of sound queued, so a note is heard
/// within about that long of the moment the game asks for it.
fn sound() {
    use reimei_sdk::audio;
    let rate = audio::rate() as f32;
    if rate == 0.0 {
        return;
    }
    let mut out = audio::Out::new();
    let (mut hz, mut left, mut total, mut phase) = (0.0f32, 0u32, 1u32, 0.0f32);
    loop {
        while out.queued() < 720 {
            let mut chunk = [[0i16; 2]; 120];
            for f in chunk.iter_mut() {
                let new = NOTE.swap(0, core::sync::atomic::Ordering::SeqCst);
                if new != 0 {
                    hz = (new & 0xFFFF) as f32;
                    total = (new >> 16) * rate as u32 / 1000;
                    left = total;
                }
                if left > 0 {
                    // A soft bell: the note and its octave, fading out.
                    let fade = left as f32 / total as f32;
                    let v = (sin(phase) + 0.4 * sin(phase * 2.0)) * fade * fade * 9000.0;
                    phase += hz * 6.283_185_5 / rate;
                    if phase > 6.283_185_5 * 64.0 {
                        phase -= 6.283_185_5 * 64.0;
                    }
                    left -= 1;
                    *f = [v as i16, v as i16];
                }
            }
            out.write(&chunk);
        }
        reimei_sdk::time::sleep_us(2000);
    }
}

fn main() {
    reimei_sdk::thread::spawn(sound);
    let sh = shared();
    let (w, h) = (sh.width as usize, sh.height as usize);
    let threads = (sh.game_cores as usize).clamp(1, 8);
    {
        let s = unsafe { &mut *SCENE.0.get() };
        s.w = w;
        s.h = h;
        s.cols = alloc::vec![Column::default(); w];
        s.sky = alloc::vec![0; h];
        s.floor = alloc::vec![0; h];
        s.tex = textures();
        s.threads = threads;
    }
    // One drawing thread per game core; this thread is the first of them.
    for part in 1..threads {
        thread::spawn_on(Some(part), move || {
            let mut seen = 0;
            loop {
                while FRAME_NO.load(SeqCst) == seen {
                    wait(&FRAME_NO, seen, 0);
                }
                seen = FRAME_NO.load(SeqCst);
                draw_band(part);
                DONE.fetch_add(1, SeqCst);
                wake(&DONE, 1);
            }
        });
    }

    let mut g = Game::new();
    let mut events = input::Events::new();
    let mut zbuf = alloc::vec![0f32; w];
    let frame_time = time::hz() / 60;
    let mut next = time::now() + frame_time;
    let mut last = time::now();
    let (mut frames, mut work_sum, mut work_max, mut second) = (0u64, 0u64, 0u64, time::now());
    let (mut fps, mut avg_us, mut max_us, mut lag_us) = (0u64, 0u64, 0u64, 0u64);
    let mut stamp: Option<(u64, u64)> = None; // (input time, time its frame was handed over)
    let (mut reports, mut announced) = (0, false);
    let big = if w >= 1000 { 2 } else { 1 };

    loop {
        let start = time::now();
        let dt = (time::to_us(start - last) as f32 / 1e6).min(0.1);
        last = start;

        // Input.
        let mut newest = None;
        while let Some(e) = events.poll() {
            newest = Some(e.tsc);
            match (e.kind, e.code as u8, e.value) {
                (EV_KEY, key::ESC, 1) => reimei_sdk::exit(0),
                (EV_KEY, key::ENTER, 1) if g.over.is_some() => g = Game::new(),
                (EV_MOUSE, _, dx) => g.angle += dx as f32 * 0.003,
                _ => {}
            }
        }
        if g.over.is_none() {
            let turn = (input::key(key::RIGHT) as i32 - input::key(key::LEFT) as i32) as f32;
            g.angle += turn * 2.4 * dt;
            let (dx, dy) = (cos(g.angle), sin(g.angle));
            let fwd = ((input::key(key::W) || input::key(key::UP)) as i32 - (input::key(key::S) || input::key(key::DOWN)) as i32) as f32;
            let side = (input::key(key::D) as i32 - input::key(key::A) as i32) as f32;
            let speed = if input::key(key::LSHIFT) { 5.0 } else { 3.0 } * dt;
            g.walk((dx * fwd - dy * side) * speed, (dy * fwd + dx * side) * speed);
            g.left -= dt;
            let (px, py) = (g.x, g.y);
            for l in g.lights.iter_mut().filter(|l| !l.2) {
                if (l.0 - px) * (l.0 - px) + (l.1 - py) * (l.1 - py) < 0.3 {
                    l.2 = true;
                    note(880, 350);
                }
            }
            if g.lights.iter().all(|l| l.2) {
                g.over = Some(true);
                note(1320, 900);
            } else if g.left <= 0.0 {
                g.over = Some(false);
                note(165, 900);
            }
        }
        let dawn = (1.0 - g.left / SECONDS).clamp(0.0, 1.0);

        // Cast one ray per screen column.
        let mut f = gfx::frame();
        let s = unsafe { &mut *SCENE.0.get() };
        s.px = f.px.as_mut_ptr();
        let (dx, dy) = (cos(g.angle), sin(g.angle));
        let plane = w as f32 / (2.0 * h as f32);
        let (plx, ply) = (-dy * plane, dx * plane);
        for x in 0..w {
            let cam = 2.0 * x as f32 / w as f32 - 1.0;
            let (rx, ry) = (dx + plx * cam, dy + ply * cam);
            let (mut mx, mut my) = (floor(g.x) as i32, floor(g.y) as i32);
            let (ddx, ddy) = (if rx == 0.0 { 1e30 } else { (1.0 / rx).abs() }, if ry == 0.0 { 1e30 } else { (1.0 / ry).abs() });
            let (sx, mut side_x) = if rx < 0.0 { (-1, (g.x - mx as f32) * ddx) } else { (1, (mx as f32 + 1.0 - g.x) * ddx) };
            let (sy, mut side_y) = if ry < 0.0 { (-1, (g.y - my as f32) * ddy) } else { (1, (my as f32 + 1.0 - g.y) * ddy) };
            let mut ns;
            loop {
                if side_x < side_y {
                    side_x += ddx;
                    mx += sx;
                    ns = false;
                } else {
                    side_y += ddy;
                    my += sy;
                    ns = true;
                }
                if wall(mx, my) {
                    break;
                }
            }
            let dist = (if ns { side_y - ddy } else { side_x - ddx }).max(0.02);
            zbuf[x] = dist;
            let hit = if ns { g.x + dist * rx } else { g.y + dist * ry };
            let height = h as f32 / dist;
            let top = (h as f32 - height) / 2.0;
            let step = TEX as f32 / height;
            let t0 = (top.max(0.0) - top) * step;
            let fog = (1.0 / (1.0 + dist * dist * 0.06)) * if ns { 0.8 } else { 1.0 } * (0.55 + 0.45 * dawn);
            s.cols[x] = Column {
                top: top.max(0.0) as i32,
                bot: ((top + height) as i32).min(h as i32),
                tex0: (t0 * 65536.0) as u32,
                step: (step * 65536.0) as u32,
                tx: ((hit - floor(hit)) * TEX as f32) as u16 & (TEX as u16 - 1),
                id: (hash((mx * 31 + my * 17) as u32) % 3) as u8,
                light: (fog * 255.0) as u8,
            };
        }
        // The sky goes from night to sunrise as time runs out.
        let (night, horizon) = (rgb(4, 8, 22), mix(rgb(14, 26, 60), rgb(255, 150, 70), dawn));
        for y in 0..h / 2 {
            let t = y as f32 / (h / 2) as f32;
            s.sky[y] = mix(mix(night, rgb(40, 90, 170), dawn), horizon, t * t);
        }
        for y in h / 2..h {
            let t = (y - h / 2) as f32 / (h / 2) as f32;
            s.floor[y] = shade(rgb(46, 52, 66), (40.0 + 180.0 * t * (0.6 + 0.4 * dawn)) as u32);
            s.sky[y] = s.floor[y];
        }
        for y in 0..h / 2 {
            s.floor[y] = s.sky[y];
        }

        // Draw: wake the other cores, do this core's share, wait for the rest.
        DONE.store(0, SeqCst);
        FRAME_NO.fetch_add(1, SeqCst);
        wake(&FRAME_NO, u32::MAX);
        draw_band(0);
        loop {
            let d = DONE.load(SeqCst);
            if d as usize >= threads - 1 {
                break;
            }
            wait(&DONE, d, 0);
        }

        // The lights: glowing discs, hidden where a wall is nearer.
        let bob = sin(time::to_us(start) as f32 / 400_000.0) * 0.04;
        for l in g.lights.iter().filter(|l| !l.2) {
            let (ox, oy) = (l.0 - g.x, l.1 - g.y);
            let inv = 1.0 / (plx * dy - dx * ply);
            let tx = inv * (dy * ox - dx * oy);
            let depth = inv * (-ply * ox + plx * oy);
            if depth < 0.15 {
                continue;
            }
            let cx = (w as f32 / 2.0) * (1.0 + tx / depth);
            let r = (h as f32 / depth) * 0.16;
            let cy = h as f32 / 2.0 + (h as f32 / depth) * (0.12 + bob);
            for yy in (cy - r).max(0.0) as i32..((cy + r) as i32).min(h as i32) {
                for xx in (cx - r).max(0.0) as i32..((cx + r) as i32).min(w as i32) {
                    if zbuf[xx as usize] < depth {
                        continue;
                    }
                    let d2 = ((xx as f32 - cx) * (xx as f32 - cx) + (yy as f32 - cy) * (yy as f32 - cy)) / (r * r);
                    if d2 < 1.0 {
                        let a = ((1.0 - sqrt(d2)) * 300.0).min(255.0) as u32;
                        let p = &mut f.px[yy as usize * w + xx as usize];
                        *p = rgb((*p >> 16 & 255) + a, (*p >> 8 & 255) + a * 9 / 10, (*p & 255) + a / 2);
                    }
                }
            }
        }

        // Words on top.
        let found = g.lights.iter().filter(|l| l.2).count();
        f.text(16, 12, big, 0xFFFFFF, text!("Lights {}/{}", found, g.lights.len()).as_str());
        f.text(16, 12 + 18 * big as i32, big, 0xFFD9A0, text!("Sunrise in {}s", g.left.max(0.0) as u32).as_str());
        let stats = [
            text!("{} frames a second", fps),
            text!("frame {}.{} ms, worst {}.{} ms", avg_us / 1000, avg_us % 1000 / 100, max_us / 1000, max_us % 1000 / 100),
            text!("key to screen {}.{} ms", lag_us / 1000, lag_us % 1000 / 100),
            text!("{} cores drawing {}x{}", threads, w, h),
        ];
        for (i, l) in stats.iter().enumerate() {
            f.text(w as i32 - 8 - reimei_sdk::gfx::text_width(1, l.as_str()), 10 + i as i32 * 16, 1, 0x9FE0FF, l.as_str());
        }
        match g.over {
            Some(true) => {
                f.text_centered(h as i32 / 2 - 40, big * 2, 0xFFE9B0, "Daybreak!");
                f.text_centered(h as i32 / 2 + 40, big, 0xFFFFFF, text!("All lights found with {}s to spare. Enter: play again", g.left as u32).as_str());
            }
            Some(false) => {
                f.text_centered(h as i32 / 2 - 40, big * 2, 0xFFB080, "The sun is up");
                f.text_centered(h as i32 / 2 + 40, big, 0xFFFFFF, "Enter: try again");
            }
            None => f.text_centered(h as i32 - 24, 1, 0xB8C4D8, "W A S D: move   arrows or mouse: turn   Shift: run   Esc: home"),
        }

        // How old was the input behind a frame when that frame reached the screen?
        if let Some((t, presented)) = stamp {
            let on_screen = sh.last_shown_tsc.load(SeqCst);
            if on_screen >= presented {
                lag_us = time::to_us(on_screen - t);
                stamp = None;
            }
        }
        if stamp.is_none() {
            stamp = newest.map(|t| (t, time::now()));
        }
        f.present();

        let work = time::now() - start;
        frames += 1;
        work_sum += work;
        work_max = work_max.max(work);
        if !announced {
            announced = true;
            log!("daybreak: ready");
        }
        if time::now() - second >= time::hz() {
            fps = frames * time::hz() / (time::now() - second);
            avg_us = time::to_us(work_sum / frames);
            max_us = time::to_us(work_max);
            reports += 1;
            if reports <= 6 || reports % 10 == 0 {
                log!("daybreak: {} frames a second, frame {} us, worst {} us, key to screen {} us, {} dropped", fps, avg_us, max_us, lag_us, sh.dropped.load(SeqCst));
            }
            (frames, work_sum, work_max, second) = (0, 0, 0, time::now());
        }

        // Start the next frame exactly one sixtieth of a second after this one.
        if time::now() > next {
            next = time::now();
        } else {
            time::sleep_until_exact(next);
        }
        next += frame_time;
    }
}
reimei_sdk::entry!(main);
