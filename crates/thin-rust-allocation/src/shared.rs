// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Immutable shared ownership with fallible construction, no weak owners and no
//! raw extraction. A clone allocates nothing.

use alloc::string::String;
use alloc::sync::Arc;
use core::alloc::Layout;
use core::fmt;
use core::marker::PhantomData;
use core::ops::Deref;
use core::panic::{RefUnwindSafe, UnwindSafe};
use core::sync::atomic::AtomicUsize;

use crate::form::{Block, OwnedBlock, View};
use crate::{Admission, StorageError};

mod buffers;
#[cfg(all(not(target_family = "wasm"), not(thin_rust_allocation_base)))]
pub(crate) use buffers::{Head, Slot, block_layout};
pub use buffers::{SharedBuffer, SharedBufferMut};

/// Allocation refusal while constructing an immutable shared owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedAllocError;

impl fmt::Display for SharedAllocError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("shared owner allocation failed")
    }
}
impl core::error::Error for SharedAllocError {}

impl thin_rust_error::StructuredError for SharedAllocError {
    thin_rust_error::error_visit! { @record self {} => "shared-allocation-failed" {} }
}

/// A checked shared-owner reference count cannot accept another reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedCloneError;

impl fmt::Display for SharedCloneError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("shared owner reference count overflow")
    }
}
impl core::error::Error for SharedCloneError {}

impl thin_rust_error::StructuredError for SharedCloneError {
    thin_rust_error::error_visit! { @record self {} => "shared-reference-count-overflow" {} }
}

/// Immutable, sized shared ownership. Construction can report allocator refusal.
///
/// The value is never moved or changed while a second owner exists. The storage
/// of the value is freed before the last owner destroys it, so a value that
/// refunds an account in its destructor does it for storage that is gone.
pub struct Shared<T> {
    block: Block<T>,
}

/// A marker that makes a type invariant in `T`, which one form of a handle is and
/// the interface therefore states for every form.
type Invariant<T> = PhantomData<fn(T) -> T>;

/// An immutable descendant of one retained shared value. Projection is
/// available only from a live owner or another view of that same value.
/// The projected value has no independent destruction path.
///
/// [`Shared::into_view`] states what a borrow costs.
pub struct SharedView<T, U> {
    view: View<T, U>,
    // Crossing a thread needs a descendant that can be sent and shared.
    _value: PhantomData<Arc<U>>,
    _variance: (Invariant<T>, Invariant<U>),
}

impl<T, U> SharedView<T, U> {
    fn of(view: View<T, U>) -> Self {
        Self {
            view,
            _value: PhantomData,
            _variance: (PhantomData, PhantomData),
        }
    }
}

// A selection is only called through a shared reference and lends the
// descendant alone.
impl<T: UnwindSafe + RefUnwindSafe, U: RefUnwindSafe> UnwindSafe for SharedView<T, U> {}
impl<T: RefUnwindSafe, U: RefUnwindSafe> RefUnwindSafe for SharedView<T, U> {}

impl<T, U: fmt::Debug> fmt::Debug for SharedView<T, U> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, formatter)
    }
}

impl<T, U> SharedView<T, U> {
    /// Retain the original immutable value without copying its payload.
    ///
    /// # Panics
    /// Panics where [`Shared::try_clone`] refuses.
    #[must_use]
    #[expect(clippy::expect_used, reason = "the documented panic")]
    pub fn owner(&self) -> Shared<T> {
        self.view
            .owner()
            .try_clone()
            .map(|block| Shared { block })
            .expect("shared owner reference count overflow")
    }

    /// Select an optional descendant without cloning the owner on a miss.
    ///
    /// `select` runs as in [`Shared::into_view`]: once for each borrow on the base
    /// path, after the selections of the views before it, and once here on the
    /// native kernel. It must give the same descendant each time.
    ///
    /// # Panics
    /// Panics where [`Shared::try_clone`] refuses. On the base path a later borrow
    /// panics if `select` then returns `None`.
    #[must_use]
    #[expect(clippy::expect_used, reason = "the documented panic")]
    pub fn try_project<V>(
        &self,
        select: impl for<'a> Fn(&'a U) -> Option<&'a V> + Send + Sync + 'static,
    ) -> Option<SharedView<T, V>>
    where
        T: 'static,
        U: 'static,
        V: 'static,
    {
        self.view
            .try_project(select)
            .expect("shared owner reference count overflow")
            .map(SharedView::of)
    }
}

