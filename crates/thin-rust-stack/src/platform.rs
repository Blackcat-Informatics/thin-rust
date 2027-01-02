// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The calling thread's stack bounds, read from the operating system: the only
//! module of the crate allowed `unsafe`. The caller caches a successful read per
//! thread and asks again after a failed one.
//!
//! [`stack_floor`] returns the lowest address the calling thread's stack may reach — the
//! value the thread module caches as the thread-local floor — or the [`FloorError`] that
//! says why it cannot: the target has no call here ([`FloorError::Unsupported`]), or
//! the call failed ([`FloorError::Read`], naming the call and the code it returned). A
//! failure is never turned into a floor: see the documentation of the crate.
//!
//! * **Linux with the GNU C library, x86-64 and little-endian 64-bit Arm**:
//!   `pthread_getattr_np` fills a `pthread_attr_t` for the calling thread, and
//!   `pthread_attr_getstack` reads the low end of the stack it describes out of that.
//! * **macOS on 64-bit Arm**: `pthread_get_stackaddr_np` reports the stack's *high* end and
//!   `pthread_get_stacksize_np` its size; the low end is their difference.
//! * **Windows on x86-64 with the MSVC ABI**: `GetCurrentThreadStackLimits` reports
//!   the low and high bounds directly.
//! * Every other target — Linux with another C library, macOS on x86-64, Windows with the
//!   GNU ABI or on another processor, Android, iOS, the BSD systems and any other — declares
//!   no function and has no unsafe code: [`stack_floor`] returns
//!   [`FloorError::Unsupported`] and the crate takes its base path, as `wasm32` does.
//!
//! A hosted job runs the tests of this module for each system, processor and ABI in the list.
//!
//! Every call here reads the *calling* thread's own bounds through its own `pthread_t` (or,
//! on Windows, no handle at all), so none of it reaches across threads; none of it is safe
//! to call from a signal handler, but nothing in this crate ever is.
//!
//! # The declarations
//!
//! The crate declares the functions itself. Each declaration stands beside the documented
//! one:
//!
//! | Documented | Declared | Read in |
//! | --- | --- | --- |
//! | `int pthread_attr_init(pthread_attr_t *)` | `(*mut PthreadAttr) -> c_int` | `pthread.h` of the GNU C library |
//! | `int pthread_attr_destroy(pthread_attr_t *)` | `(*mut PthreadAttr) -> c_int` | the same |
//! | `pthread_t pthread_self(void)`, with `typedef unsigned long int pthread_t` | `() -> c_ulong` | the same, and `bits/pthreadtypes.h` |
//! | `int pthread_getattr_np(pthread_t, pthread_attr_t *)` | `(c_ulong, *mut PthreadAttr) -> c_int` | `pthread.h` |
//! | `int pthread_attr_getstack(const pthread_attr_t *, void **, size_t *)` | `(*const PthreadAttr, *mut *mut c_void, *mut usize) -> c_int` | `pthread.h` |
//! | `pthread_t pthread_self(void)`, where `pthread_t` points to an opaque structure | `() -> *mut c_void` | `pthread/pthread.h` of Apple's `libpthread` |
//! | `void *pthread_get_stackaddr_np(pthread_t)` | `(*mut c_void) -> *mut c_void` | the same |
//! | `size_t pthread_get_stacksize_np(pthread_t)` | `(*mut c_void) -> usize` | the same |
//! | `VOID GetCurrentThreadStackLimits(PULONG_PTR, PULONG_PTR)`, `WINAPI`, in `Kernel32.dll` | `extern "system" (*mut usize, *mut usize)` | the Windows documentation of `processthreadsapi.h` |
//!
//! # A segment and the switch to it
//!
//! [`Segment`] maps a stack of a stated size with an inaccessible page at its low end,
//! and [`Segment::run`] calls a function with the stack pointer at its high end. It
//! exists on Linux with the GNU C library on x86-64 and little-endian 64-bit Arm, and on
//! macOS on 64-bit Arm. Every other target has no segment, and the caller refuses.
//!
//! | Documented | Declared | Read in |
//! | --- | --- | --- |
//! | `void *mmap(void *, size_t, int, int, int, off_t)` | `(*mut c_void, usize, c_int, c_int, c_int, i64) -> *mut c_void` | POSIX.1-2017, `sys/mman.h`; `off_t` has 64 bits on these targets |
//! | `int mprotect(void *, size_t, int)` | `(*mut c_void, usize, c_int) -> c_int` | the same |
//! | `int munmap(void *, size_t)` | `(*mut c_void, usize) -> c_int` | the same |
//! | `long sysconf(int)` | `(c_int) -> c_long` | POSIX.1-2017, `unistd.h` |
//!
//! | Constant | Linux | macOS | Read in |
//! | --- | --- | --- | --- |
//! | `PROT_NONE`, `PROT_READ`, `PROT_WRITE` | 0, 1, 2 | 0, 1, 2 | `bits/mman-linux.h`; `sys/mman.h` of the macOS SDK |
//! | `MAP_PRIVATE` | 2 | 2 | the same |
//! | `MAP_ANONYMOUS`, `MAP_ANON` | 0x20 | 0x1000 | the same |
//! | `MAP_STACK` | 0x20000 | none | `bits/mman-map-flags-generic.h` |
//! | `_SC_PAGESIZE` | 30 | 29 | `bits/confname.h`; `unistd.h` of the macOS SDK |

