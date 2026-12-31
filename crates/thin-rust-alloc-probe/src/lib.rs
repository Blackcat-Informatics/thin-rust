// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! One counting allocator and the two measurement windows that read it.
//!
//! An allocation claim such as "iteration allocates nothing" or "this phase
//! costs N allocations" is operational: a `#[global_allocator]` counts, a
//! window brackets the measured region, and the numbers come out the other
//! side. Every such claim needs the same instrument, so it lives here once.
//! A copy per test file is free to drift in what it counts and in which
//! threads it counts on.
//!
//! # The allocator is installed by the binary, not by this crate
//!
//! `#[global_allocator]` may be declared exactly once per binary, so this crate
//! cannot declare it for you. It supplies the type; each test, bench or example
//! registers it:
//!
//! ```ignore
//! #[global_allocator]
//! static GLOBAL: thin_rust_alloc_probe::CountingAllocator = thin_rust_alloc_probe::CountingAllocator;
//! ```
//!
//! # The two windows measure different quantities — pick by situation
//!
//! [`CurrentThreadWindow`] and [`WholeProcessWindow`] are not two flavours of
//! one measurement. They answer different questions, and the wrong one does not
//! fail loudly: it returns a plausible number that means nothing.
//!
//! * [`CurrentThreadWindow`] counts only what the thread that opened it
//!   allocated. Use it in `cargo test`, where the harness runs a binary's test
//!   functions **concurrently** over one global allocator: a process-wide
//!   counter there is contaminated by whatever a sibling test happened to be
//!   doing between the two snapshots, so the same assertion passes or fails
//!   depending on scheduling. Its hazard is the mirror image — if the measured
//!   code fans out over the pool, the worker threads' allocations happen
//!   somewhere this window cannot see, and a parallel phase is reported as
//!   nearly free.
//! * [`WholeProcessWindow`] counts every thread. Use it when the measured code
//!   is parallel — a validation pass that fans out above a size threshold, for
//!   instance, which is precisely the regime whose allocation behaviour is worth
//!   measuring. Its hazard is the one above in reverse: opened inside a
//!   `cargo test` binary it will happily attribute a sibling test's traffic to
//!   the region under measurement.
//!
//! # Four quantities, kept apart
//!
//! [`Measurement`] reports allocation **count**, **requested bytes**, **retained
//! bytes** and **peak working bytes** separately, and there is deliberately no
//! blended figure. A phase that allocates and frees one large buffer repeatedly
//! has high traffic and a modest peak; a phase that assembles one large
//! structure has the reverse. Collapsing the four would erase exactly the
//! distinction that makes an allocation report worth reading.
//!
//! # What "counted" means, precisely
//!
//! * `alloc` and `realloc` each record **one** allocation, on success only.
//!   `alloc_zeroed` is the default `GlobalAlloc` implementation, which calls
//!   `alloc`, so it is counted there.
//! * `realloc` adds its **new** size to the requested-byte traffic, and moves
//!   live bytes by the difference between the new and old layouts.
//! * `dealloc` and the shrinking half of `realloc` move live bytes down. They
//!   never reduce the allocation count or the requested-byte traffic, which are
//!   monotone within a window by construction.
//! * Live bytes are layout sizes, not what the system allocator actually mapped.
//!   The figures are the program's demand, which is the quantity a code change
//!   moves; they are not an RSS measurement.
//!
//! The crate's `OPTIMIZATIONS.md` describes how to use the figures.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};

/// What one measurement window observed, in four quantities that are never
/// combined into one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Measurement {
    /// How many successful `alloc`/`realloc` calls happened inside the window.
    pub allocations: u64,
    /// Total bytes requested through the allocator inside the window, including
    /// memory that was freed again before the window closed. This is allocator
    /// *traffic*, not a footprint.
    pub requested_bytes: u64,
    /// The change in live bytes across the window: what the measured region's
    /// result is still holding when the window closes.
    ///
    /// Signed, and legitimately negative for a region that frees more than it
    /// allocates (a `WholeProcessWindow` sees only the frees that occur inside
    /// it, so releasing a structure built before the window opened reads as a
    /// negative retention).
    ///
    /// # Reading this from a [`CurrentThreadWindow`]: it is a per-thread
    /// ledger, not process-wide ownership accounting
    ///
    /// When this [`Measurement`] came from a [`CurrentThreadWindow`], this
    /// field is the OPENING THREAD's live-byte delta — `alloc`/`dealloc`
    /// calls made ON THAT THREAD, nothing else. It does not track which
    /// thread logically *owns* a buffer, only which thread's ledger recorded
    /// the call. A buffer allocated on the window's thread and later freed by
    /// a different thread (a pool worker, a spawned thread the caller
    /// handed it to) never records a `dealloc` on the opening thread's
    /// ledger, so it reads here as still retained even though it has, in
    /// fact, been freed. The mirror case under-reports: a buffer allocated on
    /// another thread and freed on the window's thread lowers this thread's
    /// live-byte count (and can drive it negative) for a buffer this window
    /// never saw allocated. Both are the ledger doing exactly what it is
    /// documented to do — count this thread's calls — not a bug; the bug
    /// would be trusting this figure as ownership accounting when allocation
    /// and deallocation of the measured region's results can cross threads.
    /// When ownership crosses threads, use [`WholeProcessWindow`] instead: it
    /// reads one ledger that every thread's `alloc`/`dealloc` calls update,
    /// so a cross-thread free is still counted against the region that freed
    /// it.
    pub retained_bytes: i64,
    /// The largest working-set span observed during the window: the
    /// high-water mark of live bytes minus the low-water mark, both measured
    /// relative to the live-byte level the window held when it opened.
    ///
    /// Both marks are anchored at the value live bytes held at open, so the
    /// low-water mark can never rise above that anchor and the high-water
    /// mark can never fall below it — the span is therefore non-negative by
    /// construction. In the common case, where nothing allocated before the
    /// window is freed inside it, the low-water mark never drops below the
    /// anchor and this is exactly the old high-water-mark-relative-to-open
    /// figure: a previously reported number does not move. The only case
    /// where it changes is the one that used to be wrong — a window (chiefly
    /// [`WholeProcessWindow`]) freeing memory that was allocated before it
    /// opened, which used to pull live below the anchor and depress the
    /// reported peak below the measured region's true working set. Fixing
    /// that can only move this figure upward, never down.
    ///
    /// From a [`CurrentThreadWindow`], both marks derive from the same
    /// per-thread live-byte cell as [`Measurement::retained_bytes`], so this
    /// span carries the identical cross-thread-ownership caveat documented
    /// there: it is the opening thread's high-water span, not the measured
    /// region's, when the region's allocations and deallocations do not all
    /// happen on that one thread.
    pub peak_working_bytes: i64,
}