impl<T, U> Clone for SharedView<T, U> {
    #[expect(clippy::expect_used, reason = "the documented panic")]
    fn clone(&self) -> Self {
        self.view
            .try_clone()
            .map(Self::of)
            .expect("shared owner reference count overflow")
    }
}

impl<T, U> Deref for SharedView<T, U> {
    type Target = U;
    fn deref(&self) -> &U {
        &self.view
    }
}

impl<T> Shared<T> {
    /// Whether both owners retain the same live allocation, regardless of its value.
    /// Distinct allocations remain distinct even for zero-sized payloads.
    #[must_use]
    pub fn ptr_eq(left: &Self, right: &Self) -> bool {
        Block::same(&left.block, &right.block)
    }

    /// Retain one immutable value while selecting a descendant of it.
    ///
    /// The base path keeps `select` and runs it once for each borrow of the view.
    /// The native kernel runs it once, when the view is made. A caller that borrows
    /// in a loop therefore keeps the selection constant-time. It must give the same
    /// descendant each time, so its answer may depend on the borrowed value and on
    /// captured constants alone. The base path allocates the kept closure without a
    /// refusal, and its captures live as long as the view and its projections. The
    /// kernel allocates nothing and drops the captures before it returns, so an owner
    /// among them stays in [`strong_count`](Self::strong_count) on the base path alone.
    ///
    /// ```
    /// use thin_rust_allocation::Shared;
    ///
    /// let words = Shared::try_new(["one", "two"])?.into_view(|words| words);
    /// let index = 1;
    /// let second = words.try_project(move |words| words.get(index));
    /// assert_eq!(second.as_deref(), Some(&"two"));
    /// # Ok::<(), thin_rust_allocation::SharedAllocError>(())
    /// ```
    #[must_use]
    pub fn into_view<U>(
        self,
        select: impl for<'a> Fn(&'a T) -> &'a U + Send + Sync + 'static,
    ) -> SharedView<T, U> {
        SharedView::of(View::new(self.block, select))
    }

    /// Observe the current strong-owner count without allocating or cloning.
    /// Concurrent owners may change the returned snapshot immediately after the
    /// atomic load.
    #[must_use]
    pub fn strong_count(&self) -> usize {
        self.block.count()
    }

    /// Borrow the payload mutably only while this is the sole strong owner.
    /// There are no weak owners or raw exported pointers in this protocol.
    pub fn get_mut(&mut self) -> Option<&mut T> {
        self.block.get_mut()
    }

    /// The layout that a caller admits for one owner: the value beside one count.
    ///
    /// The native kernel asks the allocator for exactly this layout. The base path
    /// asks for a few words more, and an account refuses at the same limit on both.
    #[must_use]
    pub const fn allocation_layout() -> Layout {
        Layout::new::<(AtomicUsize, T)>()
    }

    /// Allocate one owner after its caller has admitted this concrete layout.
    ///
    /// # Errors
    /// Returns allocation refusal without constructing diagnostic text.
    pub fn try_new(value: T) -> Result<Self, SharedAllocError> {
        Self::try_new_with(|| value)
    }

    /// Reserve the storage of the value before invoking its factory.
    /// The factory is never called on allocation refusal. Its final ownership
    /// transfer must be infallible; a panic releases uninitialized storage.
    ///
    /// # Errors
    /// Returns allocator refusal while captured original payloads remain owned
    /// by the factory. No payload is removed before its destination exists.
    pub fn try_new_with(factory: impl FnOnce() -> T) -> Result<Self, SharedAllocError> {
        Block::try_new_with(factory).map(|block| Self { block })
    }

    /// Retain the existing value without allocating or copying it.
    ///
    /// # Errors
    /// Refuses at half of the greatest count without changing the existing count.
    /// The native kernel refuses in one atomic step. On the base path the check and
    /// the count are two steps, so threads that race for the last place can pass it.
    /// The count then exceeds the limit by one, and the next of these threads stops
    /// the process, as a clone of the standard shared pointer does there.
    pub fn try_clone(&self) -> Result<Self, SharedCloneError> {
        self.block.try_clone().map(|block| Self { block })
    }
}