#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    target_pointer_width = "64",
    any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_endian = "little")
    )
))]
use core::mem::MaybeUninit;

use crate::FloorError;

/// The functions of the GNU C library.
#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    target_pointer_width = "64",
    any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_endian = "little")
    )
))]
mod c {
    use core::ffi::{c_int, c_ulong, c_void};
    use core::mem::MaybeUninit;

    /// Storage for the opaque `pthread_attr_t`: 128 bytes, aligned to 16.
    ///
    /// | Target | Size | Alignment | Read in |
    /// | --- | --- | --- | --- |
    /// | x86-64 | 56 | 8 | `bits/pthreadtypes-arch.h`, `bits/pthreadtypes.h` |
    /// | 64-bit Arm | 64 | 8 | `sysdeps/aarch64/nptl/bits/pthreadtypes-arch.h`, `bits/pthreadtypes.h` |
    ///
    /// The alignment is that of `long`, a member of the union. The initialising function
    /// clears `__SIZEOF_PTHREAD_ATTR_T` bytes, the whole type, and a test measures them.
    ///
    /// The library writes fewer bytes than the storage holds. The words are `MaybeUninit`,
    /// so a value of this type is valid with the rest unwritten.
    #[repr(C, align(16))]
    pub(super) struct PthreadAttr {
        /// The bytes of the library, which nothing here reads.
        _opaque: [MaybeUninit<u64>; 16],
    }

    // SAFETY: each signature is the documented one of the table above, on targets where
    // `size_t` is `usize`. `PthreadAttr` is larger and more strictly aligned than
    // `pthread_attr_t`. The standard library links the C library on these targets.
    unsafe extern "C" {
        pub(super) fn pthread_attr_init(attr: *mut PthreadAttr) -> c_int;
        pub(super) fn pthread_attr_destroy(attr: *mut PthreadAttr) -> c_int;
        pub(super) fn pthread_self() -> c_ulong;
        pub(super) fn pthread_getattr_np(thread: c_ulong, attr: *mut PthreadAttr) -> c_int;
        pub(super) fn pthread_attr_getstack(
            attr: *const PthreadAttr,
            stack_addr: *mut *mut c_void,
            stack_size: *mut usize,
        ) -> c_int;
    }
}

/// The functions of the system library of macOS.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod c {
    use core::ffi::c_void;

    // SAFETY: each signature is the documented one of the table above, on targets where
    // `size_t` is `usize`. A `pthread_t` is a pointer that nothing here follows. The
    // standard library links the system library on this target.
    unsafe extern "C" {
        pub(super) fn pthread_self() -> *mut c_void;
        pub(super) fn pthread_get_stackaddr_np(thread: *mut c_void) -> *mut c_void;
        pub(super) fn pthread_get_stacksize_np(thread: *mut c_void) -> usize;
    }
}