/// Widen a layout size, saturating rather than wrapping on a size no allocator
/// could ever have served.
fn widen_u64(size: usize) -> u64 {
    u64::try_from(size).unwrap_or(u64::MAX)
}

/// The signed widening of [`widen_u64`], for the live-byte ledger.
fn widen_i64(size: usize) -> i64 {
    i64::try_from(size).unwrap_or(i64::MAX)
}

// ---------------------------------------------------------------------------
// Per-thread accounting
// ---------------------------------------------------------------------------

/// A measurement with successful allocator calls separated by kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DetailedMeasurement {
    /// The same totals returned by the ordinary window.
    pub measurement: Measurement,
    /// Successful calls that created new allocations, including zeroed storage.
    pub fresh_allocations: u64,
    /// Successful calls to resize existing allocations.
    pub reallocations: u64,
}

/// The counts of a report line: allocations, resizes, requested bytes and the peak.
impl core::fmt::Display for DetailedMeasurement {
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            out,
            "{} allocations, {} resizes, {} bytes requested, {} at the peak",
            self.fresh_allocations,
            self.reallocations,
            self.measurement.requested_bytes,
            self.measurement.peak_working_bytes,
        )
    }
}

/// Another window already holds this ledger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowBusy;

impl core::fmt::Display for WindowBusy {
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        out.write_str("a measurement window is already open")
    }
}

impl std::error::Error for WindowBusy {}

#[derive(Clone, Copy, Default)]
struct Ledger {
    fresh: u64,
    resizes: u64,
    requested: u64,
    live: i64,
    peak: i64,
    trough: i64,
}

impl Ledger {
    fn snapshot(self) -> DetailedMeasurement {
        DetailedMeasurement {
            measurement: Measurement {
                allocations: self.fresh.saturating_add(self.resizes),
                requested_bytes: self.requested,
                retained_bytes: self.live,
                peak_working_bytes: self.peak.saturating_sub(self.trough),
            },
            fresh_allocations: self.fresh,
            reallocations: self.resizes,
        }
    }
}

struct ThreadLedger {
    open: Cell<bool>,
    fresh: Cell<u64>,
    resizes: Cell<u64>,
    requested: Cell<u64>,
    live: Cell<i64>,
    peak: Cell<i64>,
    trough: Cell<i64>,
}

impl ThreadLedger {
    fn start(&self) -> bool {
        if self.open.replace(true) {
            return false;
        }
        self.fresh.set(0);
        self.resizes.set(0);
        self.requested.set(0);
        self.live.set(0);
        self.peak.set(0);
        self.trough.set(0);
        true
    }
}

thread_local! {
    // Constant initialization and no destructor keep allocator entry allocation-free.
    static THREAD: ThreadLedger = const { ThreadLedger {
        open: Cell::new(false), fresh: Cell::new(0), resizes: Cell::new(0),
        requested: Cell::new(0), live: Cell::new(0), peak: Cell::new(0), trough: Cell::new(0),
    } };
}

// Valid GlobalAlloc layouts and resize requests have nonzero sizes. Zero
// denotes the missing side of an ordinary allocation or deallocation.
fn record(old: usize, new: usize) {
    let _ = THREAD.try_with(|ledger| {
        if !ledger.open.get() {
            return;
        }
        let mut live = ledger.live.get();
        if old != 0 {
            live = live.saturating_sub(widen_i64(old));
            if live < ledger.trough.get() {
                ledger.trough.set(live);
            }
        }
        if new != 0 {
            let calls = if old == 0 {
                &ledger.fresh
            } else {
                &ledger.resizes
            };
            calls.set(calls.get().saturating_add(1));
            ledger
                .requested
                .set(ledger.requested.get().saturating_add(widen_u64(new)));
            live = live.saturating_add(widen_i64(new));
            if live > ledger.peak.get() {
                ledger.peak.set(live);
            }
        }
        ledger.live.set(live);
    });
    if process_enter() {
        process_record(old, new);
        process_leave();
    }
}

// ---------------------------------------------------------------------------
// Whole-process accounting
// ---------------------------------------------------------------------------

/// High bit of [`PROCESS_STATE`]: set while a [`WholeProcessWindow`] is
/// armed.
const PROCESS_ARMED_BIT: u64 = 1 << 63;
/// The remaining bits of [`PROCESS_STATE`]: how many recorders are currently
/// inside the counted region, between their armed check and their counter
/// updates.
const PROCESS_COUNT_MASK: u64 = !PROCESS_ARMED_BIT;

/// Whether the process-wide ledger is armed, and how many recorders are
/// currently between their armed check and their counter updates, packed
/// into one word.
///
/// The two used to be a separate `AtomicBool` for armed and nothing at all
/// tracking in-flight recorders. That let a recorder pass the armed check,
/// get preempted, and only touch the counters after `close()` had already
/// sampled them — or, worse, after a later `open()` had zeroed them and
/// re-armed, in which case the stale recorder's update landed on the NEXT
/// window instead of the one it observed as armed. Packing the flag and the
/// count into one word lets the check and the registration happen as a
/// single compare-exchange (see [`process_enter`]), so a recorder can never
/// register against a window that has already started closing, and closing
/// can wait for exactly the recorders it let in (see
/// [`process_disarm_and_drain`]).
///
/// The process ledger uses atomics
/// shared by every thread, and keeping it is not free on a parallel
/// workload. It is therefore armed only for the duration of a
/// [`WholeProcessWindow`], so a bench that measures *time* outside its probe
/// windows pays one `Acquire` load per allocation and nothing else. The load
/// is `Acquire` rather than `Relaxed` because entry has to pair with the
/// `Release` that clears the armed bit in [`process_disarm_and_drain`], or a
/// recorder could still observe "armed" after the bit was already cleared.
static PROCESS_STATE: AtomicU64 = AtomicU64::new(0);
/// Whether a [`WholeProcessWindow`] token is outstanding; the nesting guard.
static PROCESS_WINDOW_HELD: AtomicBool = AtomicBool::new(false);
/// Successful new allocations on every thread since the window opened.
static PROCESS_FRESH: AtomicU64 = AtomicU64::new(0);
/// Successful resizes since the window opened.
static PROCESS_RESIZES: AtomicU64 = AtomicU64::new(0);
/// Bytes requested on every thread since the window opened.
static PROCESS_REQUESTED_BYTES: AtomicU64 = AtomicU64::new(0);
/// Live bytes, relative to the open of the window (which zeroes it).
static PROCESS_LIVE_BYTES: AtomicI64 = AtomicI64::new(0);
/// High-water mark of [`PROCESS_LIVE_BYTES`] since the window opened.
static PROCESS_PEAK_BYTES: AtomicI64 = AtomicI64::new(0);
/// Low-water mark of [`PROCESS_LIVE_BYTES`] since the window opened.
static PROCESS_TROUGH_BYTES: AtomicI64 = AtomicI64::new(0);

