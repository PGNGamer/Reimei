//! Runs Windows programs (.exe) and installs Windows packages (.msi).
//!
//! A Windows program is ordinary x86-64 code in a different file format that
//! expects Windows' functions around it. This program loads that format and
//! supplies the functions, written for Reimei from the published interfaces;
//! nothing from Windows or Wine is used. The program runs directly on the
//! processor, in the same user mode as any Reimei game.
#![no_std]
#![no_main]
#![allow(non_snake_case, clippy::missing_safety_doc, clippy::too_many_arguments, static_mut_refs)]
#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_transmute_annotations)]

extern crate alloc;

mod advapi;
mod cab;
mod console;
mod crt;
mod cxx;
mod gdi;
mod heap;
mod kernel32;
mod math;
mod msi;
mod obj;
mod pe;
mod printf;
mod seh;
mod stdio;
mod thread;
mod user;
mod util;
mod vm;
mod winfs;

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use reimei_sdk::gfx;
use reimei_sdk::{input, log, shared, sync::Mutex, time};

/// One Windows function this program supplies.
pub struct Export(pub &'static str, pub *const ());
unsafe impl Sync for Export {}

/// Define functions with Windows' calling convention and list them by name.
#[macro_export]
macro_rules! api {
    ($($name:ident ( $($a:ident : $t:ty),* $(,)? ) $(-> $r:ty)? $b:block)*) => {
        $(pub unsafe extern "win64" fn $name($($a: $t),*) $(-> $r)? $b)*
        pub static EXPORTS: &[$crate::Export] = &[$($crate::Export(stringify!($name), $name as *const ())),*];
    };
}
/// The same for functions with a variable number of arguments. The body gets a
/// pointer to all arguments, 8 bytes each.
#[macro_export]
macro_rules! variadic {
    ($($name:ident ( $a:ident ) -> $r:ty $b:block)*) => {
        mod body {
            use super::*;
            $(pub unsafe extern "win64" fn $name($a: *const u64) -> $r $b)*
        }
        $(#[unsafe(naked)]
        pub unsafe extern "win64" fn $name() {
            core::arch::naked_asm!(
                "mov [rsp + 8], rcx", "mov [rsp + 16], rdx", "mov [rsp + 24], r8", "mov [rsp + 32], r9",
                "lea rcx, [rsp + 8]", "sub rsp, 40", "call {f}", "add rsp, 40", "ret", f = sym body::$name)
        })*
        pub static VARIADIC: &[$crate::Export] = &[$($crate::Export(stringify!($name), $name as *const ())),*];
    };
}

static BACK: u32 = 0x0B1526;
const WHITE: u32 = 0xF2F6FA;
const GREY: u32 = 0x8C9CB3;
const BLUE: u32 = 0x1E9BE0;

pub struct Program {
    /// Path in the file store.
    pub path: String,
    pub args: String,
    /// Started by the automated test: never wait for a key.
    pub auto: bool,
}
pub static PROGRAM: Mutex<Program> = Mutex::new(Program { path: String::new(), args: String::new(), auto: false });

/// Break text into lines that fit.
pub fn wrap(text: &str, cols: usize) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.split('\n') {
        let mut cur = String::new();
        for word in line.split(' ') {
            let mut word = word;
            if !cur.is_empty() && cur.len() + 1 + word.len() > cols {
                out.push(core::mem::take(&mut cur));
            }
            while word.len() > cols {
                let at = (1..=cols).rev().find(|&i| word.is_char_boundary(i)).unwrap_or(word.len());
                out.push(word[..at].to_string());
                word = &word[at..];
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(word);
        }
        out.push(cur);
    }
    out
}

/// A full page with a title, text and a last line.
pub fn page(title: &str, text: &str, foot: &str) {
    user::stop_drawing();
    let mut f = gfx::frame();
    f.clear(BACK);
    let big = if f.w >= 1100 { 2 } else { 1 };
    f.rect(0, 0, f.w as i32, 4, BLUE);
    let cols = (f.w - 80) / (8 * big);
    let mut y = 40;
    for l in wrap(title, cols) {
        f.text(40, y, big, WHITE, &l);
        y += 20 * big as i32;
    }
    y += 16;
    for l in wrap(text, (f.w - 80) / (8 * big.max(1))) {
        f.text(40, y, big, GREY, &l);
        y += 18 * big as i32;
    }
    let h = f.h as i32;
    f.text(40, h - 40, 1, WHITE, foot);
    f.present();
}
pub fn wait_key() {
    if PROGRAM.lock().auto {
        return;
    }
    let mut ev = input::Events::new();
    loop {
        ev.wait(0);
        while let Some(e) = ev.poll() {
            if e.kind == reimei_sdk::abi::EV_KEY && e.value == 1 && matches!(e.code, 0x1C | 0x39 | 0x01 | 0x9C) {
                return;
            }
        }
    }
}
/// Tell the person why this cannot go on, and go back to the home screen.
pub fn stop(title: &str, text: &str, code: i64) -> ! {
    log!("windows: stopped: {}", title);
    for l in text.split('\n') {
        log!("windows:   {}", l);
    }
    page(title, text, "Enter: back to Reimei");
    wait_key();
    advapi::save_registry();
    reimei_sdk::exit(code)
}

fn main() {
    let s = shared();
    let raw = &s.args[..(s.args_len as usize).min(s.args.len())];
    let mut parts = raw.splitn(2, |&b| b == 0);
    let path = String::from_utf8_lossy(parts.next().unwrap_or(&[])).to_string();
    let args = String::from_utf8_lossy(parts.next().unwrap_or(&[])).to_string();
    let args = args.trim_end_matches('\0').trim().to_string();
    if path.is_empty() {
        stop("Nothing to run", "This part of Reimei runs Windows programs. Choose one on the home screen.", 1);
    }
    let name = winfs::file_name(&path).to_string();
    let auto = name.to_ascii_lowercase().starts_with("autorun.");
    *PROGRAM.lock() = Program { path: path.clone(), args: args.clone(), auto };
    for d in ["c/windows/system32", "c/windows/temp", "c/program files", "c/users/player/appdata/roaming", "c/users/player/appdata/local/temp", "c/users/player/documents", "c/programdata"] {
        let _ = reimei_sdk::files::make_folders(d);
    }
    log!("windows: {} {}", path, args);
    let _ = time::now();
    if name.to_ascii_lowercase().ends_with(".msi") {
        msi::run(&path, &args);
    }
    unsafe { thread::run_main(pe::start) }
}
reimei_sdk::entry!(main);