/// The function of the Windows kernel library.
#[cfg(all(
    windows,
    target_env = "msvc",
    target_vendor = "pc",
    target_arch = "x86_64"
))]
mod c {
    #[link(name = "kernel32")]
    // SAFETY: the signature is the documented one of the table above. `ULONG_PTR` is an
    // unsigned integer of the width of a pointer, which is `usize`, and `WINAPI` is the
    // convention `system`.
    unsafe extern "system" {
        pub(super) fn GetCurrentThreadStackLimits(low: *mut usize, high: *mut usize);
    }
}

/// The lowest address the calling thread's stack may reach, or the [`FloorError`] naming the call
/// that failed.
#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    target_pointer_width = "64",
    any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_endian = "little")
    )
))]
pub(crate) fn stack_floor() -> Result<usize, FloorError> {
    // SAFETY: `attr` is a plain-old-data struct with no destructor of its own, so holding
    // it uninitialized until `pthread_attr_init` fills it in is sound; every path below
    // runs `pthread_attr_destroy` on it exactly once, after `pthread_attr_init` succeeded,
    // before returning. `pthread_self` cannot fail, and `pthread_getattr_np` /
    // `pthread_attr_getstack` only ever write through the pointers this function passes,
    // which all name locals it owns. A `PthreadAttr` is valid with any of its bytes
    // unwritten, so `assume_init` holds for the ones the library leaves alone.
    unsafe {
        let mut attr = MaybeUninit::<c::PthreadAttr>::uninit();
        let status = c::pthread_attr_init(attr.as_mut_ptr());
        if status != 0 {
            return Err(FloorError::Read {
                call: "pthread_attr_init",
                code: status,
            });
        }
        let mut attr = attr.assume_init();
        let mut stack_addr: *mut core::ffi::c_void = core::ptr::null_mut();
        let mut stack_size: usize = 0;
        let status = c::pthread_getattr_np(c::pthread_self(), &raw mut attr);
        let floor = if status != 0 {
            Err(FloorError::Read {
                call: "pthread_getattr_np",
                code: status,
            })
        } else {
            let status =
                c::pthread_attr_getstack(&raw const attr, &raw mut stack_addr, &raw mut stack_size);
            if status == 0 {
                Ok(stack_addr as usize)
            } else {
                Err(FloorError::Read {
                    call: "pthread_attr_getstack",
                    code: status,
                })
            }
        };
        c::pthread_attr_destroy(&raw mut attr);
        floor
    }
}

/// The lowest address the calling thread's stack may reach.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the read can fail on another target"
)]
pub(crate) fn stack_floor() -> Result<usize, FloorError> {
    // SAFETY: both calls take the calling thread's own `pthread_t`, which `pthread_self`
    // always returns successfully, and return their result by value rather than writing
    // through a pointer, so there is nothing here for either call to leave uninitialized.
    unsafe {
        let thread = c::pthread_self();
        let top = c::pthread_get_stackaddr_np(thread) as usize;
        let size = c::pthread_get_stacksize_np(thread);
        Ok(top.saturating_sub(size))
    }
}

/// The lowest address the calling thread's stack may reach.
#[cfg(all(
    windows,
    target_env = "msvc",
    target_vendor = "pc",
    target_arch = "x86_64"
))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the read can fail on another target"
)]
pub(crate) fn stack_floor() -> Result<usize, FloorError> {
    let mut low: usize = 0;
    let mut high: usize = 0;
    // SAFETY: both out-parameters are plain `usize` locals this function owns and holds
    // for the whole call; `GetCurrentThreadStackLimits` writes through them and nothing
    // else, and reports the calling thread's own limits, so it cannot fail.
    unsafe {
        c::GetCurrentThreadStackLimits(&raw mut low, &raw mut high);
    }
    let _ = high;
    Ok(low)
}

/// [`FloorError::Unsupported`]: no hosted job runs the tests of this crate on this
/// target, so it declares no call and there is no floor to read.
#[cfg(not(any(
    all(
        target_os = "linux",
        target_env = "gnu",
        target_pointer_width = "64",
        any(
            target_arch = "x86_64",
            all(target_arch = "aarch64", target_endian = "little")
        )
    ),
    all(target_os = "macos", target_arch = "aarch64"),
    all(
        windows,
        target_env = "msvc",
        target_vendor = "pc",
        target_arch = "x86_64"
    )
)))]
pub(crate) fn stack_floor() -> Result<usize, FloorError> {
    Err(FloorError::Unsupported)
}