/// Try to enter the counted region: atomically check the armed bit and, if
/// set, register one more in-flight recorder in [`PROCESS_STATE`].
///
/// The check and the registration happen in the same compare-exchange on
/// purpose. Two separate steps — load the bit, then increment a count — would
/// leave a window between them wide enough for `close()` to disarm and drain
/// through it: the recorder would have observed "armed" but not yet be
/// counted, `close()` would see zero in-flight and sample, and the recorder
/// would then update counters a later window may already have zeroed. The
/// CAS below closes that: a recorder is either counted before it can be
/// missed, or it never gets past the check at all.
///
/// Returns `false` (a single `Acquire` load, nothing else) when no window is
/// armed, which is the fast path this ledger promises outside a
/// [`WholeProcessWindow`].
fn process_enter() -> bool {
    loop {
        let state = PROCESS_STATE.load(Ordering::Acquire);
        if state & PROCESS_ARMED_BIT == 0 {
            return false;
        }
        if PROCESS_STATE
            .compare_exchange_weak(state, state + 1, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            return true;
        }
    }
}

/// Leave the counted region entered via [`process_enter`].
///
/// `Release` so that the counter updates the caller just made happen-before
/// [`process_disarm_and_drain`]'s spin observes the decremented count — the
/// half of the pairing that lets a drain trust a zero count as "no recorder
/// is still touching the counters", not just "no recorder is still counted".
fn process_leave() {
    PROCESS_STATE.fetch_sub(1, Ordering::Release);
}

/// Disarm the ledger and wait for every recorder already inside the counted
/// region to leave it.
///
/// Once the armed bit is cleared, [`process_enter`]'s compare-exchange can
/// never succeed again — it only ever succeeds while the bit is still set —
/// so the in-flight count is monotonically non-increasing from this point on
/// and the spin below is guaranteed to terminate. Callers must run this
/// before sampling or zeroing the counters: it is what makes "no window is
/// open" mean "no thread is still updating the counters", not just "no
/// thread will start".
fn process_disarm_and_drain() {
    PROCESS_STATE.fetch_and(!PROCESS_ARMED_BIT, Ordering::AcqRel);
    while PROCESS_STATE.load(Ordering::Acquire) & PROCESS_COUNT_MASK != 0 {
        std::hint::spin_loop();
    }
}

// One admission and one live-byte transition per successful operation.
// The low mark includes the old layout leaving before the new one enters.
// Closing drains the entire operation before sampling either counter.
fn process_record(old: usize, new: usize) {
    let delta = widen_i64(new) - widen_i64(old);
    let before = PROCESS_LIVE_BYTES.fetch_add(delta, Ordering::Relaxed);
    if old != 0 {
        let low = before.saturating_sub(widen_i64(old));
        if low < PROCESS_TROUGH_BYTES.load(Ordering::Relaxed) {
            PROCESS_TROUGH_BYTES.fetch_min(low, Ordering::Relaxed);
        }
    }
    if new != 0 {
        let calls = if old == 0 {
            &PROCESS_FRESH
        } else {
            &PROCESS_RESIZES
        };
        calls.fetch_add(1, Ordering::Relaxed);
        PROCESS_REQUESTED_BYTES.fetch_add(widen_u64(new), Ordering::Relaxed);
        let high = before.saturating_add(delta);
        if high > PROCESS_PEAK_BYTES.load(Ordering::Relaxed) {
            PROCESS_PEAK_BYTES.fetch_max(high, Ordering::Relaxed);
        }
    }
}

fn process_calls() -> u64 {
    PROCESS_FRESH
        .load(Ordering::Relaxed)
        .saturating_add(PROCESS_RESIZES.load(Ordering::Relaxed))
}

// ---------------------------------------------------------------------------
// The allocator
// ---------------------------------------------------------------------------

/// A pass-through global allocator that feeds both ledgers.
///
/// Register it in the binary that does the measuring:
///
/// ```ignore
/// #[global_allocator]
/// static GLOBAL: thin_rust_alloc_probe::CountingAllocator = thin_rust_alloc_probe::CountingAllocator;
/// ```
///
/// One type serves both windows on purpose. A binary has exactly one global
/// allocator, and one benchmark can need both measurements in one process:
/// per-thread figures for its single-threaded probes and whole-process
/// figures for its parallel phases. Two mutually exclusive allocator types
/// could not serve it. The choice a caller makes is which **window** to
/// open, and the window names say what they measure.
#[derive(Clone, Copy, Debug, Default)]
pub struct CountingAllocator;

// SAFETY: every method delegates to `System` with the caller's exact pointer,
// layout and size; the only added behaviour is counter arithmetic, which owns
// no memory and can never make the returned pointer wrong.
#[expect(
    unsafe_code,
    reason = "a global allocator is an unsafe trait; each method forwards the exact arguments of its caller to the system allocator"
)]
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: delegated with the caller's exact layout.
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            record(0, layout.size());
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        record(layout.size(), 0);
        // SAFETY: delegated with the caller's exact pointer and layout.
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: delegated with the caller's exact pointer, layout and size.
        let resized = unsafe { System.realloc(pointer, layout, new_size) };
        if !resized.is_null() {
            record(layout.size(), new_size);
        }
        resized
    }
}

// ---------------------------------------------------------------------------
// The windows
// ---------------------------------------------------------------------------

