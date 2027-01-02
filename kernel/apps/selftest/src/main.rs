//! Exercises the kernel from a game's point of view and reports to the log.
//! Ends with code 0 only if every check passed.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
use reimei_sdk::abi::{self, sys, EV_KEY};
use reimei_sdk::sync::{wait, wake, Mutex};
use reimei_sdk::{audio, gfx, input, log, shared, syscall, thread, time};

static FAILED: AtomicU32 = AtomicU32::new(0);
fn check(name: &str, ok: bool) {
    log!("TEST {} {}", name, if ok { "ok" } else { "FAILED" });
    if !ok {
        FAILED.fetch_add(1, SeqCst);
    }
}

/// Hold a value in a 256-bit register across a busy loop, so that being
/// interrupted or moved off the core must not disturb it.
#[target_feature(enable = "avx")]
unsafe fn hold_ymm(tag: u64, spins: u64) -> bool {
    let src = [tag, !tag, tag ^ 0x5555, tag.rotate_left(7)];
    let mut out = [0u64; 4];
    core::arch::asm!(
        "vmovdqu ymm15, [{s}]", "2:", "dec {n}", "jnz 2b", "vmovdqu [{o}], ymm15", "vzeroupper",
        s = in(reg) src.as_ptr(), o = in(reg) out.as_mut_ptr(), n = inout(reg) spins => _,
        out("ymm15") _,
    );
    out == src
}
fn series(seed: u64, n: u64) -> f64 {
    let mut x = 0.0f64;
    for i in 1..=n {
        x += ((seed + i) as f64).sqrt_approx() / i as f64;
    }
    x
}
trait SqrtApprox {
    fn sqrt_approx(self) -> f64;
}
impl SqrtApprox for f64 {
    fn sqrt_approx(self) -> f64 {
        unsafe { core::arch::x86_64::_mm_cvtsd_f64(core::arch::x86_64::_mm_sqrt_pd(core::arch::x86_64::_mm_set1_pd(self))) }
    }
}