impl<T> Clone for Shared<T> {
    #[expect(clippy::expect_used, reason = "the documented panic")]
    fn clone(&self) -> Self {
        self.try_clone()
            .expect("shared owner reference count overflow")
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.block
    }
}

impl<T: PartialEq> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        self.as_ref() == other.as_ref()
    }
}
impl<T: Eq> Eq for Shared<T> {}

impl<T> AsRef<T> for Shared<T> {
    fn as_ref(&self) -> &T {
        self
    }
}

impl<T: fmt::Debug> fmt::Debug for Shared<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, formatter)
    }
}

/// An immutable value and its original owner in shared, fallibly reserved storage.
/// Only the type of the owner is erased. Borrowing cannot detach the payload, and
/// a clone shares both. The storage is freed first, then the value dies, and the
/// owner dies last.
pub struct SharedOwned<V> {
    block: OwnedBlock<V>,
    // Crossing a thread needs a value that can be sent and shared.
    _value: PhantomData<Arc<V>>,
    _variance: Invariant<V>,
}

impl<V> SharedOwned<V> {
    fn of(block: OwnedBlock<V>) -> Self {
        Self {
            block,
            _value: PhantomData,
            _variance: PhantomData,
        }
    }
}

// The erased owner is never lent, so unwinding shows the value alone.
impl<V: UnwindSafe> UnwindSafe for SharedOwned<V> {}
impl<V: RefUnwindSafe> RefUnwindSafe for SharedOwned<V> {}

impl<V: Send + Sync + 'static> SharedOwned<V> {
    /// The layout that a caller admits: the value and its owner beside one count.
    #[must_use]
    pub const fn allocation_layout<O>() -> Layout {
        Shared::<(V, O)>::allocation_layout()
    }

    /// Publish a value whose original owner already covers its storage and
    /// this concrete control layout. Failure destroys value before its owner.
    ///
    /// # Errors
    /// Returns actual allocator refusal before constructing the shared payload.
    pub fn try_from_admitted<O: Send + Sync + 'static>(
        value: V,
        owner: O,
    ) -> Result<Self, SharedAllocError> {
        Self::try_from_admitted_with(|| (value, owner))
    }

    /// Allocate shared control before moving an admitted value and original owner.
    /// The infallible factory is not invoked on refusal, leaving the caller's
    /// payload and grant available for its original failure cleanup.
    ///
    /// # Errors
    /// Returns allocator refusal before ownership transfer. The returned payload
    /// must already have admission for this concrete control layout.
    pub fn try_from_admitted_with<O: Send + Sync + 'static>(
        factory: impl FnOnce() -> (V, O),
    ) -> Result<Self, SharedAllocError> {
        OwnedBlock::try_new_with(factory).map(Self::of)
    }
}

impl SharedOwned<()> {
    /// Retain a producer's existing account without copying its live payloads.
    /// Both shared controls are admitted before allocating this owner or moving
    /// the original account. `replacement` starts a separate empty account;
    /// its construction must not detach any of the existing payload's grants.
    ///
    /// # Errors
    /// Preserves checked layout, original admission and physical refusal. On
    /// failure the original account remains in `storage` for payload cleanup, and
    /// its total is `admitted` as before the call. An account that refuses even that
    /// smaller total keeps the greater one.
    pub fn retain_current<S: Admission + Send + Sync + 'static>(
        storage: &mut S,
        replacement: S,
        admitted: usize,
        control: Layout,
    ) -> Result<(Self, usize), StorageError> {
        let total = admitted
            .checked_add(control.size())
            .and_then(|bytes| bytes.checked_add(Self::allocation_layout::<S>().size()))
            .ok_or(StorageError::SizeOverflow)?;
        storage.resize(total)?;
        let allocated =
            Self::try_from_admitted_with(|| ((), core::mem::replace(&mut *storage, replacement)));
        Self::settle(allocated, storage, admitted).map(|owner| (owner, total))
    }

    /// Give a refused control allocation back to the account that admitted it.
    fn settle<S: Admission>(
        allocated: Result<Self, SharedAllocError>,
        storage: &mut S,
        admitted: usize,
    ) -> Result<Self, StorageError> {
        allocated.map_err(|_| {
            let _ = storage.resize(admitted);
            StorageError::AllocationFailed
        })
    }
}