/// A measurement window over **the allocations made on the thread that opened
/// it**.
///
/// This is the window for `cargo test`. The harness runs a binary's test
/// functions concurrently over one `#[global_allocator]`, so a process-wide
/// counter is contaminated by whatever a sibling test allocated between the two
/// snapshots, and an assertion written over it passes or fails by scheduling
/// luck. A per-thread ledger isolates the measuring thread whatever the harness
/// does.
///
/// # Hazard: it cannot see other threads
///
/// If the measured region fans out — the pool, a scoped thread pool, a spawned
/// worker — this window misses their allocations and can report the phase as
/// almost free. That is a silently wrong number, not an error. When the region
/// under measurement is parallel, [`WholeProcessWindow`] is the only correct
/// choice.
///
/// # Hazard: its byte fields are a per-thread ledger, not ownership accounting
///
/// [`Measurement::retained_bytes`] and [`Measurement::peak_working_bytes`]
/// read this window's OPENING THREAD's live-byte cell — they track which
/// thread's `alloc`/`dealloc` calls the counting allocator recorded, not
/// which thread logically owns the memory. If the measured region hands a
/// buffer it allocated to another thread, and that thread is the one that
/// drops it, no `dealloc` is ever recorded against the opening thread's
/// ledger, so the buffer reads here as still retained after it has actually
/// been freed. The inverse also happens: a buffer allocated elsewhere and
/// freed on this thread lowers this thread's live-byte count for memory this
/// window never saw allocated, which can even drive the reported trough (and
/// so the peak span) below what the opening thread's own work produced. Both
/// readings are the ledger doing exactly what it is documented to do; the
/// mistake would be reading them as a process-wide ownership account when the
/// measured region's allocations and frees do not all happen on the one
/// thread that opened the window. [`WholeProcessWindow`] is the correct
/// choice whenever object ownership can cross threads, precisely because it
/// reads one ledger every thread's calls update, so a cross-thread free is
/// still counted against the region that freed it rather than misattributed
/// to whichever thread happened to hold the token.
///
/// The window is neither `Send` nor `Sync`: the thread that opens it is the
/// thread it measures, and moving the token elsewhere would read a ledger that
/// is not the one it opened over.
#[derive(Debug)]
pub struct CurrentThreadWindow {
    /// Pins the token to its thread, and to the scope that opened it.
    thread_bound: PhantomData<*const ()>,
}

impl CurrentThreadWindow {
    /// Open a window over the current thread's allocations.
    ///
    /// Allocates nothing itself, which is what lets a zero-allocation claim be
    /// measured with it.
    ///
    /// # Panics
    ///
    /// If a window is already open on this thread. Nesting is a programming
    /// error rather than a supported mode: the inner window would re-pin the
    /// shared high-water mark and the outer one would then report a peak it
    /// never saw.
    #[must_use]
    pub fn open() -> Self {
        assert!(
            THREAD.with(ThreadLedger::start),
            "a CurrentThreadWindow is already open on this thread"
        );
        Self {
            thread_bound: PhantomData,
        }
    }

    /// Start counting on this thread.
    ///
    /// # Errors
    /// Returns [`WindowBusy`] without changing an existing window on this thread.
    pub fn try_open() -> Result<Self, WindowBusy> {
        THREAD
            .with(ThreadLedger::start)
            .then_some(())
            .ok_or(WindowBusy)?;
        Ok(Self {
            thread_bound: PhantomData,
        })
    }

    /// Read the window without closing it.
    #[must_use]
    pub fn sample(&self) -> Measurement {
        self.sample_detailed().measurement
    }

    /// Read the window with separate counts for new allocations and resizes.
    #[must_use]
    pub fn sample_detailed(&self) -> DetailedMeasurement {
        THREAD.with(|ledger| {
            Ledger {
                fresh: ledger.fresh.get(),
                resizes: ledger.resizes.get(),
                requested: ledger.requested.get(),
                live: ledger.live.get(),
                peak: ledger.peak.get(),
                trough: ledger.trough.get(),
            }
            .snapshot()
        })
    }

    /// Close the window and separate new allocations from resizes.
    #[must_use]
    pub fn close_detailed(self) -> DetailedMeasurement {
        self.sample_detailed()
    }

    /// Close the window, returning what it observed.
    ///
    /// The measurement is taken before the token drops, so it describes the
    /// region the window bracketed and not whatever the caller does next.
    #[must_use]
    pub fn close(self) -> Measurement {
        self.sample()
    }
}

impl Drop for CurrentThreadWindow {
    fn drop(&mut self) {
        // Releasing the nesting guard on drop rather than only in `close` is
        // what makes an early return or a panicking assertion inside the
        // measured region leave the thread usable for the next window.
        let _ = THREAD.try_with(|ledger| ledger.open.set(false));
    }
}

/// A measurement window over **the allocations made on every thread** while it
/// is open.
///
/// This is the window for parallel code. When work fans out over worker
/// threads, the allocations worth measuring happen on those threads; a
/// [`CurrentThreadWindow`] would miss them entirely and report the parallel
/// path as the cheapest one in the run.
///
/// While no window is open the process-wide ledger is not kept at all, so a
/// timed benchmark that opens a window only around its probe pays one
/// `Acquire` load per allocation the rest of the time.
///
/// # Hazard: it cannot separate the measured region from the rest of the process
///
/// Anything else running concurrently is counted. In a `cargo test` binary,
/// where the harness runs test functions concurrently over one allocator, that
/// means a sibling test's traffic lands in this measurement — and the resulting
/// figure changes run to run for reasons that have nothing to do with the code
/// under test. In a test binary, [`CurrentThreadWindow`] is the correct choice
/// unless the measured region is itself parallel, in which case the test must
/// also be the only thing running.
#[derive(Debug)]
pub struct WholeProcessWindow(());

impl WholeProcessWindow {
    /// Open a window over the whole process, zeroing the ledger and arming it.
    ///
    /// # Panics
    ///
    /// If a window is already open. The process-wide ledger has exactly one
    /// set of counters, so two live windows would each report the union of both
    /// regions while appearing to report their own.
    #[must_use]
    pub fn open() -> Self {
        assert!(Self::start(), "a WholeProcessWindow is already open");
        Self(())
    }

    /// Start counting on all threads.
    ///
    /// # Errors
    /// Returns [`WindowBusy`] without changing an existing process window.
    pub fn try_open() -> Result<Self, WindowBusy> {
        Self::start().then_some(()).ok_or(WindowBusy)?;
        Ok(Self(()))
    }