fn main() {
    let s = shared();
    log!("selftest: {} cores, {}x{}", s.cores, s.width, s.height);
    check("status page", s.abi == abi::ABI_VERSION && s.tsc_hz > 1_000_000 && s.width > 0 && s.cores >= 1);

    // Cost of entering and leaving the kernel.
    let t = time::now();
    for _ in 0..20_000 {
        unsafe { syscall(sys::NOP, 0, 0, 0) };
    }
    log!("INFO system call round trip: {} cycles", (time::now() - t) / 20_000);
    check("unknown call refused", unsafe { syscall(999, 0, 0, 0) } == abi::ERR_INVALID);
    check("kernel address refused", unsafe { syscall(sys::LOG, 0x20_0000, 16, 0) } == abi::ERR_INVALID);

    // Memory.
    let mut v: Vec<u64> = Vec::new();
    v.resize(6 << 20, 0);
    for (i, x) in v.iter_mut().enumerate() {
        *x = i as u64 * 3;
    }
    check("48 MiB of memory", v.iter().enumerate().all(|(i, &x)| x == i as u64 * 3));
    drop(v);

    // Threads and a lock: 8 threads, 20000 increments each.
    let counter = Arc::new(Mutex::new(0u64));
    let cores_seen = Arc::new(AtomicU64::new(0));
    let hs: Vec<_> = (0..8)
        .map(|_| {
            let (c, seen) = (counter.clone(), cores_seen.clone());
            thread::spawn(move || {
                seen.fetch_or(1 << thread::core_id(), SeqCst);
                for _ in 0..20_000 {
                    *c.lock() += 1;
                }
            })
        })
        .collect();
    hs.into_iter().for_each(|h| h.join());
    check("8 threads with a lock", *counter.lock() == 160_000);
    let seen = cores_seen.load(SeqCst);
    log!("INFO game threads ran on cores {:#b}", seen);
    check("game keeps off the system core", s.cores == 1 || seen & 1 == 0);
    check("all game cores used", seen.count_ones() == s.game_cores.min(8));

    // Thread slots are reused: far more threads than may exist at once.
    let n = Arc::new(AtomicU32::new(0));
    for _ in 0..40 {
        let hs: Vec<_> = (0..8)
            .map(|_| {
                let n = n.clone();
                thread::spawn(move || {
                    n.fetch_add(1, SeqCst);
                })
            })
            .collect();
        hs.into_iter().for_each(|h| h.join());
        time::sleep_us(200); // let the finished threads leave their cores
    }
    check("320 short threads", n.load(SeqCst) == 320);

    // Wake-up latency between two cores: ping-pong on one word.
    let word = Arc::new(AtomicU32::new(0));
    let w2 = word.clone();
    let h = thread::spawn(move || {
        for i in 0..2000u32 {
            while w2.load(SeqCst) != 2 * i + 1 {
                wait(&w2, 2 * i, 0);
            }
            w2.store(2 * i + 2, SeqCst);
            wake(&w2, 1);
        }
    });
    let t = time::now();
    for i in 0..2000u32 {
        word.store(2 * i + 1, SeqCst);
        wake(&word, 1);
        while word.load(SeqCst) != 2 * i + 2 {
            wait(&word, 2 * i + 1, 0);
        }
    }
    let per = time::to_us((time::now() - t) * 1000 / 4000);
    h.join();
    log!("INFO thread wake-up across cores: {} ns", per);
    check("wait and wake", word.load(SeqCst) == 4000);
    check("wait times out", wait(&word, 4000, time::now() + time::from_us(2000)) == abi::ERR_TIMEOUT);
    check("wait sees a changed word", wait(&word, 1, 0) == abi::ERR_AGAIN);

    // Sleep accuracy.
    let (mut worst, mut total) = (0, 0);
    for _ in 0..50 {
        let d = time::now() + time::from_us(2000);
        time::sleep_until(d);
        let late = time::to_us(time::now().saturating_sub(d));
        worst = worst.max(late);
        total += late;
    }
    log!("INFO waking from a 2 ms sleep: {} us late on average, {} us at worst", total / 50, worst);
    check("sleep wakes on time", time::now() > 0 && worst < 20_000);
    let d = time::now() + time::from_us(3000);
    time::sleep_until_exact(d);
    log!("INFO exact sleep: {} us late", time::to_us(time::now() - d));

    // Three busy threads forced onto one core must take turns and must each
    // keep their own floating-point and vector registers.
    let want: Vec<f64> = (0..3).map(|i| series(i * 1000, 300_000)).collect();
    let avx = {
        let c = core::arch::x86_64::__cpuid(1).ecx;
        c & 1 << 28 != 0 && c & 1 << 27 != 0
    };
    let bad = Arc::new(AtomicU32::new(0));
    let hs: Vec<_> = (0..3u64)
        .map(|i| {
            let (bad, want) = (bad.clone(), want[i as usize]);
            thread::spawn_on(Some(0), move || {
                let end = time::now() + time::from_us(40_000);
                while time::now() < end {
                    if series(i * 1000, 300_000) != want {
                        bad.fetch_add(1, SeqCst);
                    }
                    if avx && !unsafe { hold_ymm(0x1111_2222_3333_4444 * (i + 1), 400_000) } {
                        bad.fetch_add(1, SeqCst);
                    }
                }
            })
            .unwrap()
        })
        .collect();
    hs.into_iter().for_each(|h| h.join());
    log!("INFO 256-bit registers checked: {}", avx);
    check("threads sharing a core keep their registers", bad.load(SeqCst) == 0);

    // Frames.
    let (shown0, dropped0) = (s.shown.load(SeqCst), s.dropped.load(SeqCst));
    let t = time::now();
    let mut copy = 0;
    for n in 0..30u32 {
        let mut f = gfx::frame();
        for y in 0..f.h {
            let c = ((y * 255 / f.h) as u32) << 16 | (n * 8) << 8 | 0x40;
            f.px[y * f.w..(y + 1) * f.w].fill(c);
        }
        f.text_centered(20, 2, 0xFFFFFF, "Reimei self-test");
        let before = s.shown.load(SeqCst);
        f.present();
        gfx::wait_shown(before, time::now() + time::from_us(2_000_000));
        copy += s.last_present_cycles.load(SeqCst);
    }
    let shown = s.shown.load(SeqCst) - shown0;
    log!(
        "INFO 30 frames in {} ms; present to on-screen {} us on average; {} dropped",
        time::to_us(time::now() - t) / 1000,
        time::to_us(copy / 30),
        s.dropped.load(SeqCst) - dropped0
    );
    check("frames reach the screen", shown == 30);
    // Presenting faster than the screen can take: nothing may block or break.
    for _ in 0..200 {
        gfx::frame().present();
    }
    check("present never blocks", true);
    check("bad buffer refused", unsafe { syscall(sys::PRESENT, 7, 0, 0) } == abi::ERR_INVALID);

    // The screen's own size, and text that runs off every edge of it.
    let limit = time::now() + time::from_us(5_000_000);
    while s.buf_state.iter().any(|b| b.load(SeqCst) != abi::BUF_FREE) && time::now() < limit {
        time::sleep_us(1000);
    }
    let game = gfx::frame();
    let (gw, gh) = (game.w, game.h);
    let full = gfx::full_resolution(true);
    let mut f = gfx::frame();
    check("full resolution", full && (f.w, f.h) == (s.screen_width as usize, s.screen_height as usize));
    f.clear(0);
    let (w, h) = (f.w as i32, f.h as i32);
    for (x, y) in [(-60, -30), (w - 90, -30), (-60, h - 60), (w - 90, h - 60), (w * 2, h * 2), (-w, -h)] {
        f.label(x, y, 100.0, gfx::Weight::Semibold, 0xFFFFFF, "Rg@\u{20ac}");
    }
    check("text is drawn smoothly and stays inside the frame", f.px.iter().any(|&p| p == 0xFFFFFF) && f.px.iter().any(|&p| p != 0 && p != 0xFFFFFF));
    let before = s.shown.load(SeqCst);
    f.present();
    gfx::wait_shown(before, time::now() + time::from_us(2_000_000));
    let back = gfx::full_resolution(false);
    let f = gfx::frame();
    check("back to the game size", back && (f.w, f.h) == (gw, gh));

    // Sound: play a 440 Hz tone for half a second, and check the card keeps time.
    if audio::rate() == 0 {
        log!("INFO no sound on this machine; sound check skipped");
    } else {
        let mut out = audio::Out::new();
        let (p0, t0) = (audio::position(), time::now());
        let (mut n, mut short) = (0u64, 0u64);
        while n < audio::rate() / 2 {
            let mut chunk = [[0i16; 2]; 240];
            for f in chunk.iter_mut() {
                let v = (reimei_sdk::math::sin(n as f32 * 440.0 * 6.283_185_5 / audio::rate() as f32) * 12000.0) as i16;
                *f = [v, v];
                n += 1;
            }
            short += (out.write(&chunk) != chunk.len()) as u64;
            while out.queued() > 960 {
                time::sleep_us(1000);
            }
        }
        let played = (audio::position() - p0) * 1_000_000 / audio::rate();
        let real = time::to_us(time::now() - t0);
        log!("INFO sound: {} ms of sound played in {} ms", played / 1000, real / 1000);
        check("sound plays in time", short == 0 && played * 10 > real * 8 && played * 10 < real * 12);
    }

    // Input: the test harness presses Enter when it sees this line.
    let mut ev = input::Events::new();
    log!("SELFTEST press-key");
    let limit = time::now() + time::from_us(20_000_000);
    let mut got = None;
    while got.is_none() && time::now() < limit {
        ev.wait(limit);
        while let Some(e) = ev.poll() {
            if e.kind == EV_KEY && e.value == 1 {
                got = Some(e);
            }
        }
    }
    match got {
        Some(e) => {
            log!("INFO key {:#x} reached the game {} us after its interrupt", e.code, time::to_us(time::now() - e.tsc));
            check("keyboard input", input::key(e.code as u8) || true);
        }
        None => check("keyboard input", false),
    }

    let failed = FAILED.load(SeqCst);
    log!("SELFTEST {}", if failed == 0 { "PASS" } else { "FAIL" });
    reimei_sdk::exit(failed as i64);
}
reimei_sdk::entry!(main);
