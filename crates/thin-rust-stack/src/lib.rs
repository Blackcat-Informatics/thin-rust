// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! How much stack the running thread has left, and a typed refusal before a deep
//! recursion overflows it.
//!
//! | Operation | Items |
//! |---|---|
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
//! # Ok::<(), thin_rust_stack::StackError>(())
//! ```
//!
//! The crate needs the standard library, for state kept per thread and for threads. It
//! has no feature and reads no environment variable. It never switches the stack inside a
//! thread: [`on_stack`] starts a new thread natively.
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
//! A build for any other target, WebAssembly included, has none, and its checks measure
//! against a floor that is installed or derived, or count levels.

#![deny(unsafe_code)]

use core::cell::Cell;
use core::marker::PhantomData;
use std::rc::Rc;

#[cfg(not(target_arch = "wasm32"))]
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
        reason = "one read of the thread's stack bounds in place of a new thread: each block carries its proof"
    )
)]
mod platform;

/// The stack a check requires to be left, in bytes: 128 KiB natively.
///
/// # Derivation
///
/// The margin has to hold the deepest chain of frames any guarded path pushes between
/// two checks, together with the work that runs past the last check before a leaf
/// returns.
///
/// It is set by the most demanding caller measured, an evaluator of nested queries that
/// checks at every recursive entry, so what is left between two checks
/// is one level of one recursion plus the leaf under it. It was measured by lowering the
/// margin and sweeping the size of the thread a request runs on (x86-64, optimization
/// level 3), over 26 request shapes that include every nesting and sibling
/// form the parser admits at its limits:
///
/// * with a 4 or 8 KiB margin (threads of 96 to 704 KiB in 4 KiB steps) some thread
///   sizes abort — the widest interval is the first use of a lazily
///   built index, whose sort needs between 8 and 16 KiB;
/// * with a 16 KiB margin (threads of 32 to 736 KiB in 8 KiB steps, 2,314 runs) every
///   request answers or is the refusal, except on a 32 KiB thread, too small for the
///   walks that run once before the first operator.
///
/// 128 KiB is eight times that widest interval. The rest is room for what the sweeps
/// cannot see: host code a leaf calls, and the derived copy and
/// comparison of nested values up to 128 levels deep (a computation walking deeper
/// ones keeps what they take out of reach with [`reserve`]). It
/// costs a thread little it could have used: a default 2 MiB thread keeps 94% of its
/// stack, and a request refused here needed nearly all of it anyway.
///
/// A caller whose frames between two checks need more than this checks more often, or
/// keeps the difference with [`reserve`].
#[cfg(not(target_arch = "wasm32"))]
pub const MARGIN_BYTES: usize = 128 * 1024;

/// The stack a check requires to be left, in bytes: 64 KiB on `wasm32`.
///
/// # Derivation
///
/// As for the native margin. The same evaluator was measured with the margin lowered to
/// 16 KiB, with its shadow stack painted: 565 requests mixing two nesting forms at a time
/// over four innermost shapes, so the refusal
/// falls at every phase of every level. None trapped; the deepest frame any of them
/// reached was 11,064 bytes above the floor — 5,320 bytes past the point the check
/// refuses at. Only address-taken locals live on the shadow stack, so its levels are
/// smaller than their native twins, and host code (a JavaScript function)
/// runs on the engine's own stack, not on this one.
///
/// 64 KiB is twelve times the measured interval. It leaves 960 KiB of the shadow stack of
/// 1 MiB that the linker gives a module by default. The host engine's own
/// call stack, which this crate cannot read, has a bound of its own: a caller whose frames
/// hold few address-taken locals can reach that one first.
#[cfg(target_arch = "wasm32")]
pub const MARGIN_BYTES: usize = 64 * 1024;

/// A floor that leaves no stack at all: while it is installed, [`remaining`] reports `0`
/// and [`is_low`] is `true` on this thread, whatever the stack pointer.
///
/// For a guard that must stop every further check on the thread at once — a [`walk`]
/// scope latches a refusal this way so the rest of the walk unwinds without computing
/// over the placeholder it left — installed with [`replace_floor`], and replaced by the
/// floor [`replace_floor`] returned once the refusal has been reported.
pub const EXHAUSTED: usize = usize::MAX - 1;

/// The floor's value before anything has been read or installed on this thread.
const UNKNOWN: usize = usize::MAX;

/// Highest effective floor. A reserve must not imitate the unknown marker or a latched
/// walk refusal.
const SATURATED_FLOOR: usize = EXHAUSTED - 1;

/// Where the running context stands with respect to [`walk`] scopes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WalkState {
    /// No scope is open: a walk that runs low has nobody to hand a refusal to, so it
    /// carries on exactly as it would with no guard at all.
    Unscoped,
    /// A scope is open and nothing has refused yet.
    Scoped(Option<FloorError>),
    /// A walk inside the open scope refused at `construct`; the floor it replaced with
    /// [`EXHAUSTED`] is `floor`.
    Refused {
        /// What refused.
        refusal: WalkRefusal,
        /// The floor to put back when the scope closes.
        floor: usize,
    },
}

impl WalkState {
    const fn floor_error(self) -> Option<FloorError> {
        match self {
            Self::Unscoped => None,
            Self::Scoped(inherited) => inherited,
            Self::Refused { refusal, .. } => refusal.cause.floor_error(),
        }
    }
}

/// The levels of a recursion that the running context counts, for a stack whose floor
/// is not known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Depth {
    /// How many nested levels a check admits, or `None` without a budget.
    budget: Option<usize>,
    /// How many [`level`] guards are open.
    open: usize,
}

impl Depth {
    /// No budget and no open level.
    const NONE: Self = Self {
        budget: None,
        open: 0,
    };
}

/// The state of the running context beside its floor.
struct Kept {
    /// The running context's [`WalkState`].
    walk: Cell<WalkState>,
    /// A native context's unreserved installed floor, separate from the
    /// operating system's mapping and from the effective floor.
    #[cfg(not(target_arch = "wasm32"))]
    installed_floor: Cell<Option<usize>>,
    /// The bytes the open [`reserve`] scopes keep above the stack's real floor: `FLOOR`
    /// is the real floor raised by this much, and a floor read again is raised by it too.
    /// `widened` is part of it.
    reserved: Cell<usize>,
    /// How many [`reserve`] scopes are open in the running context.
    scopes: Cell<usize>,
    /// The bytes [`widen`] added to the open scopes, given back when the outermost of
    /// them closes.
    widened: Cell<usize>,
    /// The running context's levels.
    depth: Cell<Depth>,
}

impl Kept {
    /// The state of a thread that has done nothing yet.
    const fn new() -> Self {
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            installed_floor: Cell::new(None),
            walk: Cell::new(WalkState::Unscoped),
            reserved: Cell::new(0),
            scopes: Cell::new(0),
            widened: Cell::new(0),
            depth: Cell::new(Depth::NONE),
        }
    }
}

thread_local! {
    /// The floor of the stack this thread is running on; [`UNKNOWN`] until the first
    /// measurement reads it (or a host installs one with [`replace_floor`]).
    static FLOOR: Cell<usize> = const { Cell::new(UNKNOWN) };
    /// The rest of the running context, in one block so that a switch is one access.
    static KEPT: Kept = const { Kept::new() };
    /// Makes this thread's floor reads fail, as a refused operating-system call does.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    static READ_FAILS: Cell<bool> = const { Cell::new(false) };
}

/// Recover the effective installed floor after a reserve or a walk closes,
/// even when its previous value was clamped or masked by an outer refusal.
#[cfg(not(target_arch = "wasm32"))]
fn installed_effective_floor() -> Option<usize> {
    KEPT.with(|kept| {
        let base = kept.installed_floor.get()?;
        Some(match base.checked_add(kept.reserved.get()) {
            Some(floor) if floor <= SATURATED_FLOOR => floor,
            _ => SATURATED_FLOOR,
        })
    })
}

/// The current stack pointer, as the address of a local of the calling frame.
///
/// On `wasm32` an address-taken local lives on the shadow stack, so this is the shadow
/// stack's depth, not the (inaccessible) value stack's; natively it is within one frame
/// of the machine stack pointer. `black_box` keeps the local a real, addressed slot.
/// Whether or not the call is inlined, the address is within this function's own small
/// frame of the caller's, which the margin absorbs.
#[inline]
#[must_use]
pub fn stack_pointer() -> usize {
    let marker = 0u8;
    core::hint::black_box(&raw const marker) as usize
}

/// Why the floor of the running thread's stack is not known.
///
/// A floor that cannot be read is not a floor of `0`: a guard that treated it as one would
/// stop refusing for the life of the thread without any signal. Every measurement of this
/// crate is conservative while the floor is unknown (see [`remaining`] and [`is_low`]), and
/// [`try_remaining`] reports this value so a caller that must tell "too deep" from "cannot
/// measure" can.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FloorError {
    /// The crate makes no call on this target that reports a thread's stack bounds,
    /// whether or not the system has one, and no host has installed a floor.
    Unsupported,
    /// The operating system call that reports the bounds failed.
    Read {
        /// The call that failed.
        call: &'static str,
        /// What it returned: the `errno` value the `pthread` calls return directly.
        code: i32,
    },
}

impl thin_rust_error::StructuredError for FloorError {
    thin_rust_error::error_visit! {
        Unsupported => "stack-floor-unsupported" {},
        Read { call, code } => "stack-floor-read" {
            "call" => Code(call),
            "code" => Signed(i128::from(*code))
        },
    }
}

impl core::fmt::Display for FloorError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Unsupported => f.write_str(
                "thin-rust-stack reads no stack bounds on this target and no floor is \
                 installed, so the stack left cannot be measured and its checks refuse",
            ),
            Self::Read { call, code } => write!(
                f,
                "{call} failed with code {code}, so the stack left on this thread cannot be \
                 measured and its stack checks refuse until a read succeeds"
            ),
        }
    }
}

impl std::error::Error for FloorError {}

/// Why a frame could not enter before the stack margin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MarginRefusal {
    /// The known stack has less than the required margin left.
    Exhausted,
    /// No floor was available for the check.
    UnknownFloor(FloorError),
}

impl MarginRefusal {
    /// The failed floor read, if the refusal was not ordinary exhaustion.
    #[must_use]
    pub const fn floor_error(self) -> Option<FloorError> {
        match self {
            Self::Exhausted => None,
            Self::UnknownFloor(cause) => Some(cause),
        }
    }
}