    fn start() -> bool {
        if PROCESS_WINDOW_HELD.swap(true, Ordering::AcqRel) {
            return false;
        }
        PROCESS_FRESH.store(0, Ordering::Relaxed);
        PROCESS_RESIZES.store(0, Ordering::Relaxed);
        PROCESS_REQUESTED_BYTES.store(0, Ordering::Relaxed);
        PROCESS_LIVE_BYTES.store(0, Ordering::Relaxed);
        PROCESS_PEAK_BYTES.store(0, Ordering::Relaxed);
        PROCESS_TROUGH_BYTES.store(0, Ordering::Relaxed);
        // Release: every thread that observes the armed bit must also observe
        // the zeroed counters, or it would add to a total from the last
        // window. The in-flight count starts at zero here because the
        // previous window's `Drop` ran `process_disarm_and_drain` — which
        // waits for the count to reach zero — before it released
        // `PROCESS_WINDOW_HELD`, and the swap above proves this `open`
        // could not have run until that release happened.
        PROCESS_STATE.store(PROCESS_ARMED_BIT, Ordering::Release);
        true
    }

    /// Read the window without closing it. Concurrent updates may be in flight.
    #[must_use]
    pub fn sample(&self) -> Measurement {
        self.sample_detailed().measurement
    }

    /// Read separate counts. Use [`Self::close_detailed`] for a drained snapshot.
    #[must_use]
    pub fn sample_detailed(&self) -> DetailedMeasurement {
        Ledger {
            fresh: PROCESS_FRESH.load(Ordering::Relaxed),
            resizes: PROCESS_RESIZES.load(Ordering::Relaxed),
            requested: PROCESS_REQUESTED_BYTES.load(Ordering::Relaxed),
            live: PROCESS_LIVE_BYTES.load(Ordering::Relaxed),
            peak: PROCESS_PEAK_BYTES.load(Ordering::Relaxed),
            trough: PROCESS_TROUGH_BYTES.load(Ordering::Relaxed),
        }
        .snapshot()
    }

    /// Measure ONE LEG of this window's work, without disturbing what this
    /// window goes on to report.
    ///
    /// A window reports one number for everything it did. That is the right
    /// answer to "what must the memory ceiling hold?" and the wrong answer to
    /// "which half of this workload costs that?" — and the second question is
    /// the one that attributes a change to the thing that was changed. A leg
    /// measured here answers it: two ways of doing the same work, metered at
    /// the same scale with the same data already resident, so what is compared
    /// is the ADDITIONAL residency each way requires rather than the residency
    /// they share.
    ///
    /// # This is the only legal nesting, and `&self` is what makes it legal
    ///
    /// [`WholeProcessWindow::open`] panics if a window is already open, because
    /// two live windows over one set of counters would each report the union of
    /// both regions while appearing to report their own. That guard is not
    /// weakened here and must never be: a leg is reachable only through a
    /// window that is already open, so it cannot reach `open` at all.
    ///
    /// # The restore is load-bearing — do not remove it
    ///
    /// Anchoring the marks at the leg's start is what lets the leg report its
    /// own span, and it necessarily discards the enclosing window's marks. They
    /// are handed back afterwards, folded with the leg's own. Without that, an
    /// enclosing window's reported peak silently becomes "whatever happened
    /// after the last leg" — a number that is wrong in the direction that looks
    /// like an improvement, and that is produced entirely by the act of
    /// measuring. That failure has already been observed once on this probe: an
    /// early run reported a workload peak falling to 122 MB, and none of it was
    /// real.
    ///
    /// Both ends are recorder-safe against a concurrent thread: the marks are
    /// established with `swap` and folded back with `fetch_max`/`fetch_min`, so no
    /// update can be lost in a gap between a read and a write. What a leg cannot do
    /// is decide WHICH region an allocation on another thread belongs to — see below.
    ///
    /// # What a leg charges
    ///
    /// Every thread, exactly as the enclosing window does — so a leg that fans
    /// out over the pool is charged for its workers. The corollary is that
    /// unrelated traffic on another thread during the leg lands in the leg; a
    /// leg is a time slice of a process-wide ledger, not a thread of it.
    pub fn metered<T>(&self, leg: impl FnOnce() -> T) -> (T, Measurement) {
        let allocations_before = process_calls();
        let requested_before = PROCESS_REQUESTED_BYTES.load(Ordering::Relaxed);
        let live_before = PROCESS_LIVE_BYTES.load(Ordering::Relaxed);

        // Both marks anchor at the level live bytes hold NOW, so the leg's span is
        // measured from where the leg starts rather than from where the enclosing
        // window opened.
        //
        // SWAPPED rather than read-then-written, and that is not a style choice. A
        // load followed by a store leaves a gap: a recorder on another thread that
        // raises the peak inside it has its update read back as the enclosing value
        // (so it is not preserved) and then overwritten (so it is not kept either),
        // and neither the snapshot before nor the leg's own reading afterwards can
        // recover it. The peak simply goes missing, which under-reports BOTH this
        // leg and the window enclosing it — silently, and only under concurrency, so
        // a single-threaded workload would never show it.
        //
        // `swap` reads and writes in one atomic step, so there is no instant at
        // which an update can land unobserved.
        let enclosing_peak = PROCESS_PEAK_BYTES.swap(live_before, Ordering::AcqRel);
        let enclosing_trough = PROCESS_TROUGH_BYTES.swap(live_before, Ordering::AcqRel);

        let value = leg();

        let leg_peak = PROCESS_PEAK_BYTES.load(Ordering::Relaxed);
        let leg_trough = PROCESS_TROUGH_BYTES.load(Ordering::Relaxed);
        let live_after = PROCESS_LIVE_BYTES.load(Ordering::Relaxed);
        let allocations_after = process_calls();
        let requested_after = PROCESS_REQUESTED_BYTES.load(Ordering::Relaxed);

        PROCESS_PEAK_BYTES.fetch_max(enclosing_peak, Ordering::Relaxed);
        PROCESS_TROUGH_BYTES.fetch_min(enclosing_trough, Ordering::Relaxed);

        let measured = Measurement {
            allocations: allocations_after.saturating_sub(allocations_before),
            requested_bytes: requested_after.saturating_sub(requested_before),
            retained_bytes: live_after.saturating_sub(live_before),
            peak_working_bytes: leg_peak.saturating_sub(leg_trough),
        };
        (value, measured)
    }

    /// Close the window, returning what it observed.
    ///
    /// Disarms the ledger and waits for every in-flight recorder to leave it
    /// before sampling, so the returned measurement cannot still be updated
    /// by a recorder that passed the armed check a moment before `close` was
    /// called.
    #[must_use]
    pub fn close(self) -> Measurement {
        self.close_detailed().measurement
    }