#[cfg(any(
    all(
        target_os = "linux",
        target_env = "gnu",
        target_pointer_width = "64",
        any(
            target_arch = "x86_64",
            all(target_arch = "aarch64", target_endian = "little")
        )
    ),
    all(target_os = "macos", target_arch = "aarch64")
))]
pub(crate) use segment::{Segment, SegmentError};

/// A mapped stack and the switch of the stack pointer to it.
#[cfg(any(
    all(
        target_os = "linux",
        target_env = "gnu",
        target_pointer_width = "64",
        any(
            target_arch = "x86_64",
            all(target_arch = "aarch64", target_endian = "little")
        )
    ),
    all(target_os = "macos", target_arch = "aarch64")
))]
mod segment {
    use core::ffi::{c_int, c_long, c_void};

    const PROT_NONE: c_int = 0;
    const PROT_READ: c_int = 1;
    const PROT_WRITE: c_int = 2;
    const MAP_PRIVATE: c_int = 2;
    #[cfg(target_os = "linux")]
    const MAP_ANONYMOUS: c_int = 0x20;
    #[cfg(target_os = "macos")]
    const MAP_ANONYMOUS: c_int = 0x1000;
    #[cfg(target_os = "linux")]
    const MAP_STACK: c_int = 0x2_0000;
    #[cfg(target_os = "macos")]
    const MAP_STACK: c_int = 0;
    #[cfg(target_os = "linux")]
    const SC_PAGESIZE: c_int = 30;
    #[cfg(target_os = "macos")]
    const SC_PAGESIZE: c_int = 29;

    // SAFETY: each signature is the documented one of the table of the module, on targets
    // where `size_t` is `usize` and `off_t` has 64 bits. The standard library links the C
    // library on these targets.
    unsafe extern "C" {
        fn mmap(
            addr: *mut c_void,
            len: usize,
            prot: c_int,
            flags: c_int,
            fd: c_int,
            offset: i64,
        ) -> *mut c_void;
        fn mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int;
        fn munmap(addr: *mut c_void, len: usize) -> c_int;
        fn sysconf(name: c_int) -> c_long;
    }

    /// Why no segment was mapped.
    pub(crate) enum SegmentError {
        /// The size with its guard page does not fit the address range.
        TooLarge,
        /// The system refused the mapping or the protection of the guard page.
        System(std::io::Error),
    }

    /// A mapping that serves as a stack: an inaccessible guard at its low end, and above
    /// it at least the bytes that were asked for. Dropping it unmaps it.
    pub(crate) struct Segment {
        base: *mut c_void,
        len: usize,
        guard: usize,
    }

    impl Segment {
        /// Maps a stack of at least `bytes`, rounded up to whole pages, above one guard
        /// page.
        pub(crate) fn map(bytes: usize) -> Result<Self, SegmentError> {
            // SAFETY: `sysconf` reads a constant of the system and writes nothing.
            let page = unsafe { sysconf(SC_PAGESIZE) };
            let page = usize::try_from(page)
                .ok()
                .filter(|page| page.is_power_of_two())
                .ok_or_else(|| SegmentError::System(std::io::Error::last_os_error()))?;
            // A stack of no bytes has one page, so that the call of the entry has room.
            let len = bytes
                .max(1)
                .checked_next_multiple_of(page)
                .and_then(|stack| stack.checked_add(page))
                .filter(|len| isize::try_from(*len).is_ok())
                .ok_or(SegmentError::TooLarge)?;
            // SAFETY: an anonymous private mapping at an address of the system's choice
            // touches no memory that exists. The result is checked before any use.
            let base = unsafe {
                mmap(
                    core::ptr::null_mut(),
                    len,
                    PROT_READ | PROT_WRITE,
                    MAP_PRIVATE | MAP_ANONYMOUS | MAP_STACK,
                    -1,
                    0,
                )
            };
            if base.addr() == usize::MAX {
                return Err(SegmentError::System(std::io::Error::last_os_error()));
            }
            let segment = Self {
                base,
                len,
                guard: page,
            };
            // SAFETY: the first page of the mapping made above belongs to this value and
            // holds nothing yet. If the call fails, dropping `segment` unmaps it.
            if unsafe { mprotect(base, page, PROT_NONE) } != 0 {
                return Err(SegmentError::System(std::io::Error::last_os_error()));
            }
            Ok(segment)
        }

