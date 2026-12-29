//! A program that can start no other, whatever it is told to: the ground under a second Claude Code that is asked for its commands
//! (ADR-0119, [[EXP-20261229-92dmrt]]). It can still become another, as a script that starts it does.

use std::io;

/// Has the program that this process becomes start none, nor any that it becomes in turn. To be called between fork and exec: it is a
/// system call or two and takes no memory. Where it fails nothing is to be started.
#[cfg(target_os = "macos")]
pub(crate) fn alone() -> io::Result<()> {
    // The limit is one of the user's processes together, of which there are more already; it does not hold for root.
    // SAFETY: plain system calls, on a value of ours.
    let limited = unsafe {
        libc::geteuid() != 0 && libc::setrlimit(libc::RLIMIT_NPROC, &libc::rlimit { rlim_cur: 1, rlim_max: 1 }) == 0
    };
    limited.then_some(()).ok_or_else(|| io::Error::from_raw_os_error(libc::EPERM))
}

/// There that limit counts threads, without which Claude Code does not run: so a filter of its system calls.
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
pub(crate) fn alone() -> io::Result<()> {
    let filter = libc::sock_fprog { len: FILTER.len() as u16, filter: FILTER.as_ptr().cast_mut() };
    // SAFETY: plain system calls; the kernel copies the filter, and does not write to it.
    let set = unsafe {
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1 as libc::c_ulong, 0, 0, 0) == 0
            && libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER as libc::c_ulong, &filter) == 0
    };
    set.then_some(()).ok_or_else(io::Error::last_os_error)
}

#[cfg(not(any(target_os = "macos", all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))))]
pub(crate) fn alone() -> io::Result<()> {
    Err(io::Error::from_raw_os_error(libc::ENOTSUP))
}

#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
static FILTER: [libc::sock_filter; 17] = {
    use libc::{BPF_ABS, BPF_JEQ, BPF_JGE, BPF_JMP, BPF_JSET, BPF_K, BPF_LD, BPF_RET, BPF_W};
    const fn op(code: u32, k: u32, jt: u8, jf: u8) -> libc::sock_filter {
        libc::sock_filter { code: code as u16, jt, jf, k }
    }
    /// A word of `struct seccomp_data`.
    const fn load(at: u32) -> libc::sock_filter {
        op(BPF_LD | BPF_W | BPF_ABS, at, 0, 0)
    }
    /// Goes on where the word passes the test against `k`, and else passes `over` more.
    const fn unless(test: u32, k: u32, over: u8) -> libc::sock_filter {
        op(BPF_JMP | test | BPF_K, k, 0, over)
    }
    const fn answer(with: u32) -> libc::sock_filter {
        op(BPF_RET | BPF_K, with, 0, 0)
    }
    const fn error(number: i32) -> libc::sock_filter {
        answer(libc::SECCOMP_RET_ERRNO | number as u32)
    }
    const NUMBER: u32 = 0;
    const ARCH: u32 = 4;
    // The low half, as both are little-endian.
    const FIRST_ARGUMENT: u32 = 16;
    #[cfg(target_arch = "x86_64")]
    const OURS: u32 = 0xC000_003E;
    #[cfg(target_arch = "aarch64")]
    const OURS: u32 = 0xC000_00B7;
    // aarch64 has none of the two: a number that no call has.
    #[cfg(target_arch = "x86_64")]
    const FORKS: [u32; 2] = [libc::SYS_fork as u32, libc::SYS_vfork as u32];
    #[cfg(target_arch = "aarch64")]
    const FORKS: [u32; 2] = [u32::MAX; 2];
    [
        load(ARCH),
        op(BPF_JMP | BPF_JEQ | BPF_K, OURS, 1, 0),
        answer(libc::SECCOMP_RET_KILL_PROCESS),
        load(NUMBER),
        // The other numbers of x86_64's own second set.
        unless(BPF_JGE, 0x4000_0000, 1),
        error(libc::ENOSYS),
        // Its flags are behind a pointer, where a filter cannot look; without it libc takes `clone`.
        unless(BPF_JEQ, libc::SYS_clone3 as u32, 1),
        error(libc::ENOSYS),
        unless(BPF_JEQ, FORKS[0], 1),
        error(libc::EAGAIN),
        unless(BPF_JEQ, FORKS[1], 1),
        error(libc::EAGAIN),
        // A thread is none.
        unless(BPF_JEQ, libc::SYS_clone as u32, 3),
        load(FIRST_ARGUMENT),
        op(BPF_JMP | BPF_JSET | BPF_K, libc::CLONE_THREAD as u32, 1, 0),
        error(libc::EAGAIN),
        answer(libc::SECCOMP_RET_ALLOW),
    ]
};