    /// Drain all admitted operations and separate fresh allocations from resizes.
    #[must_use]
    pub fn close_detailed(self) -> DetailedMeasurement {
        process_disarm_and_drain();
        self.sample_detailed()
    }
}

impl Drop for WholeProcessWindow {
    fn drop(&mut self) {
        // Disarm-and-drain first (a no-op if `close` already ran it), and
        // only then release the nesting guard. `PROCESS_WINDOW_HELD` gates
        // the next `open`'s zeroing of the counters, so it must not drop
        // while a recorder from this window could still be updating them —
        // otherwise the next window's `open` could zero counters a straggler
        // from this one is about to add to.
        process_disarm_and_drain();
        PROCESS_WINDOW_HELD.store(false, Ordering::Release);
    }
}

/// The four quantities as `allocations=… requested_bytes=… retained_bytes=…
/// peak_working_bytes=…`, the line format of the row benches.
impl core::fmt::Display for Measurement {
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            out,
            "allocations={} requested_bytes={} retained_bytes={} peak_working_bytes={}",
            self.allocations, self.requested_bytes, self.retained_bytes, self.peak_working_bytes
        )
    }
}

/// Run `work` in a fresh [`WholeProcessWindow`] and return its value beside
/// the window's measurement, rendered as [`Measurement`]'s `Display` line.
///
/// # Panics
/// Panics, as [`WholeProcessWindow::open`] does, when another whole-process
/// window is open.
pub fn whole_process_report<T>(work: impl FnOnce() -> T) -> (T, String) {
    let (value, measurement) = measure_process(work);
    (value, measurement.to_string())
}

/// Run `work` and return its result with the process totals before formatting.
///
/// # Panics
/// Panics when another process window is open.
pub fn measure_process<T>(work: impl FnOnce() -> T) -> (T, Measurement) {
    let window = WholeProcessWindow::open();
    let value = work();
    (value, window.close())
}

/// Run `work` once and count fresh allocations, resizes, bytes requested,
/// peak working bytes and retained bytes across all threads. Join workers
/// inside the closure. Unrelated allocation traffic is counted as well.
///
/// # Errors
/// Return [`WindowBusy`] without calling `work` if the process ledger is busy.
///
/// # Panics
/// Propagate panics from `work`. Dropping the window releases the ledger.
pub fn try_measure_process<T>(
    work: impl FnOnce() -> T,
) -> Result<(T, DetailedMeasurement), WindowBusy> {
    let window = WholeProcessWindow::try_open()?;
    let value = work();
    Ok((value, window.close_detailed()))
}

/// Run `work` twice on this thread and measure the second run.
///
/// The first run prepares the storage that `work` keeps, so the figures are those
/// of a repeated call. The value of the second run is returned with them.
///
/// # Panics
/// If the two values differ, or if a [`CurrentThreadWindow`] is already open on
/// this thread.
pub fn measure_repeat<T: PartialEq + core::fmt::Debug>(
    mut work: impl FnMut() -> T,
) -> (T, DetailedMeasurement) {
    let expected = work();
    let window = CurrentThreadWindow::open();
    let value = work();
    let counted = window.close_detailed();
    assert_eq!(value, expected, "a repeated run gives the same value");
    (value, counted)
}

/// Read the resident set in KiB with the host page size in bytes.
///
/// # Errors
/// Returns [`std::io::ErrorKind::InvalidInput`] for a page size other than a
/// positive multiple of 1024 bytes, `Unsupported` outside Linux, or `InvalidData`
/// for malformed counts or overflow. Propagates errors reading process statistics.
pub fn try_resident_kib(page_size_bytes: u64) -> std::io::Result<u64> {
    if page_size_bytes == 0 || !page_size_bytes.is_multiple_of(1024) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    #[cfg(target_os = "linux")]
    {
        read_resident(
            std::fs::File::open("/proc/self/statm")?,
            page_size_bytes / 1024,
        )
    }
    #[cfg(not(target_os = "linux"))]
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(any(target_os = "linux", test))]
fn read_resident(mut source: impl std::io::Read, page_kib: u64) -> std::io::Result<u64> {
    use std::io::ErrorKind::{Interrupted, InvalidData};
    let mut bytes = [0; 128];
    let mut used = 0;
    while used < bytes.len() {
        match source.read(&mut bytes[used..]) {
            Ok(0) => break,
            Ok(n) => used += n,
            Err(e) if e.kind() == Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    // A full read can cut the last field in the middle of a digit string.
    if used == bytes.len() {
        used = bytes
            .iter()
            .rposition(u8::is_ascii_whitespace)
            .ok_or(InvalidData)?;
    }
    let mut fields = bytes[..used]
        .split(u8::is_ascii_whitespace)
        .filter(|s| !s.is_empty());
    let mut number = || {
        let digits = fields.next().ok_or(InvalidData)?;
        if !digits.iter().all(u8::is_ascii_digit) {
            return Err(InvalidData);
        }
        std::str::from_utf8(digits)
            .map_err(|_encoding| InvalidData)?
            .parse::<u64>()
            .map_err(|_digits| InvalidData)
    };
    number()?;
    number()?
        .checked_mul(page_kib)
        .ok_or_else(|| InvalidData.into())
}

/// The process resident set size in KiB, read from `/proc/self/statm` (field 2 is
/// the resident page count). Linux-only; on any other platform this reports `0` and
/// only the allocator figures carry the evidence. The figure assumes 4 KiB pages,
/// so it under-reports on a kernel with larger pages, and it is `0` when the file
/// cannot be read.
#[must_use]
pub fn resident_kib() -> u64 {
    try_resident_kib(4096).unwrap_or(0)
}

/// Render one peak-allocation line of a benchmark report:
/// `[bench] label: peak_allocated_bytes=… rss_delta_kb=…`, the resident-set change
/// taken from two [`resident_kib`] readings around the measured region. The
/// caller decides where the line goes.
#[must_use]
pub fn peak_report(
    bench: &str,
    label: &str,
    peak_allocated_bytes: i64,
    rss_before_kb: u64,
    rss_after_kb: u64,
) -> String {
    format!(
        "[{bench}] {label}: peak_allocated_bytes={peak_allocated_bytes} rss_delta_kb={}",
        i64::try_from(rss_after_kb).unwrap_or(i64::MAX)
            - i64::try_from(rss_before_kb).unwrap_or(i64::MAX),
    )
}

#[cfg(test)]
#[expect(
    clippy::cast_possible_wrap,
    reason = "the probe sizes are small constants"
)]
mod tests {
    use std::hint::black_box;
    use std::panic::{self, AssertUnwindSafe};
    use std::sync::atomic::Ordering;
    use std::sync::mpsc;
    use std::sync::{Mutex, MutexGuard, PoisonError};
    use std::thread;