impl thin_rust_error::StructuredError for MarginRefusal {
    thin_rust_error::error_visit! {
        Exhausted => "stack-margin-exhausted" {},
        UnknownFloor(cause) => "stack-margin-unknown-floor" { "cause" => Cause(cause) },
    }
}

impl core::fmt::Display for MarginRefusal {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Exhausted => f.write_str("the stack margin is exhausted"),
            Self::UnknownFloor(cause) => cause.fmt(f),
        }
    }
}

thin_rust_error::error_sources!(MarginRefusal, UnknownFloor);

/// The first refusal latched by an infallible stack walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalkRefusal {
    /// The construct the walk could not enter.
    pub construct: &'static str,
    /// The outcome of the original margin check.
    pub cause: MarginRefusal,
}

impl thin_rust_error::StructuredError for WalkRefusal {
    thin_rust_error::error_visit! {
        @record self{construct,cause}=>"stack-walk-refusal"{
            "construct"=>Code(self.construct),"cause"=>Cause(&self.cause),
        }
    }
}

/// The bytes of stack left below the calling frame before the floor, or `0` when the
/// frame is already below it, [`EXHAUSTED`] is installed, or the floor cannot be read
/// (see [`try_remaining`] for the cause).
#[must_use]
pub fn remaining() -> usize {
    try_remaining().unwrap_or(0)
}

/// [`remaining`], or the [`FloorError`] when the stack's floor is unknown.
///
/// # Errors
///
/// [`FloorError`] when the operating system does not report this thread's stack bounds.
/// A failed read is retried by the next call unless a walk scope has latched
/// its refusal to prevent further descent.
pub fn try_remaining() -> Result<usize, FloorError> {
    remaining_at(stack_pointer())
}

#[inline]
fn remaining_at(sp: usize) -> Result<usize, FloorError> {
    match FLOOR.with(Cell::get) {
        EXHAUSTED => KEPT.with(|kept| kept.walk.get().floor_error().map_or(Ok(0), Err)),
        floor => sp.checked_sub(floor).map_or_else(|| refresh(sp), Ok),
    }
}

/// Install `floor` as the floor of the stack this thread now runs on, returning the
/// floor it replaces (which the caller puts back when it switches away again).
///
/// Only a host that switches the stack pointer onto a stack of its own needs this, or a
/// guard latching a refusal with [`EXHAUSTED`]; see the documentation of the crate.
/// The value returned may be the "not yet read" marker, which is a valid value to put
/// back: the next measurement reads the floor again. To make a native floor
/// authoritative even when the frame is below it, install a context created
/// by [`Context::on_floor`] with [`replace_context`]. In a context with a budget of
/// levels, from [`Context::on_depth`], every floor installed here is authoritative. So is
/// every floor on a target where the crate has no platform call, `wasm32` among them: there
/// is nothing to read again, and a frame below the floor has nothing left.
///
/// A floor taken out inside a [`walk`] goes back before a level of that walk can refuse. A
/// refusal keeps the floor it finds and puts that one back when the scope closes. After
/// `replace_floor(EXHAUSTED)`, a [`walk_is_low`] that refuses and the return of the first
/// floor, the closing scope therefore installs [`EXHAUSTED`], and the context refuses until
/// a host installs a floor again.
#[expect(
    clippy::must_use_candidate,
    reason = "a caller that does not switch back drops the value"
)]
pub fn replace_floor(floor: usize) -> usize {
    #[cfg(not(target_arch = "wasm32"))]
    KEPT.with(|kept| {
        if floor == UNKNOWN {
            kept.installed_floor.set(None);
        } else if floor < SATURATED_FLOOR
            && (kept.installed_floor.get().is_some() || kept.depth.get().budget.is_some())
        {
            kept.installed_floor
                .set(Some(floor.saturating_sub(kept.reserved.get())));
        }
    });
    FLOOR.with(|cell| cell.replace(floor))
}

/// Everything this crate keeps for the computation running on the thread: the floor of
/// its stack, the state of its [`walk`] and [`reserve`] scopes and its budget of levels.
///
/// A host that switches between computations before they return swaps the whole of it
/// with [`replace_context`]; see the section on switching contexts of the crate. The
/// value is opaque: a host only ever puts back what [`replace_context`] handed it, or
/// installs a fresh one with [`Context::on_floor`] or [`Context::on_depth`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    /// The floor [`replace_floor`] would install.
    floor: usize,
    /// Unreserved native floor from this context, not physical discovery.
    #[cfg(not(target_arch = "wasm32"))]
    installed_floor: Option<usize>,
    /// The walk-scope state.
    walk: WalkState,
    /// The bytes the context's open [`reserve`] scopes keep above its real floor.
    reserved: usize,
    /// How many [`reserve`] scopes the context has open.
    scopes: usize,
    /// The bytes [`widen`] added to the context's open scopes.
    widened: usize,
    /// The context's budget of levels and the levels it has open.
    depth: Depth,
}

impl Context {
    /// The context of a stack whose floor is `floor`, with no walk scope open — what a
    /// host installs when it switches onto a stack of its own for a computation that has
    /// not started yet.
    #[must_use]
    pub const fn on_floor(floor: usize) -> Self {
        Self {
            floor,
            #[cfg(not(target_arch = "wasm32"))]
            installed_floor: if floor == UNKNOWN { None } else { Some(floor) },
            walk: WalkState::Unscoped,
            reserved: 0,
            scopes: 0,
            widened: 0,
            depth: Depth::NONE,
        }
    }

    /// A fresh context whose floor is not read yet, with a budget of `levels` nested
    /// [`level`] guards.
    ///
    /// Every check inside more than `levels` open levels refuses with
    /// [`MarginRefusal::Exhausted`], on every target, as if no stack were left:
    /// [`remaining`] is then `0`. Inside the budget a check measures as in any context.
    /// Where the floor cannot be read, the checks that return
    /// [`MarginRefusal::UnknownFloor`] without a budget, which are [`check_margin`],
    /// [`is_low`] and [`walk_is_low`], admit a frame inside 1 to `levels` open levels
    /// instead. A check outside every level refuses there as without a budget, because a
    /// recursion that opens no level is not counted. A budget of 0 admits no level.
    ///
    /// The budget counts levels and knows no bytes. On a stack whose floor cannot be read,
    /// [`try_remaining`] still returns the [`FloorError`] inside the budget, [`remaining`]
    /// is `0`, and [`reserve`] and [`widen`] keep nothing. The caller chooses `levels` so
    /// that such a stack holds that many of its largest frames.
    ///
    /// Like every new context, this one replaces an installed floor. A host that knows the
    /// floor installs it again with [`replace_floor`], and both bounds hold.
    #[must_use]
    pub const fn on_depth(levels: usize) -> Self {
        let mut context = Self::on_floor(UNKNOWN);
        context.depth.budget = Some(levels);
        context
    }
}

/// Install `context` as the running computation's, returning the context it replaces
/// (which the caller puts back when it switches away again).
///
/// The floor, the walk-scope state and the open [`reserve`] scopes are swapped together,
/// so a walk scope a suspended computation left open — and a refusal it latched there,
/// with [`EXHAUSTED`] installed — stays with that computation, as does the stack it
/// reserved, and whatever runs while it waits sees only its own. See the section on
/// switching contexts of the crate.
#[expect(
    clippy::must_use_candidate,
    reason = "a caller that does not switch back drops the value"
)]
pub fn replace_context(context: Context) -> Context {
    let floor = FLOOR.with(|cell| cell.replace(context.floor));
    KEPT.with(|kept| Context {
        floor,
        #[cfg(not(target_arch = "wasm32"))]
        installed_floor: kept.installed_floor.replace(context.installed_floor),
        walk: kept.walk.replace(context.walk),
        reserved: kept.reserved.replace(context.reserved),
        scopes: kept.scopes.replace(context.scopes),
        widened: kept.widened.replace(context.widened),
        depth: kept.depth.replace(context.depth),
    })
}

/// Open one level of a recursion in the running context until the returned [`Level`] is
/// dropped, when the recursion returns or unwinds.
///
/// Open it at the entry of a level, before the check. In a context from
/// [`Context::on_depth`] the level past the budget installs [`EXHAUSTED`] until it is
/// dropped, so every check inside it refuses. In any other context a level changes no
/// result.
pub fn level() -> Level {
    let Depth { budget, open } = KEPT.with(|kept| {
        let depth = kept.depth.get();
        kept.depth.set(Depth {
            open: depth.open.saturating_add(1),
            ..depth
        });
        depth
    });
    Level {
        replaced: (budget == Some(open)).then(|| FLOOR.with(|cell| cell.replace(EXHAUSTED))),
        thread_bound: PhantomData,
    }
}

/// One open level of a recursion; see [`level`]. Dropping it closes the level in the
/// context that then runs, so a host that switches contexts drops it in the context that
/// opened it. Levels, [`reserve`] scopes and [`walk`] scopes close in the reverse of the
/// order in which they opened. A level cannot move to another thread or be shared across threads.
///
/// ```compile_fail,E0277
/// let guard = thin_rust_stack::level();
/// std::thread::spawn(move || drop(guard));
/// ```
#[derive(Debug)]
#[must_use = "the level is open only while the `Level` lives"]
pub struct Level {
    /// The floor that the first level past the budget replaced with [`EXHAUSTED`].
    replaced: Option<usize>,
    /// Dropping a level updates the creating thread's state.
    thread_bound: PhantomData<Rc<()>>,
}

impl Drop for Level {
    fn drop(&mut self) {
        KEPT.with(|kept| {
            let depth = kept.depth.get();
            kept.depth.set(Depth {
                open: depth.open.saturating_sub(1),
                ..depth
            });
        });
        let Some(replaced) = self.replaced else {
            return;
        };
        KEPT.with(|kept| match kept.walk.get() {
            // The scope refused before this level opened, and already holds the floor to
            // put back.
            WalkState::Refused { .. } if replaced == EXHAUSTED => {}
            // A walk scope around this level refused inside it and has not closed. Its
            // refusal stays latched, and the scope puts the floor back.
            WalkState::Refused { refusal, .. } => kept.walk.set(WalkState::Refused {
                refusal,
                floor: replaced,
            }),
            _ => FLOOR.with(|cell| cell.set(replaced)),
        });
    }
}