        /// The lowest address that the stack may reach: the end of the guard.
        pub(crate) fn floor(&self) -> usize {
            self.base.addr() + self.guard
        }

        /// Calls `body` with the stack pointer at the high end of the segment, and returns
        /// on the stack of the caller when `body` has returned.
        ///
        /// `body` must not unwind: a panic that leaves it aborts the process, since the
        /// entry is an `extern "C"` function.
        pub(crate) fn run(&self, body: &mut dyn FnMut()) {
            /// Calls the closure that `data` points to.
            extern "C" fn enter(data: *mut c_void) {
                // SAFETY: `run` passes a pointer to its own `body`, a `&mut dyn FnMut()`
                // that lives until the switch returns, and nothing else holds it meanwhile.
                let body = unsafe { &mut *data.cast::<&mut dyn FnMut()>() };
                body();
            }

            let mut body = body;
            let data: *mut c_void = (&raw mut body).cast();
            // A mapping ends on a page boundary, so the address is aligned to 16 bytes, as
            // both calling conventions require at a call.
            let top = self.base.addr() + self.len;
            // SAFETY: `top` is the high end of a mapping that this value owns, is writable
            // above its guard and is used by nothing else. The size of the frames of
            // `body` is not known here, so the inaccessible page at the low end of the
            // mapping bounds them: a frame that probes the stack as it grows faults on
            // that page before it writes below the mapping. `enter` takes `data` by the
            // C calling convention and does not unwind, and `data` points to `body`,
            // which lives until the call returns.
            unsafe { switch(top, enter, data) }
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[unsafe(naked)]
    /// Calls `entry(data)` with the stack pointer at `top`, and returns on the stack of the
    /// caller.
    ///
    /// The frame keeps the stack pointer of the caller in the frame pointer and states the
    /// frame of the caller from that register, so a walk of the frames, as a backtrace
    /// makes, passes from the new stack to the stack of the caller.
    ///
    /// # Safety
    /// `top` is aligned to 16 bytes and is the high end of writable memory that nothing
    /// else uses. That memory has room for every frame that `entry` makes, or ends in an
    /// inaccessible page that a frame reaches before it writes below the memory. `entry`
    /// returns and does not unwind.
    unsafe extern "C" fn switch(top: usize, entry: extern "C" fn(*mut c_void), data: *mut c_void) {
        // The frame pointer is saved and restored, the stack pointer comes back from it,
        // and the System V convention passes the three arguments in `rdi`, `rsi` and
        // `rdx`. The stack pointer is `top` at the call, so it is aligned as the
        // convention requires.
        core::arch::naked_asm!(
            ".cfi_startproc",
            "push rbp",
            ".cfi_adjust_cfa_offset 8",
            ".cfi_rel_offset rbp, 0",
            "mov rbp, rsp",
            ".cfi_def_cfa_register rbp",
            "mov rsp, rdi",
            "mov rdi, rdx",
            "call rsi",
            "mov rsp, rbp",
            ".cfi_def_cfa_register rsp",
            "pop rbp",
            ".cfi_adjust_cfa_offset -8",
            ".cfi_restore rbp",
            "ret",
            ".cfi_endproc",
        )
    }

    #[cfg(target_arch = "aarch64")]
    #[unsafe(naked)]
    /// Calls `entry(data)` with the stack pointer at `top`, and returns on the stack of the
    /// caller.
    ///
    /// The frame keeps the stack pointer of the caller in the frame pointer and states the
    /// frame of the caller from that register, so a walk of the frames, as a backtrace
    /// makes, passes from the new stack to the stack of the caller.
    ///
    /// # Safety
    /// `top` is aligned to 16 bytes and is the high end of writable memory that nothing
    /// else uses. That memory has room for every frame that `entry` makes, or ends in an
    /// inaccessible page that a frame reaches before it writes below the memory. `entry`
    /// returns and does not unwind.
    unsafe extern "C" fn switch(top: usize, entry: extern "C" fn(*mut c_void), data: *mut c_void) {
        // The frame pointer and the link register are saved and restored, the stack
        // pointer comes back from the frame pointer, and the procedure call standard
        // passes the three arguments in `x0`, `x1` and `x2`.
        core::arch::naked_asm!(
            ".cfi_startproc",
            "stp x29, x30, [sp, -16]!",
            ".cfi_adjust_cfa_offset 16",
            ".cfi_rel_offset x29, 0",
            ".cfi_rel_offset x30, 8",
            "mov x29, sp",
            ".cfi_def_cfa_register x29",
            "mov sp, x0",
            "mov x0, x2",
            "blr x1",
            "mov sp, x29",
            ".cfi_def_cfa_register sp",
            "ldp x29, x30, [sp], 16",
            ".cfi_adjust_cfa_offset -16",
            ".cfi_restore x29",
            ".cfi_restore x30",
            "ret",
            ".cfi_endproc",
        )
    }

    impl Drop for Segment {
        fn drop(&mut self) {
            // SAFETY: the range is the whole mapping that `map` made, it is unmapped once,
            // and no frame runs on it: `run` has returned.
            unsafe {
                munmap(self.base, self.len);
            }
        }
    }
}

/// Tests exercised only where [`stack_floor`] is expected to read a real bound — the same
/// target set the implementations above are gated on — so they fail on a target this
/// module has a call for, and are absent (nothing to assert) everywhere else.
#[cfg(all(
    test,
    any(
        all(
            target_os = "linux",
            target_env = "gnu",
            target_pointer_width = "64",
            any(
                target_arch = "x86_64",
                all(target_arch = "aarch64", target_endian = "little")
            )
        ),
        all(target_os = "macos", target_arch = "aarch64"),
        all(
            windows,
            target_env = "msvc",
            target_vendor = "pc",
            target_arch = "x86_64"
        )
    )
))]
mod tests {
    use super::stack_floor;
    use crate::stack_pointer;
    use crate::thread::tests::deeper;

