//! Interrupt and system call entry, and the thread switch.
use crate::cpu;
use crate::sched::{self, PerCpu};
use core::arch::{asm, global_asm};

pub const V_TIMER: u64 = 0x40;
pub const V_RESCHED: u64 = 0x41;
pub const V_KBD: u64 = 0x42;
pub const V_MOUSE: u64 = 0x43;
pub const V_USB: u64 = 0x44;
pub const V_SOUND: u64 = 0x45;
pub const V_SPURIOUS: u64 = 0xFF;

pub const KCODE: u64 = 0x08;
pub const UDATA: u64 = 0x18 | 3;
pub const UCODE: u64 = 0x20 | 3;

// 256 entry points, 16 bytes apart: push an error code where the CPU pushes
// none, push the vector number, and join the common path.
global_asm!(
    r#"
.section .text
.balign 16
.global isr_table
isr_table:
.set i, 0
.rept 256
.balign 16
.if (i == 8) || ((i >= 10) && (i <= 14)) || (i == 17) || (i == 21) || (i == 29) || (i == 30)
.else
pushq $0
.endif
pushq $i
jmp isr_common
.set i, i + 1
.endr
"#,
    options(att_syntax)
);

// Vector registers are saved here, at interrupt entry, rather than in the
// thread switch. A switch that a thread asks for through a system call then
// costs no vector save at all; only a thread that is actually interrupted pays.
global_asm!(
    r#"
.section .text
.global isr_common
isr_common:
    test byte ptr [rsp + 24], 3
    jz 2f
    swapgs
2:  push rax
    push rcx
    push rdx
    push rbx
    push rbp
    push rsi
    push rdi
    push r8
    push r9
    push r10
    push r11
    push r12
    push r13
    push r14
    push r15
    mov rbp, rsp
    sub rsp, 1024
    and rsp, -64
    cmp byte ptr [rip + {xs}], 0
    je 3f
    xor eax, eax
    mov [rsp + 512], rax
    mov [rsp + 520], rax
    mov [rsp + 528], rax
    mov [rsp + 536], rax
    mov [rsp + 544], rax
    mov [rsp + 552], rax
    mov [rsp + 560], rax
    mov [rsp + 568], rax
    mov eax, 7
    xor edx, edx
    xsave64 [rsp]
    jmp 4f
3:  fxsave64 [rsp]
4:  mov rdi, rbp
    cld
    call {handler}
    cmp byte ptr [rip + {xs}], 0
    je 5f
    mov eax, 7
    xor edx, edx
    xrstor64 [rsp]
    jmp 6f
5:  fxrstor64 [rsp]
6:  mov rsp, rbp
    pop r15
    pop r14
    pop r13
    pop r12
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdi
    pop rsi
    pop rbp
    pop rbx
    pop rdx
    pop rcx
    pop rax
    test byte ptr [rsp + 24], 3
    jz 7f
    swapgs
7:  add rsp, 16
    iretq

// rax = call number, rdi rsi rdx r10 = arguments. Interrupts stay off.
.global syscall_entry
syscall_entry:
    swapgs
    mov gs:[8], rsp
    mov rsp, gs:[0]
    push qword ptr gs:[8]
    push r11
    push rcx
    push rbp
    mov rcx, r10
    mov r8, rax
    call {sys}
    pop rbp
    pop rcx
    pop r11
    xor edi, edi
    xor esi, esi
    xor edx, edx
    xor r8d, r8d
    xor r9d, r9d
    xor r10d, r10d
    pop rsp
    swapgs
    sysretq

// switch_context(save_sp: *mut u64, next_sp: u64)
.global switch_context
switch_context:
    push rbp
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp, 8
    stmxcsr [rsp]
    fnstcw [rsp + 4]
    mov [rdi], rsp
    mov rsp, rsi
    ldmxcsr [rsp]
    fldcw [rsp + 4]
    add rsp, 8
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    pop rbp
    ret

// First code a new thread runs: r12 = entry, r13 = argument.
.global thread_start
thread_start:
    call {finish}
    mov rdi, r13
    call r12
    ud2
"#,
    xs = sym cpu::XSAVE_ON,
    handler = sym interrupt_handler,
    sys = sym crate::user::syscall,
    finish = sym sched::finish_switch,
);

extern "C" {
    static isr_table: u8;
    fn syscall_entry();
    pub fn thread_start();
}
extern "sysv64" {
    pub fn switch_context(save_sp: *mut u64, next_sp: u64);
}