/// Keep `bytes` of stack, beyond [`MARGIN_BYTES`], out of reach of every check on this
/// thread until the returned [`Reserve`] is dropped.
///
/// For a computation whose leaves run a recursion of known depth with no check of its
/// own — a derived copy or comparison of a value nested `n` deep goes `n` levels
/// down wherever the computation stands — reserving what that recursion needs up front makes every check the
/// computation passes leave room for it: [`is_low`], [`remaining`] and [`walk_is_low`]
/// all measure against the floor raised by `bytes`, so a frame that passed a check has
/// the margin *and* the reserve below it. It is the floor that moves, so a check costs
/// what it always did.
///
/// Reserves nest, and add up. A cached physical floor read again while one is open
/// is raised by what is reserved. An installed floor is not read again, and a
/// host's [`replace_context`] carries the reserve with the computation that made it. On
/// a thread whose stack bound cannot be read ([`FloorError`]) nothing is reserved: every
/// check there already refuses.
///
/// A request for more than the address range holds above the floor keeps what is there,
/// [`Reserve::bytes`] reports that amount, and dropping the reserve gives back exactly
/// that amount. Every check then refuses until the drop, and a further reserve keeps
/// 0 bytes, so the total never overflows.
///
/// A reserve is also a *scope* — even one of zero bytes — that [`widen`] can add to while
/// the computation runs: whatever it adds is given back when the outermost open scope
/// closes, not the innermost, because what the computation built with it may reach every
/// frame up to where the computation started.
pub fn reserve(bytes: usize) -> Reserve {
    // Read the floor first, so what is raised is a real floor rather than the "not yet
    // read" marker. Where it cannot be read there is nothing to raise.
    let measured = try_remaining().is_ok();
    let floor = FLOOR.with(Cell::get);
    let kept_bytes = KEPT.with(|kept| {
        let reserved = kept.reserved.get();
        // `EXHAUSTED` is past the highest floor, so a latched refusal does not fit.
        let fits = measured
            && floor
                .checked_add(bytes)
                .is_some_and(|raised| raised <= SATURATED_FLOOR)
            && reserved.checked_add(bytes).is_some();
        let bytes = if fits {
            bytes
        } else if measured && floor != EXHAUSTED {
            room(floor, reserved)
        } else {
            return None;
        };
        kept.reserved.set(reserved + bytes);
        kept.scopes.set(kept.scopes.get().saturating_add(1));
        Some(bytes)
    });
    if let Some(bytes) = kept_bytes {
        FLOOR.with(|cell| cell.set(floor + bytes));
    }
    Reserve {
        bytes: kept_bytes.unwrap_or(0),
        scoped: kept_bytes.is_some(),
        thread_bound: PhantomData,
    }
}

/// The most that a reserve can keep above `floor` with `reserved` bytes kept already, for a
/// request that is larger. The total bounds it as well as the floor, for a host that
/// installed a lower floor while a scope was open.
#[cold]
fn room(floor: usize, reserved: usize) -> usize {
    SATURATED_FLOOR
        .saturating_sub(floor)
        .min(usize::MAX - reserved)
}

/// Keep `bytes` more stack out of reach of every check in the running computation, for
/// as long as its outermost open [`reserve`] scope lives — when the computation finds, as
/// it runs, that it needs more than it reserved when it started (it built a value
/// deeper than any it was given).
///
/// Returns whether the bytes are kept. They are not, and nothing changes, when no scope
/// is open (nothing would give them back), when a refusal is latched ([`EXHAUSTED`] is
/// installed), or when the calling frame would be left with less than [`MARGIN_BYTES`]
/// above the raised floor — the caller refuses then, typed. They are not kept either,
/// and `false` is returned, when the stack bound cannot be read ([`FloorError`]): there
/// is nothing to raise, and every check there refuses. The same holds where the total of
/// [`reserved`] would pass `usize::MAX`, which takes a floor that a host lowered under an
/// open scope. The bytes are kept whole or not at all, so what is given back is exact.
///
/// The bytes are given back when the outermost scope closes rather than the innermost,
/// because what the computation built with them may be walked in any frame up to the
/// one that opened the outermost scope: that frame is above the one that widened, so it
/// has at least the margin and every widened byte above the real floor.
#[must_use]
pub fn widen(bytes: usize) -> bool {
    if bytes == 0 {
        return true;
    }
    let measured = try_remaining().is_ok();
    let floor = FLOOR.with(Cell::get);
    if !measured || floor == EXHAUSTED || !scoped() {
        return false;
    }
    let raised = floor.saturating_add(bytes);
    let sp = stack_pointer();
    if sp
        .checked_sub(raised)
        .is_none_or(|left| left < MARGIN_BYTES)
    {
        return false;
    }
    KEPT.with(|kept| {
        let Some(reserved) = kept.reserved.get().checked_add(bytes) else {
            return false;
        };
        FLOOR.with(|cell| cell.set(raised));
        kept.reserved.set(reserved);
        // Part of `reserved`, so it cannot overflow where the total did not.
        kept.widened.set(kept.widened.get() + bytes);
        true
    })
}

/// The bytes the running computation's open [`reserve`] scopes keep above its stack's
/// real floor, [`widen`]ed bytes included: `0` when none is open.
#[must_use]
pub fn reserved() -> usize {
    KEPT.with(|kept| kept.reserved.get())
}

/// Whether the running computation has a [`reserve`] scope open — whether [`widen`] has
/// anywhere to keep its bytes.
#[must_use]
pub fn scoped() -> bool {
    KEPT.with(|kept| kept.scopes.get()) > 0
}

/// Stack kept out of reach of every check while it lives; see [`reserve`]. Dropping it
/// gives the bytes back. The guard belongs to the creating thread, whose context it
/// updates when dropped; it cannot move to another thread or be shared across threads.
///
/// ```compile_fail,E0277
/// let guard = thin_rust_stack::reserve(4096);
/// std::thread::spawn(move || drop(guard));
/// ```
///
/// ```compile_fail,E0277
/// fn requires_sync<T: Sync>() {}
/// requires_sync::<thin_rust_stack::Reserve>();
/// ```
#[derive(Debug)]
#[must_use = "the stack is reserved only while the `Reserve` lives"]
pub struct Reserve {
    /// What this reserve raised the floor by.
    bytes: usize,
    /// Whether it opened a scope (see [`reserve`]).
    scoped: bool,
    /// Dropping a reservation updates the creating thread's state.
    thread_bound: PhantomData<Rc<()>>,
}

impl Reserve {
    /// The bytes this reserve keeps: what was asked for, as far as the address range above
    /// the floor holds it, or `0` where nothing could be reserved (no readable stack bound,
    /// or a refusal already latched).
    #[must_use]
    pub const fn bytes(&self) -> usize {
        self.bytes
    }
}

impl Drop for Reserve {
    fn drop(&mut self) {
        if !self.scoped {
            return;
        }
        // The last scope to close gives back all that is left: its own bytes and what
        // `widen` added while any scope was open.
        let bytes = KEPT.with(|kept| {
            let open = kept.scopes.get();
            if open <= 1 {
                kept.scopes.set(0);
                kept.widened.set(0);
                kept.reserved.replace(0)
            } else {
                kept.scopes.set(open - 1);
                kept.reserved
                    .set(kept.reserved.get().saturating_sub(self.bytes));
                self.bytes
            }
        });
        if bytes == 0 {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(restored) = installed_effective_floor() {
            // Keep an outer refusal latched. The walk that owns it restores
            // the floor from the current reserve total when it closes.
            FLOOR.with(|cell| {
                if cell.get() != EXHAUSTED {
                    cell.set(restored);
                }
            });
            return;
        }
        match FLOOR.with(Cell::get) {
            // A walk scope inside this reserve refused and has not closed: it put
            // EXHAUSTED in place of the raised floor and puts that floor back when it
            // closes, so that is the floor to lower.
            EXHAUSTED => KEPT.with(|kept| {
                // A floor that is not read, or an outer refusal, has nothing to lower.
                if let WalkState::Refused { refusal, floor } = kept.walk.get()
                    && floor < EXHAUSTED
                {
                    kept.walk.set(WalkState::Refused {
                        refusal,
                        floor: floor.saturating_sub(bytes),
                    });
                }
            }),
            UNKNOWN => {}
            floor => FLOOR.with(|cell| cell.set(floor.saturating_sub(bytes))),
        }
    }
}

/// Run `body` — an infallible recursive walk over a tree whose height nothing but the
/// stack bounds (an analysis, a substitution, a copy) — so that it can refuse when the stack
/// runs low.
///
/// Such a walk has no error channel, so a level of it that finds less than
/// [`MARGIN_BYTES`] left calls [`walk_is_low`], which latches the refusal in this scope
/// and tells the walk to stop descending and return a placeholder. The scope then
/// discards whatever `body` produced and returns `Err` with the construct that refused:
/// a placeholder never escapes, because the only way to reach `body`'s value is through
/// the `Ok` this returns only when nothing refused. Anything the walk wrote through a
/// reference must be discarded with it, which is why a caller hands its walk state it owns
/// (a fresh table, a fresh map) and drops it on the error.
///
/// Once a level has refused, the rest of the walk must not go on computing over the
/// placeholder it left — a later level could trip an internal consistency assertion on a
/// tree it half-built — so the refusal also replaces the running context's floor with
/// [`EXHAUSTED`]: every check in that context, in every walk, then refuses at once, and the walk unwinds to this scope level by level
/// without doing any more work. The real floor is put back when the scope closes.
///
/// Scopes nest: the enclosing scope's state (and, after a refusal, the floor) is put back
/// when this one closes, even when `body` unwinds. They nest *per context*: a host that
/// suspends a computation inside a scope swaps its [`Context`] out with
/// [`replace_context`], so the scope is closed in the context that opened it.
///
/// # Errors
///
/// The `construct` a level of the walk named when it refused.
pub fn walk<T>(body: impl FnOnce() -> T) -> Result<T, &'static str> {
    walk_with_cause(body).map_err(|refusal| refusal.construct)
}

/// Run an infallible walk as in [`walk`], retaining the original margin check.
///
/// # Errors
///
/// The first construct and cause latched by [`walk_is_low`].
pub fn walk_with_cause<T>(body: impl FnOnce() -> T) -> Result<T, WalkRefusal> {
    /// Closes the scope when the walk returns or unwinds: puts the real floor back if a
    /// level refused, then the enclosing scope's state.
    struct Close(WalkState);
    impl Drop for Close {
        fn drop(&mut self) {
            let inner = KEPT.with(|kept| kept.walk.replace(self.0));
            if let WalkState::Refused { floor, .. } = inner {
                #[cfg(not(target_arch = "wasm32"))]
                let floor = if floor == EXHAUSTED {
                    floor
                } else {
                    installed_effective_floor().unwrap_or(floor)
                };
                FLOOR.with(|cell| cell.set(floor));
            }
        }
    }
    let close = Close(KEPT.with(|kept| {
        let old = kept.walk.get();
        kept.walk.set(WalkState::Scoped(old.floor_error()));
        old
    }));
    let value = body();
    let outcome = KEPT.with(|kept| kept.walk.get());
    drop(close);
    match outcome {
        WalkState::Refused { refusal, .. } => Err(refusal),
        WalkState::Unscoped | WalkState::Scoped(_) => Ok(value),
    }
}

