// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! How much stack the running thread has left, and a typed refusal before a deep
//! recursion overflows it.
//!
//! | Operation | Items |
//! |---|---|
//! | overwrite the stack that work used (`core` only) | [`cover_stack`], [`covered`] |
//! | ask before a descent | [`check_margin`], [`is_low`], [`MARGIN_BYTES`] |
//! | measure what is left | [`remaining`], [`try_remaining`], [`stack_pointer`] |
//! | refuse in a walk that cannot return an error | [`walk`], [`walk_with_cause`], [`walk_is_low`] |
//! | keep stack for a recursion that does not ask | [`reserve`], [`widen`], [`reserved`], [`scoped`] |
//! | run a closure on a stack of a stated size | [`on_stack`], [`on_stack_scoped`] |
//! | state the stack that a host switched to | [`replace_floor`], [`replace_context`], [`Context::on_floor`] |
//! | bound a recursion by a count of levels | [`Context::on_depth`], [`level`] |
//!
//! Exhausting the stack is not an error anywhere: natively the process aborts, and on
//! `wasm32-unknown-unknown` the shadow stack runs below its floor and traps with the
//! instance's memory in an unknown state. A bound on how deeply a request may nest does
//! not bound the stack handling it needs — a level of one construct can cost a hundred
//! times a level of another, and the thread it runs on may be small — so a recursion
//! measures the stack actually left at every entry and refuses, typed, when less than
//! [`MARGIN_BYTES`] remain.
//!
//! ```
//! # #[cfg(feature = "std")]
//! # {
//! use thin_rust_stack::{MarginRefusal, check_margin, on_stack};
//!
//! fn height(levels: u64) -> Result<u64, MarginRefusal> {
//!     check_margin()?;
//!     if levels == 0 { Ok(0) } else { Ok(1 + height(levels - 1)?) }
//! }
//!
//! // On a stack of a stated size, a shallow recursion answers and an endless one refuses.
//! assert_eq!(on_stack(1 << 20, || height(10))?, Ok(10));
//! assert_eq!(on_stack(1 << 20, || height(u64::MAX))?, Err(MarginRefusal::Exhausted));
//! # }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! The default feature `std` provides all of this: it needs the standard library, for
//! state kept per thread and for threads. Without it the crate links `core` only, has no
//! dependency and provides [`cover_stack`] and [`covered`], which overwrite the stack
//! that secret work used. The crate reads no environment variable. Natively [`on_stack`]
//! and [`on_stack_scoped`] start a new thread, and [`on_stack_local`] switches the stack
//! inside the calling thread on the targets that it names.
//!
//! # The floor
//!
//! "Stack left" is the current stack pointer minus the lowest address the stack may
//! reach — the *floor* — for the stack the thread is running on. Every supported target
//! has a downward-growing stack.
//!
//! * **`wasm32`**: the stack is the shadow stack in linear memory, and its pointer is the
//!   address of any address-taken local ([`stack_pointer`]). The floor is a thread-local
//!   whose default is the low end of the module's own shadow stack. Every `wasm32` target
//!   rustc ships links with `--stack-first`, which makes the shadow stack the first region
//!   of linear memory, so that low end is address 0 — running below it wraps the pointer
//!   and traps. The linker records it as the symbol `__stack_low`; this crate has no
//!   `unsafe` code on `wasm32` and cannot name a linker symbol, so a host that can
//!   installs the symbol's value with [`replace_floor`] when its instance starts, which
//!   also covers a module linked with the stack elsewhere.
//!   Neither `__data_end` nor `__heap_base` says where the stack *ends*, and the first
//!   pointer observed is the stack's top, not its floor. A host that runs work on a
//!   stack of its own, such as a heap-allocated region for each suspended job,
//!   installs that stack's context with [`replace_context`]
//!   whenever it switches onto it and puts the previous context back whenever it switches
//!   away (see [Switching contexts](#switching-contexts)).
//! * **Linux with the GNU C library on x86-64 and little-endian 64-bit Arm, macOS on
//!   64-bit Arm, and Windows on x86-64 with the MSVC ABI**: the floor is the
//!   current thread's stack limit, as the operating system reports it through `pthread_getattr_np`,
//!   `pthread_get_stackaddr_np` with `pthread_get_stacksize_np`, or
//!   `GetCurrentThreadStackLimits`. A successful read is
//!   cached per thread in the same thread-local, so a check costs one thread-local load
//!   and one comparison. A pointer below a cached operating-system floor triggers a
//!   new read, as the thread may be running on a different stack. A host that switches
//!   to a stack above the cached floor installs its own context rather than relying on
//!   that detection.
//! * **Every other native target** — Linux with another C library, macOS on x86-64, Windows
//!   with the GNU ABI or on another processor, Android, iOS, the BSD systems and the rest — has
//!   no call here. A thread knows the floor that
//!   [`on_stack`] derives from its request (see there for what a GNU target takes from it) or that a host installs, and otherwise takes a
//!   [budget counted in levels](#a-budget-counted-in-levels).
//! * **An installed floor**, from [`Context::on_floor`], is authoritative for
//!   that context: a pointer below it has no space left, even if the physical mapping
//!   is larger. This is how [`on_stack`] enforces the requested size.
//! * **A floor that cannot be read** is a failure, never a floor of `0`: on a thread whose
//!   limit the operating system will not report (a failed call, or a target where the
//!   crate makes none) [`try_remaining`] returns the typed [`FloorError`], and every other
//!   measurement is conservative — [`remaining`] is `0`, [`is_low`] is `true`, [`reserve`]
//!   keeps nothing and [`widen`] keeps nothing — so a guard refuses instead of going
//!   unguarded. Nothing is cached from a failed read: the next check asks again, so a
//!   thread that failed under memory pressure measures normally once a read succeeds.
//!
//! # A budget counted in levels
//!
//! Where the floor cannot be read and no host has installed one, every check refuses. A
//! caller that knows how many levels its recursion may take installs that number
//! with [`Context::on_depth`] and opens a [`level`] at each entry. The same checks then
//! admit that many nested levels and refuse the next one. The number holds on every
//! target. Where the floor is known the margin holds as well, and the first bound that is
//! reached refuses.
//!
//! On `wasm32` the count also serves a recursion whose frames hold little on the shadow
//! stack. Such frames fill the engine's own call stack, which no check can measure, before
//! the shadow stack runs low, and the engine then ends the call with an error.
//!
//! ```
//! # #[cfg(feature = "std")]
//! # {
//! use thin_rust_stack::{Context, MarginRefusal, check_margin, level, replace_context};
//!
//! fn height(levels: u64) -> Result<u64, MarginRefusal> {
//!     let _level = level();
//!     check_margin()?;
//!     if levels == 0 { Ok(0) } else { Ok(1 + height(levels - 1)?) }
//! }
//!
//! let caller = replace_context(Context::on_depth(64));
//! assert_eq!(height(63), Ok(63));
//! assert_eq!(height(u64::MAX), Err(MarginRefusal::Exhausted));
//! replace_context(caller);
//! # }
//! ```
//!
//! The count protects only a recursion that opens levels. A recursion inside a level that
//! opens none of its own is not counted, and the number must leave room for it.
//!
//! # The margin
//!
//! A check refuses when less than [`MARGIN_BYTES`] remain, so the margin must hold the
//! deepest chain of frames any guarded path can push *between two checks*, plus the
//! non-recursive work that runs after the last one. See [`MARGIN_BYTES`] for the measured
//! figures.
//!
//! # Walk scopes
//!
//! A recursion that has an error channel refuses by returning an error when [`is_low`]
//! says so. One that has none — an infallible analysis, substitution or copy over a tree
//! whose height nothing but the stack bounds — runs inside a [`walk`] scope instead: each
//! level asks [`walk_is_low`], the first that finds the margin gone latches the refusal in
//! the scope and installs [`EXHAUSTED`] so every later check refuses at once, and the
//! scope discards whatever the walk built and reports the refusal. Which scope is open,
//! and what it latched, is per-context state kept beside the floor.
//!
//! # Switching contexts
//!
//! The floor, the walk-scope state, the reserves and the budget of levels together are a
//! [`Context`]: everything this crate
//! keeps for the computation running on the thread. A host that runs several
//! computations on one thread and switches between them *before any has returned* — it
//! suspends a job in the middle and runs another until the first resumes — swaps the whole
//! context with [`replace_context`] at every switch. Swapping the floor alone is not
//! enough: a job suspended inside a walk scope would leave that scope open for whatever
//! ran next, whose own walks would latch their refusals in it — handing a placeholder to a
//! caller with no scope to discard it, and leaving [`EXHAUSTED`] installed on a context
//! that never refused — and two jobs closing their scopes in the order they happen to be
//! resumed, rather than the reverse of the order they opened them, would leave each
//! other's scope state behind.
//!
//! # Unsafe code
//!
//! The private `platform` module is the only one that may contain unsafe code. It declares
//! and calls the functions that report a thread's stack bounds on the systems named above.
//! On the targets that [`on_stack_local`] names it also maps a stack with a guard page and
//! calls one function with the stack pointer on it. [`on_stack_scoped`] does the same
//! task on a new thread without unsafe code, for a computation that is `Send`.
//! A build for any other target, WebAssembly included, has none, and its checks measure
//! against a floor that is installed or derived, or count levels.

#![deny(unsafe_code)]
#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(all(feature = "std", not(target_arch = "wasm32")))]
#[cfg_attr(
    all(
        not(target_family = "wasm"),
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
    ),
    expect(
        unsafe_code,
        reason = "a read of the stack bounds of the thread, and a switch to a mapped stack, each in place of a new thread: each block carries its proof"
    )
)]
mod platform;

mod cover;
#[cfg(feature = "std")]
mod thread;

pub use cover::{cover_stack, covered};
#[cfg(feature = "std")]
pub use thread::*;
