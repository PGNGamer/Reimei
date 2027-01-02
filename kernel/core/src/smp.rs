//! Starting the other processor cores.
use crate::sched::{self, PerCpu, KSTACK};
use crate::{apic, arch, cpu, log, paging};
use core::arch::global_asm;
use core::sync::atomic::Ordering::Relaxed;

// Copied to a page below 1 MiB. A core wakes here in 16-bit mode and climbs to
// 64-bit mode; ebx holds the page's address the whole way, so the code runs
// wherever the page is.
global_asm!(
    r#"
.section .text
.global ap_tramp_start
.global ap_tramp_end
.code16
ap_tramp_start:
    cli
    cld
    xorl %ebx, %ebx
    movw %cs, %bx
    shll $4, %ebx
    movw %cs, %ax
    movw %ax, %ds
    movw %ax, %ss
    movw $0xFF0, %sp
    leal (tr_gdt - ap_tramp_start)(%ebx), %eax
    movl %eax, (tr_gdtr - ap_tramp_start + 2)
    lgdtl (tr_gdtr - ap_tramp_start)
    movl %cr0, %eax
    orl $1, %eax
    movl %eax, %cr0
    pushl $0x08
    leal (tr_pm - ap_tramp_start)(%ebx), %eax
    pushl %eax
    lretl
.code32
tr_pm:
    movw $0x10, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %ss
    leal 0xFF0(%ebx), %esp
    movl %cr4, %eax
    orl $0x620, %eax
    movl %eax, %cr4
    movl (tr_cr3 - ap_tramp_start)(%ebx), %eax
    movl %eax, %cr3
    movl $0xC0000080, %ecx
    rdmsr
    orl $0x901, %eax
    wrmsr
    movl %cr0, %eax
    orl $0x80010022, %eax
    andl $0xFFFFFFF3, %eax
    movl %eax, %cr0
    pushl $0x18
    leal (tr_lm - ap_tramp_start)(%ebx), %eax
    pushl %eax
    lretl
.code64
tr_lm:
    movl %ebx, %ebx
    movq (tr_stack - ap_tramp_start)(%rbx), %rsp
    movq (tr_arg - ap_tramp_start)(%rbx), %rdi
    movq (tr_entry - ap_tramp_start)(%rbx), %rax
    callq *%rax
    ud2
.balign 8
tr_gdtr:
    .word 31
    .long 0
.balign 8
tr_gdt:
    .quad 0
    .quad 0x00CF9A000000FFFF
    .quad 0x00CF92000000FFFF
    .quad 0x00AF9A000000FFFF
tr_cr3:
    .quad 0
tr_stack:
    .quad 0
tr_arg:
    .quad 0
tr_entry:
    .quad 0
ap_tramp_end:
"#,
    options(att_syntax)
);

extern "C" {
    static ap_tramp_start: u8;
    static ap_tramp_end: u8;
    static tr_cr3: u8;
}

extern "sysv64" fn ap_main(c: u64) -> ! {
    let c = c as *mut PerCpu;
    unsafe {
        cpu::init_features();
        arch::init_cpu(c);
        apic::init_cpu();
        (*c).online.store(true, Relaxed);
        sched::idle()
    }
}

pub unsafe fn start(a: &apic::Acpi, page: u64) {
    let me = apic::id();
    if page == 0 {
        log!("no low memory for starting other cores");
        return;
    }
    let start = &raw const ap_tramp_start as usize;
    let len = &raw const ap_tramp_end as usize - start;
    let vars = (page as usize + (&raw const tr_cr3 as usize - start)) as *mut u64;
    let mut next = 1;
    for &apic_id in a.lapics[..a.n].iter().filter(|&&i| i != me) {
        if next as usize >= sched::MAX_CPUS {
            break;
        }
        let stack = alloc::alloc::alloc(core::alloc::Layout::from_size_align_unchecked(KSTACK, 16));
        if stack.is_null() {
            break;
        }
        let c = sched::new_cpu(next, stack as u64 + KSTACK as u64);
        (*c).apic_id = apic_id;
        core::ptr::copy_nonoverlapping(start as *const u8, page as *mut u8, len);
        vars.write_unaligned(paging::kernel_root());
        vars.add(1).write_unaligned(stack as u64 + KSTACK as u64);
        vars.add(2).write_unaligned(c as u64);
        vars.add(3).write_unaligned(ap_main as *const () as usize as u64);
        apic::start_core(apic_id, page);
        let mut waited = 0;
        while !(*c).online.load(Relaxed) && waited < 2000 {
            cpu::delay_us(500);
            waited += 1;
        }
        if (*c).online.load(Relaxed) {
            next += 1;
            sched::NCPU.store(next, Relaxed);
        } else {
            log!("core with id {} did not start", apic_id);
        }
    }
}