/// Whether a level of an infallible walk must stop descending: inside a [`walk`] scope,
/// less than [`MARGIN_BYTES`] of stack are left (the refusal is latched for the scope to
/// report), or a level of the same walk already refused. Outside any scope this is always
/// `false`. `construct` names the walk, for the scope's error.
///
/// The hot path is [`is_low`]'s; the scope is consulted only once the margin is gone.
#[inline]
#[must_use]
pub fn walk_is_low(construct: &'static str) -> bool {
    match check_margin() {
        Ok(()) => false,
        Err(cause) => walk_refuse(WalkRefusal { construct, cause }),
    }
}

/// The cold half of [`walk_is_low`]: latch the refusal in the open scope, if any.
#[cold]
#[inline(never)]
fn walk_refuse(refusal: WalkRefusal) -> bool {
    KEPT.with(|kept| match kept.walk.get() {
        WalkState::Unscoped => false,
        WalkState::Scoped(_) => {
            let floor = replace_floor(EXHAUSTED);
            kept.walk.set(WalkState::Refused { refusal, floor });
            true
        }
        WalkState::Refused { .. } => true,
    })
}

/// Whether less than [`MARGIN_BYTES`] of stack are left.
///
/// The hot path is one thread-local load, one subtraction and one comparison; the floor
/// is read (or re-read) only on the cold path.
#[inline]
#[must_use]
pub fn is_low() -> bool {
    check_margin().is_err()
}

/// Verify that the current frame has [`MARGIN_BYTES`] of known stack left.
///
/// # Errors
///
/// Ordinary exhaustion or the original floor read error. The latter is not
/// recovered by retrying the measurement after a refusal. In a context from
/// [`Context::on_depth`] an open level past the budget is exhaustion as well.
#[inline]
pub fn check_margin() -> Result<(), MarginRefusal> {
    let sp = stack_pointer();
    if sp
        .checked_sub(FLOOR.with(Cell::get))
        .is_some_and(|left| left >= MARGIN_BYTES)
    {
        return Ok(());
    }
    check_margin_cold(sp)
}

/// The cold half of [`check_margin`]: the floor was never read on this thread, the frame is
/// below it, [`EXHAUSTED`] is installed, or the margin really is gone.
#[cold]
#[inline(never)]
fn check_margin_cold(sp: usize) -> Result<(), MarginRefusal> {
    let left = match remaining_at(sp) {
        Ok(left) => left,
        Err(cause) => return check_depth(cause),
    };
    if left < MARGIN_BYTES {
        return Err(MarginRefusal::Exhausted);
    }
    Ok(())
}

/// Judge a check whose floor read failed for `cause`. Where no floor is known a budget
/// admits every level that it counts: past the budget [`EXHAUSTED`] is installed. A frame
/// below a known floor is refused, and so is one inside a reserve, which was taken from a
/// known floor. Without a budget, outside every level and after a latched refusal the
/// floor's own error is the answer.
fn check_depth(cause: FloorError) -> Result<(), MarginRefusal> {
    let counted = KEPT.with(|kept| {
        let Depth { budget, open } = kept.depth.get();
        budget.is_some() && open > 0 && kept.reserved.get() == 0
    });
    if counted && FLOOR.with(Cell::get) == UNKNOWN {
        Ok(())
    } else {
        Err(MarginRefusal::UnknownFloor(cause))
    }
}

/// Read the floor of the stack `sp` is on, cache it, and return the bytes left above it;
/// the [`FloorError`] when it cannot be read, caching nothing.
#[cfg(not(target_arch = "wasm32"))]
fn refresh(sp: usize) -> Result<usize, FloorError> {
    // The frame is below the context's effective floor, including its reserves.
    // A physical read could find a larger mapping and widen that floor.
    if KEPT.with(|kept| kept.installed_floor.get()).is_some() {
        return Ok(0);
    }
    // `platform::stack_floor` reads the thread's bounds directly from the operating
    // system rather than from any particular frame, so — unlike a floor derived from a
    // "bytes left" figure measured a few frames down — this is the thread's exact floor,
    // not an approximation of it.
    #[cfg(test)]
    if READ_FAILS.with(Cell::get) {
        return Err(FloorError::Read {
            call: "injected",
            code: 12,
        });
    }
    let real = match platform::stack_floor() {
        Ok(real) => real,
        // Where the crate has no call to read a floor, a known one was installed.
        Err(FloorError::Unsupported) if FLOOR.with(Cell::get) != UNKNOWN => return Ok(0),
        Err(cause) => return Err(cause),
    };
    // What the open reserves keep is above the real floor. A sum past the highest floor is
    // not cached: it leaves nothing now, and the read after the reserve closes is exact.
    let floor = real
        .checked_add(reserved())
        .filter(|floor| *floor <= SATURATED_FLOOR)
        .unwrap_or(UNKNOWN);
    FLOOR.with(|cell| cell.set(floor));
    Ok(sp.saturating_sub(floor))
}

/// The floor of the synchronous shadow stack when no host has installed one: address 0.
///
/// Every `wasm32` target rustc ships links with `wasm-ld --stack-first`, which places the
/// shadow stack as the first region of linear memory: `[0, stack size)`, the stack
/// pointer starting at its top (1 MiB by default) and growing down toward address 0,
/// with static data and the heap above it. The linker records that low end as the symbol
/// `__stack_low`; this crate forbids `unsafe` code, so it cannot name a linker symbol
/// itself, and takes the value the layout fixes instead. A host that links otherwise
/// (`--no-stack-first` puts the stack above the static data) or that can read the
/// symbol installs the real floor with [`replace_floor`] when its instance starts.
#[cfg(target_arch = "wasm32")]
const DEFAULT_FLOOR: usize = 0;

/// Read the floor of the stack `sp` is on, cache it, and return the bytes left above it.
///
/// Only the first measurement on an instance with no installed floor reads anything: it
/// takes [`DEFAULT_FLOOR`]. A frame below an installed floor has already run past the
/// stack that floor belongs to, so nothing is left — the one case a native thread
/// re-reads (a host that switched stacks under it) cannot arise here, where every stack
/// switch installs its floor.
#[cfg(target_arch = "wasm32")]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the read can fail on another target"
)]
fn refresh(sp: usize) -> Result<usize, FloorError> {
    if FLOOR.with(Cell::get) == UNKNOWN {
        let floor = DEFAULT_FLOOR.saturating_add(reserved());
        FLOOR.with(|cell| cell.set(floor));
        return Ok(sp.saturating_sub(floor));
    }
    Ok(0)
}

/// Why [`on_stack`] did not run its computation.
#[derive(Debug)]
#[non_exhaustive]
pub enum StackError {
    /// The computation asked for more stack than is left above the running stack's floor.
    ///
    /// `wasm32` has one shadow stack per instance and no second thread to give a
    /// computation a stack of its own, so [`on_stack`] runs it inline on what is left of
    /// the running stack: a request larger than that cannot be honoured, and is refused
    /// here rather than trapping below the floor part-way through the computation.
    ExceedsFloor {
        /// The bytes asked for.
        requested: usize,
        /// The bytes left above the floor when the request was made.
        available: usize,
    },
    /// The operating system would not start a thread with the requested stack.
    Spawn(thin_rust_error::IoFailure),
}

impl thin_rust_error::StructuredError for StackError {
    thin_rust_error::error_visit! {
        ExceedsFloor { requested, available } => "stack-exceeds-floor" {
            "requested" => ByteCount(*requested as u128),
            "available" => ByteCount(*available as u128)
        },
        Spawn(cause) => "stack-spawn" { "cause" => Cause(cause) },
    }
}

impl core::fmt::Display for StackError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ExceedsFloor {
                requested,
                available,
            } => write!(
                f,
                "a {requested}-byte stack was requested, but only {available} bytes are left \
                 above the running stack's floor"
            ),
            Self::Spawn(error) => write!(f, "could not start a thread for the stack: {error}"),
        }
    }
}

impl std::error::Error for StackError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::ExceedsFloor { .. } => None,
            Self::Spawn(error) => Some(error),
        }
    }
}

/// Run `f` on a stack of `bytes` and return what it returns.
///
/// A guard that refuses before the stack runs out is only shown to work by running it on
/// a stack small enough to run out, so every such test needs "this computation, on a
/// stack this big". This is the one implementation of that, because what a stack of a
/// given size *is* differs by target and only this crate knows both:
///
/// * **native**: a fresh thread that asks for a stack of `bytes` (the operating system may
///   round the request up to its minimum or its page size). A fresh thread starts with a
///   fresh [`Context`] — its own floor, no walk scope, no reserve — so `f` is measured
///   against the stack it was given, and never against more than `bytes`. It may have
///   less, as the next section says. A panic in `f` resumes on the calling thread
///   with its original payload, so an assertion inside `f` fails the caller with its own
///   message.
/// * **`wasm32`**: there is no second thread, so `f` runs inline, under a fresh
///   [`Context`] whose floor is `bytes` below the calling frame: every check `f` makes
///   sees a stack of `bytes`, as it would on a native thread of that size, and the
///   caller's context is put back when `f` returns. The request is checked against the
///   stack actually left above the running floor first, and one larger than that is
///   refused with [`StackError::ExceedsFloor`] instead of running `f` into a trap.
///
/// # What the system takes from the request
///
/// The GNU C library places the static thread-local values of the program inside the stack
/// that a thread asks for, so `f` has `bytes` less their size. Where the crate has a
/// platform call the new thread reads its real floor, and the checks refuse above it. If
/// that read fails, and on a target without a call, the floor follows from `bytes` alone.
/// On a GNU target the checks then count the thread-local values as stack that is left, and
/// a recursion can overflow before a check refuses. The caller adds their size to `bytes`
/// there. The musl library maps them beside the request, and `f` has all of it.
///
/// # The budget of levels
///
/// On both, `f` starts without the caller's budget of levels: a [`level`] in `f` changes no
/// result, and the levels the caller has open are not counted. The caller's budget is back
/// when `on_stack` returns. Natively the new stack makes the old count meaningless. On
/// `wasm32` the engine's own call stack is the same one, already partly used by the
/// caller, and nothing bounds it inside `f`. A closure that needs the count there
/// installs [`Context::on_depth`] with the levels that are left, and then its floor again:
///
/// ```
/// use thin_rust_stack::{Context, EXHAUSTED, on_stack, replace_context, replace_floor};
///
/// let deep = on_stack(1 << 20, || {
///     let floor = replace_floor(EXHAUSTED);
///     replace_context(Context::on_depth(100));
///     replace_floor(floor);
///     // The recursion, with a `level` and a check at each entry.
/// });
/// assert!(deep.is_ok());
/// ```
///
/// A caller past its own budget has no stack left to measure, so on `wasm32` its request is
/// refused with [`StackError::ExceedsFloor`], while natively the new thread runs `f`.
///
/// # Errors
///
/// [`StackError::ExceedsFloor`] on `wasm32` when `bytes` exceeds what is left above the
/// floor; [`StackError::Spawn`] natively when the thread cannot be started.
pub fn on_stack<R: Send + 'static>(
    bytes: usize,
    f: impl FnOnce() -> R + Send + 'static,
) -> Result<R, StackError> {
    on_stack_scoped(bytes, f)
}