    use super::{
        CountingAllocator, CurrentThreadWindow, PROCESS_ARMED_BIT, PROCESS_COUNT_MASK,
        PROCESS_STATE, PROCESS_WINDOW_HELD, WholeProcessWindow, process_enter, process_leave,
    };

    // The instrument can only be tested through the allocator it instruments,
    // so this crate's own test binary installs it.
    #[global_allocator]
    static GLOBAL: CountingAllocator = CountingAllocator;

    /// Serializes this module's tests, so the whole-process one is alone.
    ///
    /// [`WholeProcessWindow`]'s documented precondition is that the test holding
    /// one "must also be the only thing running". That is not free under a
    /// harness that runs test functions concurrently over one allocator: a
    /// sibling test's still-live buffer lands in this window's `retained_bytes`
    /// indistinguishably from retention by the measured region, which is the
    /// documented hazard rather than a defect in the ledger. The precondition
    /// has to be taken, so every test here takes it.
    static EXCLUSIVE: Mutex<()> = Mutex::new(());

    /// Take [`EXCLUSIVE`] for the rest of the caller's test.
    ///
    /// Poisoning is expected, not exceptional: `nesting_a_current_thread_window_is_refused`
    /// panics by design while holding the guard. A poisoned lock still excludes,
    /// and there is no shared state behind it to have been left inconsistent.
    fn exclusive() -> MutexGuard<'static, ()> {
        EXCLUSIVE.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How large the buffer the cross-thread tests allocate is; big enough that
    /// no incidental traffic could be mistaken for it.
    const PROBE_BYTES: usize = 1 << 20;

    /// A vector of `PROBE_BYTES` bytes, returned so the caller decides when it
    /// is freed.
    fn probe_buffer() -> Vec<u8> {
        black_box(vec![7u8; PROBE_BYTES])
    }

    #[test]
    fn resizing_preexisting_storage_preserves_both_extrema() {
        let _exclusive = exclusive();
        let mut bytes = black_box(vec![1_u8; 16]);
        let window = CurrentThreadWindow::try_open().expect("isolated thread");
        bytes.reserve_exact(16);
        let resized = window.sample_detailed();
        assert_eq!(resized.reallocations, 1);
        assert_eq!(resized.fresh_allocations, 0);
        assert_eq!(resized.measurement.requested_bytes, 32);
        assert_eq!(resized.measurement.retained_bytes, 16);
        assert_eq!(resized.measurement.peak_working_bytes, 32);
        drop(black_box(bytes));
        assert_eq!(window.close_detailed().measurement.retained_bytes, -16);
    }

    #[test]
    fn a_repeat_counts_only_the_second_run() {
        let _exclusive = exclusive();
        let mut kept = Vec::new();
        let (length, counted) = super::measure_repeat(|| {
            kept.clear();
            kept.extend_from_slice(black_box(&[1_u8; 64]));
            black_box(vec![2_u8; 16]).len() + kept.len()
        });
        assert_eq!(length, 80);
        assert_eq!(
            counted.to_string(),
            "1 allocations, 0 resizes, 16 bytes requested, 16 at the peak"
        );
    }

    #[test]
    fn resident_counts_use_host_pages_and_reject_invalid_input() {
        use std::io::{ErrorKind, Read};
        let _exclusive = exclusive();
        let parts = b"20 1".as_slice().chain(b"2 0".as_slice());
        assert_eq!(super::read_resident(parts, 64).expect("split field"), 768);
        assert_eq!(
            super::try_resident_kib(1025).unwrap_err().kind(),
            ErrorKind::InvalidInput
        );
        for data in [b"1 ?".as_slice(), b"2", b"2 18446744073709551615"] {
            assert_eq!(
                super::read_resident(data, 4).unwrap_err().kind(),
                ErrorKind::InvalidData
            );
        }
    }

    #[test]
    fn a_current_thread_window_reports_the_four_quantities_apart() {
        let _exclusive = exclusive();
        let window = CurrentThreadWindow::open();
        let transient = probe_buffer();
        let transient_len = transient.len();
        drop(transient);
        let retained = probe_buffer();
        let measured = window.close();

        assert!(measured.allocations >= 2, "{measured:?}");
        assert!(
            measured.requested_bytes >= 2 * PROBE_BYTES as u64,
            "traffic counts the freed buffer too: {measured:?}"
        );
        assert!(
            measured.retained_bytes >= PROBE_BYTES as i64,
            "the surviving buffer is retained: {measured:?}"
        );
        assert!(
            measured.retained_bytes < 2 * PROBE_BYTES as i64,
            "the freed buffer must not be retained: {measured:?}"
        );
        assert!(
            measured.peak_working_bytes >= PROBE_BYTES as i64,
            "{measured:?}"
        );
        assert_eq!(retained.len(), transient_len);
        drop(retained);
    }

    #[test]
    fn a_current_thread_window_does_not_see_another_thread() {
        // The documented hazard, executed: this is why a window over a
        // parallel region has to be the whole-process one.
        let _exclusive = exclusive();
        let window = CurrentThreadWindow::open();
        thread::spawn(|| drop(probe_buffer()))
            .join()
            .expect("the probe thread completes");
        let measured = window.close();
        assert!(
            measured.requested_bytes < PROBE_BYTES as u64,
            "a per-thread window counted another thread's allocation: {measured:?}"
        );
    }