impl<V> SharedOwned<V> {
    /// Share the original allocation without copying either payload or owner.
    ///
    /// # Errors
    /// Returns checked strong-reference overflow.
    pub fn try_clone(&self) -> Result<Self, SharedCloneError> {
        self.block.try_clone().map(Self::of)
    }
}

impl<V> Clone for SharedOwned<V> {
    #[expect(clippy::expect_used, reason = "the documented panic")]
    fn clone(&self) -> Self {
        self.try_clone()
            .expect("shared owner reference count overflow")
    }
}

impl<V> Deref for SharedOwned<V> {
    type Target = V;
    fn deref(&self) -> &V {
        &self.block
    }
}
impl<V> AsRef<V> for SharedOwned<V> {
    fn as_ref(&self) -> &V {
        self
    }
}
impl<V: fmt::Debug> fmt::Debug for SharedOwned<V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

/// Immutable shared text retaining its original allocation owner.
#[derive(Clone)]
pub struct SharedText(TextStorage);
#[derive(Clone)]
enum TextStorage {
    Owned(SharedOwned<String>),
    Static(&'static str),
}
impl SharedText {
    /// Borrow immutable metadata known before an invocation, without allocating.
    #[must_use]
    pub const fn from_static(text: &'static str) -> Self {
        Self(TextStorage::Static(text))
    }

    /// The layout that a caller admits in addition to the capacity of the string.
    #[must_use]
    pub const fn allocation_layout<O>() -> Layout {
        SharedOwned::<String>::allocation_layout::<O>()
    }
    /// Publish admitted text and its original owner without another allocation.
    ///
    /// # Errors
    /// Returns actual allocator refusal, destroying text before its owner.
    pub fn try_from_admitted<O: Send + Sync + 'static>(
        text: String,
        owner: O,
    ) -> Result<Self, SharedAllocError> {
        SharedOwned::try_from_admitted(text, owner).map(|value| Self(TextStorage::Owned(value)))
    }
    /// Borrow the spelling under this owner's lifetime.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match &self.0 {
            TextStorage::Owned(text) => text.as_str(),
            TextStorage::Static(text) => text,
        }
    }
    /// Original owned UTF-8 capacity; static text owns no allocation.
    /// This describes surviving storage, rather than proving a future allocation.
    #[must_use]
    pub fn owned_capacity(&self) -> usize {
        match &self.0 {
            TextStorage::Owned(text) => text.capacity(),
            TextStorage::Static(_) => 0,
        }
    }

    /// Clone the original shared owner without allocating.
    ///
    /// # Errors
    /// Returns checked strong-reference overflow.
    pub fn try_clone(&self) -> Result<Self, SharedCloneError> {
        match &self.0 {
            TextStorage::Owned(text) => text.try_clone().map(|text| Self(TextStorage::Owned(text))),
            TextStorage::Static(text) => Ok(Self::from_static(text)),
        }
    }
}
impl Deref for SharedText {
    type Target = str;
    fn deref(&self) -> &str {
        self.as_str()
    }
}
impl AsRef<str> for SharedText {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}
impl fmt::Debug for SharedText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl core::borrow::Borrow<str> for SharedText {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}
impl PartialEq for SharedText {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}
impl Eq for SharedText {}
impl PartialOrd for SharedText {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for SharedText {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.as_str().cmp(other.as_str())
    }
}

impl core::hash::Hash for SharedText {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        core::hash::Hash::hash(self.as_str(), state);
    }
}