/// [`on_stack`] for a computation that borrows from the caller: `f` need not be
/// `'static`, because the stack it runs on is gone before this returns.
///
/// Natively `f` runs on a scoped thread of `bytes` that is joined before the
/// scope closes, so its borrows of the caller's locals are sound; on `wasm32` it
/// runs inline under the same fresh [`Context`] as [`on_stack`], and a request
/// over the floor is refused in the same way. Every other property — the fresh
/// context, a panic resuming on the caller with its payload — is [`on_stack`]'s,
/// which is this function with a `'static` computation.
///
/// # Errors
///
/// [`StackError::ExceedsFloor`] on `wasm32` when `bytes` exceeds what is left above the
/// floor; [`StackError::Spawn`] natively when the thread cannot be started.
pub fn on_stack_scoped<'env, R: Send + 'env>(
    bytes: usize,
    f: impl FnOnce() -> R + Send + 'env,
) -> Result<R, StackError> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        on_thread(bytes, f)
    }
    #[cfg(target_arch = "wasm32")]
    {
        on_current_stack(bytes, f)
    }
}

/// [`on_stack_scoped`] natively: `f` on a scoped thread of `bytes`, joined before
/// the scope closes.
#[cfg(not(target_arch = "wasm32"))]
fn on_thread<'env, R: Send + 'env>(
    bytes: usize,
    f: impl FnOnce() -> R + Send + 'env,
) -> Result<R, StackError> {
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .stack_size(bytes)
            .spawn_scoped(scope, move || {
                // The request puts the floor `bytes` below where the thread starts. The
                // C library may keep a part of the request above that point, as the GNU
                // one does with static thread-local values of any size, and the real floor
                // is then higher. The higher of the two holds: a cached stack may also be
                // larger than the request. Without a reading the request alone decides.
                let requested = stack_pointer().saturating_sub(bytes);
                let floor = platform::stack_floor().map_or(requested, |real| real.max(requested));
                replace_context(Context::on_floor(floor));
                f()
            })
            .map_err(|cause| StackError::Spawn(cause.into()))?;
        match handle.join() {
            Ok(value) => Ok(value),
            Err(payload) => std::panic::resume_unwind(payload),
        }
    })
}

/// [`on_stack`] on `wasm32`: `f` inline, under a fresh [`Context`] whose floor is `bytes`
/// below the calling frame, after checking that much stack is left above the running
/// floor. Compiled natively too, so its refusal and its accepted neighbour are tested on
/// every target.
#[cfg_attr(
    not(any(target_arch = "wasm32", test)),
    expect(
        dead_code,
        reason = "the inline path is `on_stack_scoped` on wasm32 only"
    )
)]
fn on_current_stack<R>(bytes: usize, f: impl FnOnce() -> R) -> Result<R, StackError> {
    /// Puts the caller's context back when `f` returns or unwinds.
    struct Restore(Context);
    impl Drop for Restore {
        fn drop(&mut self) {
            replace_context(self.0);
        }
    }
    let available = remaining();
    if bytes > available {
        return Err(StackError::ExceedsFloor {
            requested: bytes,
            available,
        });
    }
    // `remaining` measured from a frame at or below this one, so the frame here has at
    // least `bytes` above the running floor and the new floor does not pass under it.
    let floor = stack_pointer().saturating_sub(bytes);
    let restore = Restore(replace_context(Context::on_floor(floor)));
    let value = f();
    drop(restore);
    Ok(value)
}

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;

#[cfg(test)]
mod tests {
    use super::*;

    /// `levels` frames of 4 KiB below the caller, then `at_bottom`.
    pub(super) fn deeper<T>(levels: usize, at_bottom: &dyn Fn() -> T) -> T {
        if levels == 0 {
            return at_bottom();
        }
        let frame = [0u8; 4096];
        core::hint::black_box(&frame);
        let value = deeper(levels - 1, at_bottom);
        core::hint::black_box(&frame);
        value
    }

    /// The first measurement on a thread reads its floor, and what it reports is that
    /// thread's own stack, and tracks the stack pointer: sixteen 4 KiB frames deeper, it
    /// reports at least 64 KiB less.
    #[test]
    fn remaining_measures_the_thread_s_own_stack() {
        const BYTES: usize = 4 * 1024 * 1024;
        let (top, below) =
            on_stack(BYTES, || (remaining(), deeper(16, &remaining))).expect("spawn");
        // At most what was asked for (the request gives the floor), less the frames
        // already live.
        assert!(
            top > BYTES - 64 * 1024,
            "{top} bytes left of at least {BYTES}"
        );
        let used = top - below;
        assert!(
            (16 * 4096..16 * 4096 + 32 * 1024).contains(&used),
            "sixteen 4 KiB frames used {used} bytes"
        );
    }

    /// On a small thread, `remaining` falls as frames are pushed, `is_low` turns true
    /// once the margin is eaten into — and not before — and both recover as the frames
    /// unwind.
    #[test]
    fn a_small_thread_runs_low_as_its_stack_is_consumed() {
        // `remaining` and `is_low` read the stack pointer in two different frames, a few
        // hundred bytes apart at most; the kilobyte of slack below is that, not the step.
        const FRAME_SLACK: usize = 1024;

        let (top, low_at_top, reports) = on_stack(512 * 1024, || {
            let top = remaining();
            let low_at_top = is_low();
            let mut reports = Vec::new();
            let mut levels = 0;
            loop {
                let (left, low) = deeper(levels, &|| (remaining(), is_low()));
                reports.push((left, low));
                if low {
                    break;
                }
                levels += 4;
            }
            (top, low_at_top, reports)
        })
        .expect("spawn");
        assert!(
            !low_at_top,
            "{top} bytes left at the top of a 512 KiB thread"
        );
        assert!(
            reports.windows(2).all(|pair| pair[1].0 < pair[0].0),
            "remaining falls with every four frames: {reports:?}"
        );
        let (last_left, last_low) = *reports.last().expect("at least one report");
        assert!(
            last_low && last_left < MARGIN_BYTES + FRAME_SLACK,
            "{reports:?}"
        );
        assert!(
            reports[..reports.len() - 1]
                .iter()
                .all(|&(left, low)| !low && left + FRAME_SLACK > MARGIN_BYTES),
            "nothing is low while the margin is whole: {reports:?}"
        );
        assert!(
            reports.len() > 2,
            "the thread had room for several steps before the margin: {reports:?}"
        );
        assert!(
            on_stack(512 * 1024, || !is_low()).expect("spawn"),
            "a fresh thread is not low"
        );
    }

    /// `replace_floor` hands back what it replaced, so a host can nest switches, and an
    /// installed floor is the one measured against.
    #[test]
    fn replace_floor_sets_and_returns_the_floor() {
        on_stack(256 * 1024, || {
            let original = replace_floor(1);
            assert_eq!(replace_floor(2), 1);
            let sp = stack_pointer();
            replace_floor(sp - 8192);
            let left = remaining();
            assert!(
                (8192 - 1024..8192 + 1024).contains(&left),
                "{left} bytes left above a floor 8 KiB down"
            );
            assert!(is_low(), "8 KiB is inside the margin");
            assert_eq!(replace_floor(original), sp - 8192);
            assert!(!is_low(), "the thread's own floor is back");
        })
        .expect("spawn");
    }

    /// While [`EXHAUSTED`] is installed nothing is left, whatever the stack pointer, and
    /// putting the previous floor back restores the measurement.
    #[test]
    fn the_exhausted_floor_leaves_nothing() {
        on_stack(1024 * 1024, || {
            assert!(!is_low());
            let previous = replace_floor(EXHAUSTED);
            assert_eq!(remaining(), 0);
            assert!(is_low());
            assert_eq!(replace_floor(previous), EXHAUSTED);
            assert!(!is_low());
            assert!(remaining() > MARGIN_BYTES);
        })
        .expect("spawn");
    }

    /// A floor 1 KiB below the calling frame: inside the margin, so [`is_low`] is `true`.
    fn low_floor() -> usize {
        stack_pointer() - 1024
    }

    /// A walk that runs low inside a scope is refused with the construct it named, the
    /// rest of the walk sees [`EXHAUSTED`], and closing the scope puts the real floor back.
    /// Outside any scope the same low stack is not a refusal, and nothing is latched.
    #[test]
    fn a_scope_latches_a_low_walk_and_an_unscoped_walk_carries_on() {
        on_stack(1024 * 1024, || {
            assert!(!is_low(), "the thread's own floor, read");
            let real = FLOOR.with(Cell::get);
            let low = low_floor();
            replace_floor(low);
            assert!(!walk_is_low("unscoped walk"), "no scope, no refusal");
            assert_eq!(replace_floor(real), low, "nothing latched");

            let mut observed = None;
            let refused = walk(|| {
                replace_floor(low_floor());
                let first = walk_is_low("scoped walk");
                // The low floor is swapped for EXHAUSTED, so every later level stops too.
                let latched = FLOOR.with(Cell::get);
                observed = Some((first, latched, walk_is_low("a later level")));
            });
            assert_eq!(observed, Some((true, EXHAUSTED, true)));
            assert_eq!(refused, Err("scoped walk"), "the first refusal is reported");
            // The scope put back the floor it replaced — the low one this test installed.
            assert!(is_low());
            replace_floor(real);
            assert!(!is_low(), "the thread's own floor is back");
            assert_eq!(walk(|| walk_is_low("roomy walk")), Ok(false));
        })
        .expect("spawn");
    }