    /// Executes the documented cross-thread-ownership hazard rather than just
    /// asserting it in prose: a buffer this thread allocates, then hands off
    /// to a DIFFERENT thread to free, never records a `dealloc` against this
    /// window's per-thread ledger, so it must read here as still retained
    /// even though the process has, in fact, freed it. `CurrentThreadWindow`
    /// counts allocator calls made on the thread that opened it, not object
    /// ownership — this is that distinction observed operationally, matching
    /// the semantics documented on [`Measurement::retained_bytes`] and on
    /// [`CurrentThreadWindow`] itself.
    #[test]
    fn a_current_thread_window_reads_a_buffer_freed_on_another_thread_as_retained() {
        let _exclusive = exclusive();
        let window = CurrentThreadWindow::open();
        // Allocated HERE, on the thread that opened the window.
        let buffer = probe_buffer();

        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let dropper = thread::spawn(move || {
            let buffer = rx.recv().expect("the buffer is sent");
            // Freed on the OTHER thread — the dealloc lands on ITS ledger,
            // never on the opening thread's.
            drop(buffer);
        });
        tx.send(buffer).expect("the dropper thread is alive");
        dropper.join().expect("the dropper thread completes");

        let measured = window.close();
        assert!(
            measured.retained_bytes >= PROBE_BYTES as i64,
            "a buffer freed on another thread must still read as retained on \
             the allocating thread's per-thread ledger: {measured:?}"
        );
    }

    #[test]
    #[should_panic(expected = "a CurrentThreadWindow is already open")]
    fn nesting_a_current_thread_window_is_refused() {
        let _exclusive = exclusive();
        let _outer = CurrentThreadWindow::open();
        assert!(CurrentThreadWindow::try_open().is_err());
        let _inner = CurrentThreadWindow::open();
    }

    /// Everything the whole-process window claims, in ONE test function.
    ///
    /// The ledger it reads has exactly one set of counters for the process, so
    /// two test functions exercising it would race under a harness that runs
    /// tests concurrently — the second `open` would meet the first's token and
    /// refuse. Keeping the whole-process surface in a single test settles that
    /// much, but not the measurement: the window counts every thread, so a
    /// sibling test's live buffer is retention as far as the ledger can tell,
    /// and the upper bound below would fail on scheduling alone. [`EXCLUSIVE`]
    /// is what makes these assertions statements about the instrument.
    #[test]
    fn the_whole_process_window_sees_every_thread_and_only_while_it_is_open() {
        let _exclusive = exclusive();
        let window = WholeProcessWindow::open();
        thread::spawn(|| drop(probe_buffer()))
            .join()
            .expect("the probe thread completes");

        // A second window cannot exist: the counters it would zero are the ones
        // this window is reading.
        assert!(WholeProcessWindow::try_open().is_err());
        let nested = panic::catch_unwind(AssertUnwindSafe(|| {
            let _inner = WholeProcessWindow::open();
        }));
        assert!(nested.is_err(), "a nested whole-process window was allowed");

        let measured = window.close();
        assert!(
            measured.requested_bytes >= PROBE_BYTES as u64,
            "a whole-process window missed another thread's allocation: {measured:?}"
        );
        assert!(measured.allocations >= 1, "{measured:?}");
        assert!(
            measured.peak_working_bytes >= PROBE_BYTES as i64,
            "a whole-process window missed another thread's working set: {measured:?}"
        );
        // The buffer was freed inside the window, so it is traffic and peak but
        // not retention — the distinction the four quantities exist to keep.
        assert!(
            measured.retained_bytes < PROBE_BYTES as i64,
            "a buffer freed inside the window was reported as retained: {measured:?}"
        );

        // And the ledger is disarmed again, with no in-flight recorder left
        // registered, so nothing after this point is charged to a window
        // nobody has open.
        let state = PROCESS_STATE.load(Ordering::Acquire);
        assert!(
            state & PROCESS_ARMED_BIT == 0,
            "the closed window left the process ledger armed"
        );
        assert!(
            state & PROCESS_COUNT_MASK == 0,
            "the closed window left an in-flight recorder registered"
        );
        assert!(
            !PROCESS_WINDOW_HELD.load(Ordering::Relaxed),
            "the closed window left its nesting guard held"
        );
    }

    /// Memory allocated before the window opened and freed inside it must not
    /// depress the reported peak below a buffer allocated later in the same
    /// window. A bare high-water mark of a live-byte delta that opens at zero
    /// would go negative when `baseline` is freed and report the probe's peak
    /// under `PROBE_BYTES`. Tracking the trough alongside the peak and
    /// reporting their difference makes the span exact, with no tolerance.
    #[test]
    fn peak_working_bytes_is_exact_when_a_pre_window_buffer_is_freed_inside_it() {
        let _exclusive = exclusive();
        let baseline = probe_buffer();
        let window = WholeProcessWindow::open();
        drop(baseline);
        let probe = probe_buffer();
        let measured = window.close();
        drop(probe);

        assert!(
            measured.peak_working_bytes >= PROBE_BYTES as i64,
            "freeing a pre-window buffer inside the window depressed the peak: {measured:?}"
        );
    }

    /// A window that only frees memory allocated before it opened can never
    /// report a negative working-set span: the low-water mark falls below the
    /// anchor, but the high-water mark it is subtracted from can fall no
    /// lower than that same anchor, since nothing inside the window raises
    /// live bytes above it.
    #[test]
    fn peak_working_bytes_is_never_negative_for_a_window_that_only_frees() {
        let _exclusive = exclusive();
        let baseline = probe_buffer();
        let window = WholeProcessWindow::open();
        drop(baseline);
        let measured = window.close();

        assert!(
            measured.peak_working_bytes >= 0,
            "a window that only frees reported a negative working-set span: {measured:?}"
        );
    }

    /// Hold an admitted resize until close disarms the recorder. A new
    /// window must start with neither half of that resize in its totals.
    #[test]
    fn closing_waits_for_an_admitted_resize_before_reuse() {
        let _exclusive = exclusive();
        let window = WholeProcessWindow::open();
        assert!(process_enter());
        let closer = thread::spawn(move || window.close_detailed());
        while PROCESS_STATE.load(Ordering::Acquire) & PROCESS_ARMED_BIT != 0 {
            thread::yield_now();
        }
        let completed_early = closer.is_finished();
        let previous_resizes = super::PROCESS_RESIZES.load(Ordering::Relaxed);
        super::process_record(16, 32);
        process_leave();

        let drained = closer.join().expect("the closer thread completes");
        assert!(!completed_early);
        assert!(drained.reallocations > previous_resizes);
        assert_eq!(
            drained.measurement.allocations,
            drained.fresh_allocations + drained.reallocations
        );
        assert_eq!(PROCESS_STATE.load(Ordering::Acquire), 0);

        let (bytes, measured) = super::measure_process(|| black_box(vec![3u8; 64]));
        assert!(measured.allocations >= 1);
        assert!(measured.requested_bytes >= 64);
        drop(bytes);
    }
}