impl fmt::Display for SharedText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.pad(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn moving_an_unpin_owner_preserves_a_non_unpin_payload_address() {
        let mut owner = Shared::try_new(core::marker::PhantomPinned).unwrap();
        let original = core::ptr::from_ref(&*owner);
        let pinned_owner = core::pin::Pin::new(&mut owner);
        assert_eq!(core::ptr::from_ref(&**pinned_owner), original);
        let moved = [owner];
        assert_eq!(core::ptr::from_ref(&*moved[0]), original);
    }

    use super::*;
    use core::sync::atomic::Ordering;

    #[test]
    fn a_refused_control_allocation_restores_the_admitted_total() {
        struct Total(usize);
        impl Admission for Total {
            fn resize(&mut self, live: usize) -> Result<(), StorageError> {
                self.0 = live;
                Ok(())
            }
        }
        let mut account = Total(34);
        let refused = SharedOwned::settle(Err(SharedAllocError), &mut account, 10);
        assert_eq!(refused.map(drop), Err(StorageError::AllocationFailed));
        assert_eq!(account.0, 10);
    }

    struct DropProbe(Arc<AtomicUsize>);
    impl Drop for DropProbe {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    #[test]
    fn factory_constructs_once_and_shared_clones_do_not_repeat_it() {
        let invoked = core::cell::Cell::new(0usize);
        let value = Shared::try_new_with(|| {
            invoked.set(invoked.get() + 1);
            7u8
        })
        .unwrap();
        let clone = value.clone();
        assert_eq!(invoked.get(), 1);
        assert!(core::ptr::eq(&raw const *value, &raw const *clone));
    }

    #[test]
    fn shallow_clone_keeps_original_payload_live() {
        let drops = Arc::new(AtomicUsize::new(0));
        let original = Shared::try_new(DropProbe(drops.clone())).expect("test allocation");
        let survivor = original.clone();
        assert!(core::ptr::eq(&raw const *original, &raw const *survivor));
        drop(original);
        assert_eq!(drops.load(Ordering::Relaxed), 0);
        drop(survivor);
        assert_eq!(drops.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn projected_view_retains_the_original_owner_through_move_and_last_drop() {
        struct Payload {
            values: [u32; 2],
            _drops: DropProbe,
        }
        let drops = Arc::new(AtomicUsize::new(0));
        let mut owner = Shared::try_new(Payload {
            values: [7, 11],
            _drops: DropProbe(drops.clone()),
        })
        .expect("test allocation");
        let projected = owner.clone().into_view(|payload| &payload.values);
        assert!(owner.get_mut().is_none());
        let element = projected
            .try_project(|values| values.get(1))
            .expect("second element");
        let moved = [element.clone()];
        drop(projected);
        drop(owner);
        drop(element);
        assert_eq!(drops.load(Ordering::Relaxed), 0);
        assert_eq!(**moved.first().expect("retained projected element"), 11);
        drop(moved);
        assert_eq!(drops.load(Ordering::Relaxed), 1);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn last_owner_drops_payload_once_across_threads() {
        let drops = Arc::new(AtomicUsize::new(0));
        let owner = Shared::try_new(DropProbe(drops.clone())).expect("test allocation");
        std::thread::scope(|scope| {
            for _ in 0..8 {
                let worker = owner.clone();
                scope.spawn(move || {
                    for _ in 0..1024 {
                        drop(worker.clone());
                    }
                });
            }
        });
        assert_eq!(drops.load(Ordering::Relaxed), 0);
        drop(owner);
        assert_eq!(drops.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn zero_sized_and_overaligned_payloads_keep_valid_layouts() {
        #[repr(align(256))]
        struct Aligned(u8);
        let empty = Shared::try_new(()).expect("zero-sized payload");
        assert_eq!(*empty, ());
        assert!(Shared::ptr_eq(&empty, &empty.clone()));
        assert!(!Shared::ptr_eq(
            &empty,
            &Shared::try_new(()).expect("distinct zero-sized payload"),
        ));
        assert!(Shared::<()>::allocation_layout().size() >= size_of::<AtomicUsize>());
        let aligned = Shared::try_new(Aligned(7)).expect("aligned payload");
        assert_eq!(aligned.0, 7);
        assert_eq!((&raw const *aligned).addr() % 256, 0);
        assert_eq!(Shared::<Aligned>::allocation_layout().align(), 256);
    }
}