    /// A computation suspended inside a scope takes the scope with it: the context that
    /// runs while it waits has none, so a walk there that runs low carries on and latches
    /// nothing, and the suspended scope is still open — and still able to refuse — when
    /// the computation resumes. The neighbouring control swaps the floor alone, as a host
    /// that knew nothing of walk scopes would: the waiting context's walk then latches its
    /// refusal in the suspended scope, leaves [`EXHAUSTED`] as the waiting context's floor,
    /// and the suspended computation is refused for a walk it never ran.
    #[test]
    fn a_suspended_scope_stays_with_its_context() {
        on_stack(1024 * 1024, || {
            assert!(!is_low(), "the thread's own floor, read");
            let real = FLOOR.with(Cell::get);
            let mut observed = None;
            let suspended = walk(|| {
                // Suspend: the waiting context runs on its own, nearly exhausted, stack.
                let waiting_floor = low_floor();
                let job = replace_context(Context::on_floor(waiting_floor));
                let waiting_low = walk_is_low("waiting walk");
                let waiting = replace_context(job);
                // Resume: the job's scope is open, and refuses a walk that runs low.
                replace_floor(low_floor());
                let job_low = walk_is_low("resumed walk");
                observed = Some((
                    waiting_low,
                    waiting == Context::on_floor(waiting_floor),
                    job_low,
                ));
            });
            assert_eq!(observed, Some((false, true, true)));
            assert_eq!(
                suspended,
                Err("resumed walk"),
                "the job's own refusal, no other"
            );
            // Closing the refusing scope put back the floor the job's walk replaced.
            assert!(is_low());
            replace_floor(real);

            let waiting = walk(|| {
                let waiting_floor = low_floor();
                let job = replace_context(Context::on_floor(waiting_floor));
                let low = walk_is_low("waiting walk");
                let after = replace_context(job);
                (low, after == Context::on_floor(waiting_floor))
            });
            assert_eq!(
                waiting,
                Ok((false, true)),
                "the waiting walk had no scope and latched nothing; the job was not refused"
            );
            assert!(!is_low());

            let mut observed = None;
            let floor_only = walk(|| {
                let job_floor = replace_floor(low_floor());
                let low = walk_is_low("waiting walk");
                observed = Some((low, replace_floor(job_floor)));
            });
            assert_eq!(
                observed,
                Some((true, EXHAUSTED)),
                "swapping the floor alone latches the waiting walk in the job's scope, and \
                 leaves the waiting context exhausted"
            );
            assert_eq!(
                floor_only,
                Err("waiting walk"),
                "and refuses the job for the waiting context's walk"
            );
            replace_floor(real);
        })
        .expect("spawn");
    }

    /// A reserve takes its bytes off what every check sees, and gives them back when it
    /// is dropped; reserves add up. The neighbouring control: a reserve that leaves more
    /// than the margin is not low, one that eats into the margin is.
    #[test]
    fn a_reserve_is_kept_out_of_reach_until_dropped() {
        on_stack(4 * 1024 * 1024, || {
            let before = remaining();
            let outer = reserve(512 * 1024);
            assert_eq!(outer.bytes(), 512 * 1024);
            let within = remaining();
            assert!(
                (before - 512 * 1024 - 1024..before - 512 * 1024 + 1024).contains(&within),
                "{before} bytes before a 512 KiB reserve, {within} within it"
            );
            assert!(
                !is_low(),
                "a reserve that leaves more than the margin is not low"
            );
            let inner = reserve(within - MARGIN_BYTES / 2);
            assert!(is_low(), "a reserve that eats into the margin is low");
            drop(inner);
            assert!(!is_low());
            drop(outer);
            let after = remaining();
            assert!(
                (before - 1024..before + 1024).contains(&after),
                "{before} bytes before, {after} after the reserve is dropped"
            );
        })
        .expect("spawn");
    }

    /// A reserve travels with its context: the computation that runs while it waits sees
    /// its own stack whole, and the reserve is still in force when it resumes.
    #[test]
    fn a_reserve_stays_with_its_context() {
        on_stack(4 * 1024 * 1024, || {
            let before = remaining();
            let kept = reserve(1024 * 1024);
            let real = FLOOR.with(Cell::get) - 1024 * 1024;
            let job = replace_context(Context::on_floor(real));
            let waiting = remaining();
            let back = replace_context(job);
            assert_eq!(
                back,
                Context::on_floor(real),
                "the waiting context reserved nothing"
            );
            assert!(
                waiting + 1024 > before,
                "{waiting} of {before} bytes for the waiting context"
            );
            assert!(
                remaining() + 1024 * 1024 <= before + 1024,
                "the reserve is back in force"
            );
            drop(kept);
            assert!(remaining() + 1024 > before);
        })
        .expect("spawn");
    }

    /// Widening needs an open scope, keeps its bytes until the OUTERMOST scope closes
    /// (an inner scope closing gives back only its own), and refuses — changing nothing —
    /// a widening that would leave the calling frame less than the margin, while the
    /// neighbouring widening that leaves more is kept.
    #[test]
    fn a_widening_lasts_until_the_outermost_scope_closes() {
        on_stack(4 * 1024 * 1024, || {
            let before = remaining();
            assert!(!scoped());
            assert!(!widen(4096), "no scope: nothing would give the bytes back");
            assert_eq!(reserved(), 0);
            let outer = reserve(0);
            assert!(scoped());
            assert_eq!(outer.bytes(), 0);
            let inner = reserve(64 * 1024);
            assert!(
                widen(256 * 1024),
                "a widening that leaves the margin is kept"
            );
            assert_eq!(reserved(), 320 * 1024);
            let left = remaining();
            assert!(
                !widen(left - MARGIN_BYTES / 2),
                "a widening into the margin is refused"
            );
            assert_eq!(reserved(), 320 * 1024, "and changes nothing");
            assert!(widen(left - MARGIN_BYTES - 8192), "its neighbour is kept");
            let widened = 256 * 1024 + (left - MARGIN_BYTES - 8192);
            drop(inner);
            assert_eq!(
                reserved(),
                widened,
                "the inner scope gives back its own only"
            );
            assert!(scoped());
            drop(outer);
            assert_eq!(
                reserved(),
                0,
                "the outermost scope gives back every widening"
            );
            assert!(!scoped());
            let after = remaining();
            assert!(
                (before - 1024..before + 1024).contains(&after),
                "{before} bytes before, {after} after"
            );
        })
        .expect("spawn");
    }

    /// A widening travels with its context, like the scope it belongs to.
    #[test]
    fn a_widening_stays_with_its_context() {
        on_stack(4 * 1024 * 1024, || {
            let before = remaining();
            let scope = reserve(0);
            assert!(widen(1024 * 1024));
            let real = FLOOR.with(Cell::get) - 1024 * 1024;
            let job = replace_context(Context::on_floor(real));
            assert!(!scoped(), "the waiting context has no scope");
            assert!(!widen(4096));
            assert!(remaining() + 1024 > before);
            let back = replace_context(job);
            assert_eq!(back, Context::on_floor(real));
            assert!(scoped());
            assert!(remaining() + 1024 * 1024 <= before + 1024);
            drop(scope);
            assert!(remaining() + 1024 > before);
            assert_eq!(reserved(), 0);
        })
        .expect("spawn");
    }

    /// A walk scope that refuses inside a reserve and closes after the reserve is dropped
    /// puts back the real floor, not the raised one.
    #[test]
    fn a_refusal_latched_inside_a_reserve_restores_the_real_floor() {
        on_stack(4 * 1024 * 1024, || {
            let _ = remaining();
            let real = FLOOR.with(Cell::get);
            let refused = walk(|| {
                let kept = reserve(remaining() - MARGIN_BYTES / 2);
                assert!(
                    walk_is_low("reserved walk"),
                    "the reserve eats into the margin"
                );
                assert_eq!(FLOOR.with(Cell::get), EXHAUSTED);
                drop(kept);
                assert_eq!(
                    FLOOR.with(Cell::get),
                    EXHAUSTED,
                    "the refusal stays latched"
                );
            });
            assert_eq!(refused, Err("reserved walk"));
            assert_eq!(FLOOR.with(Cell::get), real, "the real floor is back");
            assert!(!is_low());
        })
        .expect("spawn");
    }

    /// `on_stack` runs its computation on a stack of its own, at least the size asked
    /// for: what the computation measures is that stack, not the caller's, and its value
    /// comes back.
    #[test]
    fn on_stack_runs_the_computation_on_a_stack_of_the_requested_size() {
        const BYTES: usize = 512 * 1024;
        let caller_sp = stack_pointer();
        let caller_floor = caller_sp - remaining();
        let (sp, left) =
            on_stack(BYTES, || (stack_pointer(), remaining())).expect("a 512 KiB thread starts");
        // The floor is the request, so what is left is the request less the frames already
        // live (64 KiB covers them), however large a stack the C library actually mapped.
        assert!(
            left >= BYTES - 64 * 1024,
            "{left} bytes left on a {BYTES}-byte stack"
        );
        assert!(
            !(caller_floor..=caller_sp).contains(&sp),
            "the computation ran on the caller's stack ({sp:#x} in {caller_floor:#x}..={caller_sp:#x})"
        );
        assert_eq!(on_stack(BYTES, || 7_u8).expect("runs"), 7);
    }

    /// A panic inside `on_stack`'s computation resumes on the caller with the original
    /// payload, so an assertion inside it fails the caller with its own message.
    #[test]
    fn on_stack_resumes_a_panic_with_its_own_payload() {
        let caught = std::panic::catch_unwind(|| {
            on_stack(256 * 1024, || -> () {
                panic!("the inner assertion's message")
            })
        })
        .expect_err("the panic reaches the caller");
        let message = caught
            .downcast_ref::<&str>()
            .copied()
            .expect("a string payload");
        assert_eq!(message, "the inner assertion's message");
    }

    /// The inline path refuses a request larger than the stack left above the running
    /// floor, typed, and runs its neighbour just inside it — the boundary drawn from a
    /// floor installed a known distance below the frame.
    #[test]
    fn an_over_floor_request_is_refused_and_an_in_floor_request_runs() {
        on_stack(2 * 1024 * 1024, || {
            let previous = replace_floor(stack_pointer() - 512 * 1024);
            let available = remaining();

            let over = on_current_stack(available + 4096, || unreachable!("not run"));
            match over {
                Err(StackError::ExceedsFloor {
                    requested,
                    available: reported,
                }) => {
                    assert_eq!(requested, available + 4096);
                    assert!(reported <= available, "{reported} of {available}");
                }
                other => panic!("an over-floor request is refused, got {other:?}"),
            }
            assert!(
                matches!(
                    on_current_stack(usize::MAX, || ()),
                    Err(StackError::ExceedsFloor { .. })
                ),
                "the largest request is refused"
            );

            let inside = on_current_stack(available - 4096, remaining)
                .expect("a request inside the floor runs");
            assert!(inside <= available - 4096, "{inside} of {available}");

            replace_floor(previous);
        })
        .expect("spawn");
    }