    /// A supported platform reads a floor: `Ok`, strictly below the stack pointer near
    /// the thread's entry point (so the headroom above it is positive), and nowhere near
    /// the enormous figure a floor of `0` (or another wrong, tiny value) would produce —
    /// the libc may hand a thread more than the size it asked for, but never orders of
    /// magnitude more.
    #[test]
    fn stack_floor_is_ok_and_bounds_positive_headroom() {
        const BYTES: usize = 2 * 1024 * 1024;
        let (sp, floor) =
            crate::on_stack(BYTES, || (stack_pointer(), stack_floor())).expect("spawn");
        let floor = floor.expect("a supported platform reads a floor");
        assert!(floor < sp, "floor {floor:#x} below sp {sp:#x}");
        let headroom = sp - floor;
        assert!(headroom > 0, "positive headroom");
        assert!(
            headroom < BYTES * 4,
            "{headroom} bytes of headroom in a {BYTES}-byte thread — a floor near 0 would \
             report far more"
        );
    }

    /// The floor names a fixed point of the thread's stack, not the calling frame: read
    /// again sixteen 4 KiB frames deeper, it is unchanged, so the headroom computed from it
    /// has fallen by what those frames used.
    #[test]
    fn stack_floor_is_fixed_so_headroom_falls_with_depth() {
        let (top_floor, top_sp, deep_floor, deep_sp) = crate::on_stack(2 * 1024 * 1024, || {
            let top = (stack_floor(), stack_pointer());
            let (deep_floor, deep_sp) = deeper(16, &|| (stack_floor(), stack_pointer()));
            (top.0, top.1, deep_floor, deep_sp)
        })
        .expect("spawn");
        assert_eq!(
            top_floor, deep_floor,
            "the floor belongs to the thread, not the frame that read it"
        );
        let floor = top_floor.expect("a supported platform reads a floor");
        let top_headroom = top_sp - floor;
        let deep_headroom = deep_sp - floor;
        assert!(
            deep_headroom < top_headroom,
            "{deep_headroom} bytes deep, {top_headroom} at the top"
        );
        let used = top_headroom - deep_headroom;
        assert!(
            (16 * 4096..16 * 4096 + 32 * 1024).contains(&used),
            "sixteen 4 KiB frames used {used} bytes"
        );
    }