#[repr(C)]
pub struct Frame {
    pub r15: u64,
    pub r14: u64,
    pub r13: u64,
    pub r12: u64,
    pub r11: u64,
    pub r10: u64,
    pub r9: u64,
    pub r8: u64,
    pub rdi: u64,
    pub rsi: u64,
    pub rbp: u64,
    pub rbx: u64,
    pub rdx: u64,
    pub rcx: u64,
    pub rax: u64,
    pub vector: u64,
    pub err: u64,
    pub rip: u64,
    pub cs: u64,
    pub rflags: u64,
    pub rsp: u64,
    pub ss: u64,
}

#[repr(C, packed)]
pub struct Tss {
    pub r0: u32,
    pub rsp0: u64,
    pub rsp12: [u64; 2],
    pub r1: u64,
    pub ist: [u64; 7],
    pub r2: u64,
    pub r3: u16,
    pub iomap: u16,
}
#[repr(C, packed)]
struct TablePtr {
    limit: u16,
    base: u64,
}

static IDT: crate::sync::Global<[[u64; 2]; 256]> = crate::sync::Global::new();

pub unsafe fn init_idt() {
    let mut idt = [[0u64; 2]; 256];
    let base = &isr_table as *const u8 as u64;
    for (i, e) in idt.iter_mut().enumerate() {
        let a = base + 16 * i as u64;
        let ist = if i == 8 { 1 } else { 0 }; // double fault gets its own stack
        *e = [a & 0xFFFF | KCODE << 16 | ist << 32 | 0x8E << 40 | (a >> 16 & 0xFFFF) << 48, a >> 32];
    }
    IDT.set(idt);
}

/// Segments, task state, interrupt table and system call entry for this core.
pub unsafe fn init_cpu(c: *mut PerCpu) {
    let tss = &raw const (*c).tss as u64;
    (*c).gdt = [
        0,
        0x00AF_9A00_0000_FFFF, // kernel code
        0x00CF_9200_0000_FFFF, // kernel data
        0x00CF_F200_0000_FFFF, // game data
        0x00AF_FA00_0000_FFFF, // game code
        0x67 | (tss & 0xFF_FFFF) << 16 | 0x89 << 40 | (tss >> 24 & 0xFF) << 56,
        tss >> 32,
    ];
    let gdt = TablePtr { limit: 55, base: &raw const (*c).gdt as u64 };
    let idt = TablePtr { limit: 4095, base: IDT.get().as_ptr() as u64 };
    asm!(
        "lgdt [{g}]",
        "push 0x08",
        "lea {t}, [rip + 2f]",
        "push {t}",
        "retfq",
        "2:",
        "mov ax, 0x10",
        "mov ds, ax",
        "mov es, ax",
        "mov ss, ax",
        "xor eax, eax",
        "mov fs, ax",
        "mov gs, ax",
        "mov ax, 0x28",
        "ltr ax",
        "lidt [{i}]",
        g = in(reg) &gdt,
        i = in(reg) &idt,
        t = out(reg) _,
        out("rax") _,
    );
    cpu::wrmsr(0xC000_0101, c as u64); // GS base: this core's data, while in the kernel
    cpu::wrmsr(0xC000_0102, 0);
    cpu::wrmsr(0xC000_0081, 0x08 << 32 | 0x10 << 48);
    cpu::wrmsr(0xC000_0082, syscall_entry as *const () as usize as u64);
    cpu::wrmsr(0xC000_0084, 0x4_7700);
}

extern "sysv64" fn interrupt_handler(f: &mut Frame) {
    let from_user = f.cs & 3 == 3;
    unsafe {
        match f.vector {
            0..=31 => {
                if from_user {
                    crate::user::fault(f)
                }
                let cr2: u64;
                asm!("mov {}, cr2", out(reg) cr2);
                panic!(
                    "kernel fault {} (error {:#x}) at {:#x}, address {:#x}",
                    f.vector, f.err, f.rip, cr2
                );
            }
            V_TIMER => (*sched::percpu()).armed = u64::MAX,
            V_KBD | V_MOUSE => crate::input::irq(),
            V_USB => crate::usb::irq(),
            V_SOUND => crate::sound::irq(),
            V_SPURIOUS => return,
            _ => {}
        }
        crate::apic::eoi();
        sched::tick(from_user);
    }
}