    /// The inline path gives its computation a fresh context of the requested size — a
    /// small request is inside the margin, a large one is not, no reserve scope of the
    /// caller's is visible — and puts the caller's context back afterwards.
    #[test]
    fn the_inline_path_runs_under_a_fresh_context_and_restores_the_caller_s() {
        on_stack(4 * 1024 * 1024, || {
            let _ = remaining();
            let kept = reserve(0);
            let floor = FLOOR.with(Cell::get);
            assert!(scoped());

            let (low, inner_scoped) =
                on_current_stack(MARGIN_BYTES / 2, || (is_low(), scoped())).expect("runs");
            assert!(low, "half the margin is inside it");
            assert!(
                !inner_scoped,
                "the caller's reserve scope stays with the caller"
            );
            assert!(
                !on_current_stack(4 * MARGIN_BYTES, is_low).expect("runs"),
                "four margins are not low"
            );

            assert!(scoped(), "the caller's scope is back");
            assert_eq!(FLOOR.with(Cell::get), floor, "the caller's floor is back");
            drop(kept);
        })
        .expect("spawn");
    }

    /// Both forms of [`on_stack`] start the closure without the caller's budget, and give
    /// it back. A caller past its budget has nothing left for the inline form.
    #[test]
    fn a_closure_on_a_stack_starts_without_the_caller_s_budget() {
        fn inside() -> (Depth, Result<usize, (usize, MarginRefusal)>) {
            (KEPT.with(|kept| kept.depth.get()), descend(8))
        }
        on_stack(1024 * 1024, || {
            let floor = FLOOR.with(Cell::get);
            replace_context(Context::on_depth(1));
            replace_floor(floor);
            let _level = level();
            let expected = (Depth::NONE, Ok(8));
            assert_eq!(on_stack(512 * 1024, inside).expect("a thread"), expected);
            assert_eq!(
                on_current_stack(512 * 1024, inside).expect("room"),
                expected
            );
            assert_eq!(descend(1), Err((0, MarginRefusal::Exhausted)));
            let _past = level();
            assert_eq!(on_stack(512 * 1024, inside).expect("a thread"), expected);
            assert!(matches!(
                on_current_stack(1, inside),
                Err(StackError::ExceedsFloor {
                    requested: 1,
                    available: 0
                })
            ));
        })
        .expect("spawn");
    }