    /// Two threads spawned with different `stack_size`s each report a floor within a sane
    /// range of what they asked for — proof the figure tracks the thread's own request
    /// rather than, say, always answering the main thread's or a fixed guess.
    #[test]
    fn stack_floor_tracks_a_thread_s_requested_stack_size() {
        for bytes in [512 * 1024, 3 * 1024 * 1024] {
            let (sp, floor) =
                crate::on_stack(bytes, || (stack_pointer(), stack_floor())).expect("spawn");
            let floor = floor.expect("a supported platform reads a floor");
            let headroom = sp - floor;
            assert!(
                (bytes.saturating_sub(64 * 1024)..bytes * 4).contains(&headroom),
                "{headroom} bytes of headroom in a thread with a request of {bytes}"
            );
        }
    }

    /// The storage holds the `pthread_attr_t` of the C library that runs the test. The
    /// initialising function clears the whole type, so the bytes it writes over two
    /// different patterns are the bytes of the type: a byte that keeps the first pattern by
    /// chance changes under the second. Every call works inside a larger arena, so a type
    /// larger than the storage fails here instead of writing past it. The bounds
    /// read do not depend on the pattern, so the library reads no byte it did not write.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_storage_is_larger_than_the_attribute_type_of_the_library() {
        use super::c;

        /// The bytes of the storage that must stay untouched behind the type.
        const SPARE: usize = 64;
        const TYPE: usize = if cfg!(target_arch = "x86_64") { 56 } else { 64 };

        #[repr(C, align(16))]
        struct Arena([u8; 1024]);

        let mut cleared = 0;
        let mut written = 0;
        let mut bounds = Vec::new();
        for pattern in [0x55, 0xAA] {
            let end = |arena: &Arena| {
                let last = arena.0.iter().rposition(|&byte| byte != pattern);
                last.map_or(0, |last| last + 1)
            };
            let mut arena = Arena([pattern; 1024]);
            // SAFETY: the pointer names 1,024 initialised bytes that this frame owns,
            // aligned as the storage is, and the function writes one `pthread_attr_t`.
            let status = unsafe { c::pthread_attr_init((&raw mut arena).cast()) };
            assert_eq!(status, 0);
            cleared = cleared.max(end(&arena));
            // SAFETY: as above, with the attributes that the call above initialised and the
            // calling thread's own identifier.
            let status = unsafe {
                let thread = c::pthread_self();
                c::pthread_getattr_np(thread, (&raw mut arena).cast())
            };
            assert_eq!(status, 0);
            let mut stack_addr = core::ptr::null_mut();
            let mut stack_size = 0_usize;
            // SAFETY: the attributes are filled in, and both results go to locals.
            let status = unsafe {
                c::pthread_attr_getstack(
                    (&raw const arena).cast(),
                    &raw mut stack_addr,
                    &raw mut stack_size,
                )
            };
            assert_eq!(status, 0);
            bounds.push((stack_addr as usize, stack_size));
            written = written.max(end(&arena));
            // SAFETY: the attributes were initialised once and are destroyed once.
            let status = unsafe { c::pthread_attr_destroy((&raw mut arena).cast()) };
            assert_eq!(status, 0);
            written = written.max(end(&arena));
        }
        let storage = size_of::<c::PthreadAttr>();
        assert_eq!(cleared, TYPE, "the size of `pthread_attr_t`");
        assert_eq!(written, TYPE, "no call writes past the type");
        assert!(written + SPARE <= storage, "{written} of {storage} bytes");
        assert_eq!(bounds[0], bounds[1]);
        assert_eq!(Ok(bounds[0].0), stack_floor());
    }
}