    /// A thread `on_stack` starts has its floor from the request, so a failing system read
    /// does not touch it: a shallow computation is measured and runs, and a deep one is
    /// refused at the margin, exactly as when reads succeed.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_on_stack_thread_is_measured_while_system_reads_fail() {
        let (shallow, deep) = on_stack(512 * 1024, || {
            READ_FAILS.with(|fails| fails.set(true));
            (deeper(10, &check_margin), deeper(100, &check_margin))
        })
        .expect("spawn");
        assert_eq!(shallow, Ok(()), "40 KiB of frames leaves the margin");
        assert_eq!(
            deep,
            Err(MarginRefusal::Exhausted),
            "400 KiB eats the margin"
        );
    }

    /// The typed refusal says what was asked for and what was left.
    #[test]
    fn the_refusal_names_the_request_and_what_was_left() {
        let error = StackError::ExceedsFloor {
            requested: 2048,
            available: 1024,
        };
        assert_eq!(
            error.to_string(),
            "a 2048-byte stack was requested, but only 1024 bytes are left above the \
             running stack's floor"
        );
        assert!(std::error::Error::source(&error).is_none());
    }

    /// Runs `body` in a context with a budget of `levels` on a thread whose floor reads
    /// fail. The stack is far larger than what the cases use.
    #[cfg(not(target_arch = "wasm32"))]
    fn unmeasured<T: Send>(levels: usize, body: impl FnOnce() -> T + Send) -> T {
        on_stack_scoped(1024 * 1024, || {
            READ_FAILS.with(|fails| fails.set(true));
            replace_context(Context::on_depth(levels));
            body()
        })
        .expect("spawn")
    }

    /// Enters levels until one is refused or `wanted` are open, and returns how many a
    /// check admitted.
    fn descend(wanted: usize) -> Result<usize, (usize, MarginRefusal)> {
        fn enter(open: usize, wanted: usize) -> Result<usize, (usize, MarginRefusal)> {
            if open == wanted {
                return Ok(open);
            }
            let _level = level();
            check_margin().map_err(|refusal| (open, refusal))?;
            enter(open + 1, wanted)
        }
        enter(0, wanted)
    }

    /// The error of every read on a thread of [`unmeasured`].
    #[cfg(not(target_arch = "wasm32"))]
    const INJECTED: FloorError = FloorError::Read {
        call: "injected",
        code: 12,
    };

    /// A budget admits exactly its number of nested levels and refuses the next as
    /// ordinary exhaustion. Returned levels are given back, so the whole budget is there
    /// again, and siblings do not add up. A check that no level counts still refuses, and
    /// so does every level of a budget of 0.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_budget_of_levels_admits_its_number_and_refuses_the_next() {
        unmeasured(3, || {
            let unknown = Err(MarginRefusal::UnknownFloor(INJECTED));
            assert_eq!(check_margin(), unknown, "outside every level");
            for _ in 0..2 {
                assert_eq!(descend(3), Ok(3));
                assert_eq!(
                    descend(usize::MAX),
                    Err((3, MarginRefusal::Exhausted)),
                    "the fourth level"
                );
            }
            let _outer = level();
            assert!(!is_low());
            assert_eq!(descend(usize::MAX), Err((2, MarginRefusal::Exhausted)));
            assert_eq!(try_remaining(), Err(INJECTED), "a level has no bytes");
            assert_eq!(remaining(), 0);
            assert_eq!(reserve(4096).bytes(), 0);
            assert!(!widen(4096));
        });
        assert_eq!(
            unmeasured(0, || descend(1)),
            Err((0, MarginRefusal::Exhausted))
        );
    }

    /// A level that unwinds is given back like one that returns.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_unwinding_recursion_gives_its_levels_back() {
        unmeasured(4, || {
            let caught = std::panic::catch_unwind(|| {
                let _first = level();
                let _second = level();
                assert!(!is_low());
                std::panic::resume_unwind(Box::new("unwinds"));
            });
            assert!(caught.is_err());
            assert_eq!(KEPT.with(|kept| kept.depth.get()).open, 0);
            assert_eq!(descend(4), Ok(4));
        });
    }

    /// A walk past the budget latches exhaustion, and every later check in the scope
    /// refuses although its level is inside the budget. The scope gives the budget back. A
    /// refusal outside every level keeps its cause and stays latched as well.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_walk_past_the_budget_latches_its_refusal() {
        unmeasured(1, || {
            let refused = walk_with_cause(|| {
                let _first = level();
                assert!(!walk_is_low("first"));
                {
                    let _second = level();
                    assert!(walk_is_low("second"));
                }
                assert!(walk_is_low("a later level"));
            });
            assert_eq!(
                refused,
                Err(WalkRefusal {
                    construct: "second",
                    cause: MarginRefusal::Exhausted,
                })
            );
            let refused = walk_with_cause(|| {
                assert!(walk_is_low("uncounted"));
                let _level = level();
                assert!(walk_is_low("counted"));
            });
            assert_eq!(
                refused,
                Err(WalkRefusal {
                    construct: "uncounted",
                    cause: MarginRefusal::UnknownFloor(INJECTED),
                })
            );
            assert_eq!(descend(1), Ok(1));
        });
    }

    /// The open levels and the budget travel with their context.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_budget_of_levels_stays_with_its_context() {
        unmeasured(2, || {
            let _level = level();
            let job = replace_context(Context::on_depth(5));
            assert_eq!(descend(usize::MAX), Err((5, MarginRefusal::Exhausted)));
            assert_eq!(replace_context(job), Context::on_depth(5));
            assert_eq!(descend(usize::MAX), Err((1, MarginRefusal::Exhausted)));
        });
    }

    /// Where the floor is known both bounds hold: the count refuses while the stack has
    /// room, the margin refuses inside the budget, and the floor is back after each. A
    /// refusal that a walk latched past the budget stays latched when its level closes.
    #[test]
    fn a_budget_and_a_known_floor_both_hold() {
        on_stack(1024 * 1024, || {
            let floor = FLOOR.with(Cell::get);
            replace_context(Context::on_depth(3));
            replace_floor(floor);
            assert!(!is_low(), "outside every level the floor decides");
            assert_eq!(descend(3), Ok(3));
            assert_eq!(descend(usize::MAX), Err((3, MarginRefusal::Exhausted)));
            assert_eq!(FLOOR.with(Cell::get), floor);
            let refused = walk(|| {
                let _first = level();
                let kept = reserve(4096);
                {
                    let _levels = [level(), level(), level(), level()];
                    assert!(walk_is_low("past the budget"));
                }
                assert!(walk_is_low("inside the budget again"));
                drop(kept);
                assert_eq!(remaining(), 0);
            });
            assert_eq!(refused, Err("past the budget"));
            assert_eq!(FLOOR.with(Cell::get), floor);
            let _level = level();
            assert_eq!(
                deeper(225, &check_margin),
                Err(MarginRefusal::Exhausted),
                "900 KiB of frames eats the margin"
            );
            assert!(!is_low());
        })
        .expect("spawn");
    }

    /// Cases on a thread whose floor the operating system reports.
    #[cfg(all(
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
    ))]
    mod on_a_measured_thread {
        use super::*;
        use thin_rust_error::ErrorValue;

        /// A cached physical floor above the running frame is read again rather
        /// than reporting nothing left.
        /// Only on a target whose operating system reports the bound to read again.
        #[test]
        fn a_floor_above_the_frame_is_read_again() {
            let (low, left) = std::thread::Builder::new()
                .stack_size(1024 * 1024)
                .spawn(|| {
                    replace_floor(stack_pointer() + 4096);
                    (is_low(), remaining())
                })
                .expect("spawn")
                .join()
                .expect("read physical bounds");
            assert!(!low);
            assert!(left > MARGIN_BYTES, "{left} bytes left");
        }

        /// A floor read again inside a reserve — a native thread whose frame is found below
        /// the cached floor — is raised by what is reserved, so the reserve survives it.
        #[test]
        fn a_floor_read_again_keeps_the_reserve() {
            std::thread::Builder::new()
                .stack_size(4 * 1024 * 1024)
                .spawn(|| {
                    // The system's own report of this thread's floor: what a floor read again lands on.
                    let system_floor =
                        platform::stack_floor().expect("a supported platform reads a floor");
                    let kept = reserve(1024 * 1024);
                    // As if the thread had switched stacks: the cached floor is above the frame.
                    replace_floor(stack_pointer() + 4096);
                    let within = remaining();
                    assert_eq!(
                        FLOOR.with(Cell::get),
                        system_floor + 1024 * 1024,
                        "the floor read again is raised"
                    );
                    assert!(
                        (stack_pointer() - system_floor - 1024 * 1024 - 1024
                            ..stack_pointer() - system_floor - 1024 * 1024 + 1024)
                            .contains(&within),
                        "{within} bytes left inside a 1 MiB reserve"
                    );
                    drop(kept);
                    assert_eq!(FLOOR.with(Cell::get), system_floor);
                })
                .expect("spawn")
                .join()
                .expect("read physical bounds");
        }

        /// A deliberately larger physical mapping must not let a deeper frame
        /// escape the installed floor, including the bytes kept by nested reserves.
        #[test]
        fn installed_floor_does_not_widen_inside_nested_reserves() {
            std::thread::Builder::new()
                .stack_size(2 * 1024 * 1024)
                .spawn(|| {
                    let physical = platform::stack_floor().expect("native bounds");
                    let installed = stack_pointer() - 512 * 1024;
                    assert!(installed > physical + MARGIN_BYTES);
                    let native = replace_context(Context::on_floor(installed));

                    let outer = reserve(remaining() - MARGIN_BYTES - 64 * 1024);
                    assert!(!deeper(2, &is_low), "the neighbouring frame has room");
                    let inner = reserve(remaining() - 2048);
                    let (low, left) = deeper(2, &|| (is_low(), try_remaining()));
                    assert!(low, "the deeper frame must refuse with {left:?} left");
                    assert_eq!(left, Ok(0));
                    drop(inner);
                    assert!(!deeper(2, &is_low));
                    drop(outer);
                    assert_eq!(FLOOR.with(Cell::get), installed);

                    let adjacent = reserve(4096);
                    let refused = walk(|| {
                        let overflowing = reserve(usize::MAX - adjacent.bytes());
                        assert_eq!(reserved(), SATURATED_FLOOR - installed);
                        assert_eq!(try_remaining(), Ok(0));
                        let previous = replace_floor(EXHAUSTED);
                        assert_eq!(replace_floor(previous), EXHAUSTED);
                        assert!(walk_is_low("oversized reserve"));
                        let nested = walk(|| {
                            assert!(walk_is_low("nested exhaustion"));
                            drop(overflowing);
                            assert!(is_low(), "the nested refusal remains latched");
                        });
                        assert_eq!(nested, Err("nested exhaustion"));
                        assert!(is_low(), "the outer refusal remains latched");
                    });
                    assert_eq!(refused, Err("oversized reserve"));
                    assert!(!is_low());
                    assert_eq!(FLOOR.with(Cell::get), installed + adjacent.bytes());
                    drop(adjacent);
                    assert_eq!(FLOOR.with(Cell::get), installed);

                    replace_context(native);
                    assert!(remaining() > 512 * 1024);
                    assert_eq!(FLOOR.with(Cell::get), physical);
                })
                .expect("native thread")
                .join()
                .expect("guarded measurement");
        }

        /// A thread whose floor the operating system will not report is never unguarded: every
        /// measurement refuses (nothing left, low, nothing reserved or widened) and
        /// [`try_remaining`] names the failed call. Nothing is cached from the failure, so the
        /// neighbouring case — the same thread once a read succeeds — measures its real stack.
        #[test]
        fn an_unreadable_floor_refuses_every_check_and_recovers_when_a_read_succeeds() {
            let outcome = std::thread::Builder::new()
                .stack_size(2 * 1024 * 1024)
                .spawn(|| {
                    READ_FAILS.with(|fails| fails.set(true));
                    let refused = (
                        remaining(),
                        is_low(),
                        try_remaining(),
                        check_margin(),
                        reserve(4096).bytes(),
                        widen(4096),
                        scoped(),
                    );
                    let walk = walk_with_cause(|| {
                        assert!(walk_is_low("outer"));
                        READ_FAILS.with(|fails| fails.set(false));
                        let inner = walk_with_cause(|| {
                            assert!(walk_is_low("inner"));
                            assert_eq!(
                                try_remaining(),
                                Err(FloorError::Read {
                                    call: "injected",
                                    code: 12,
                                })
                            );
                        });
                        assert_eq!(
                            inner,
                            Err(WalkRefusal {
                                construct: "inner",
                                cause: MarginRefusal::UnknownFloor(FloorError::Read {
                                    call: "injected",
                                    code: 12,
                                }),
                            })
                        );
                    });
                    let recovered = (is_low(), try_remaining());
                    (refused, walk, recovered)
                })
                .expect("spawn")
                .join()
                .expect("the thread runs");
            let (refused, walk, recovered) = outcome;
            let error = FloorError::Read {
                call: "injected",
                code: 12,
            };
            assert_eq!(
                refused,
                (
                    0,
                    true,
                    Err(error),
                    Err(MarginRefusal::UnknownFloor(error)),
                    0,
                    false,
                    false
                )
            );
            assert_eq!(
                walk,
                Err(WalkRefusal {
                    construct: "outer",
                    cause: MarginRefusal::UnknownFloor(error),
                })
            );
            let walk = walk.unwrap_err();
            let fields = thin_rust_testkit::error_capture::Capture::read(&walk);
            assert!(matches!(
                fields.field("construct"),
                ErrorValue::Code("outer")
            ));
            assert!(matches!(
                fields.child("cause").child("cause").field("code"),
                ErrorValue::Signed(12)
            ));
            assert!(!recovered.0, "a thread whose floor reads is not low");
            assert!(recovered.1.is_ok_and(|left| left > MARGIN_BYTES));
        }

        /// A budget admits a level only while no floor is known. A failed read does not
        /// admit a frame below a floor that was read before, nor one inside a reserve.
        #[test]
        fn a_budget_does_not_replace_a_known_floor_when_a_read_fails() {
            std::thread::Builder::new()
                .stack_size(1024 * 1024)
                .spawn(|| {
                    replace_context(Context::on_depth(5));
                    let _level = level();
                    let kept = reserve(4096);
                    assert_eq!(kept.bytes(), 4096);
                    READ_FAILS.with(|fails| fails.set(true));
                    let refused = Err(MarginRefusal::UnknownFloor(INJECTED));
                    let read = FLOOR.with(|cell| cell.replace(stack_pointer() + 4096));
                    assert_eq!(check_margin(), refused, "below a floor that was read");
                    FLOOR.with(|cell| cell.set(UNKNOWN));
                    assert_eq!(check_margin(), refused, "inside a reserve");
                    FLOOR.with(|cell| cell.set(read));
                    assert_eq!(check_margin(), Ok(()));
                    drop(kept);
                    FLOOR.with(|cell| cell.set(UNKNOWN));
                    assert_eq!(check_margin(), Ok(()), "the budget alone");
                })
                .expect("spawn")
                .join()
                .expect("refusals");
        }

        /// What the checks answer `levels` frames of 4 KiB down, with and without a reserve and
        /// in a walk.
        fn answers(levels: usize) -> impl PartialEq + core::fmt::Debug + use<> {
            deeper(levels, &|| {
                let plain = (try_remaining(), is_low(), check_margin());
                let kept = reserve(64 * 1024);
                let raised = (kept.bytes(), widen(32 * 1024), try_remaining(), is_low());
                drop(kept);
                let walked = walk_with_cause(|| walk_is_low("walk"));
                (plain, raised, walked, reserved(), scoped(), remaining())
            })
        }

        /// The platform's floor and the same floor installed by a host give equal answers from
        /// the same frame at every depth, from far above the margin to inside it. The second is
        /// the base path, which has no unsafe code.
        #[test]
        fn the_platform_s_floor_and_the_base_path_give_equal_answers() {
            std::thread::Builder::new()
                .stack_size(512 * 1024)
                .spawn(|| {
                    let physical = platform::stack_floor().expect("native bounds");
                    let contexts = [Context::on_floor(UNKNOWN), Context::on_floor(physical)];
                    // A thread may get a cached stack larger than its request, so the depths
                    // follow from the stack it has: far above the margin, just above it and
                    // 32 KiB inside it.
                    let frame = (deeper(16, &remaining) - deeper(32, &remaining)) / 16;
                    let above = (remaining() - MARGIN_BYTES * 2) / frame;
                    let mut inside = above;
                    while !deeper(inside, &is_low) {
                        inside += 1;
                    }
                    let depths = [0, above, inside + 8];
                    let mut low = Vec::new();
                    for levels in depths {
                        let [read, installed] = contexts.map(|context| {
                            replace_context(context);
                            let answers = answers(levels);
                            (answers, FLOOR.with(Cell::get), deeper(levels, &is_low))
                        });
                        assert_eq!(read, installed, "{levels} frames down");
                        assert_eq!(read.1, physical);
                        low.push(read.2);
                    }
                    assert_eq!(low, [false, false, true], "both sides of the margin");
                })
                .expect("spawn")
                .join()
                .expect("equal answers");
        }
    }
}

/// Overwrites the next `N` bytes of the stack below the caller with zeros.
///
/// The store is best effort: the compiler controls the layout of the stack and
/// may keep copies in registers. Call it from a function that is never inlined,
/// at the depth where the work whose stack is covered also began. The caller
/// chooses `N` for the stack its work uses.
#[inline(never)]
pub fn cover_stack<const N: usize>() {
    core::hint::black_box(&mut [0_u8; N]);
}

/// Runs `work` and then overwrites the next `N` bytes of the stack below the caller.
///
/// `work` runs in a function that is never inlined, and [`cover_stack`] is called
/// from the same place, so both begin at the same depth and the frame of `work` is
/// covered with all that it calls. The frame of the caller is not. `work` therefore
/// keeps every secret in variables of its own or behind a reference.
#[inline]
pub fn covered<const N: usize>(work: impl FnOnce()) {
    #[inline(never)]
    fn run(work: impl FnOnce()) {
        work();
    }
    run(work);
    cover_stack::<N>();
}
