// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The native forms of the owners and moves: the only code in the crate allowed
//! `unsafe`.
//!
//! Each form gives the results and the refusals of its form in `base` and does
//! what safe code cannot express:
//!
//! - [`try_boxed_retaining`] names the storage of a `Box<[T; 1]>` as a `Box<T>`.
//!   Safe code has no such conversion and allocates twice.
//! - [`try_shrink_in_place`] asks the allocator to resize a buffer and reports its
//!   refusal. The shrinking methods of the standard library have no refusal, and
//!   the safe form needs a second buffer and copies every element.
//! - [`Block`] keeps a value and its count in one allocation that can be refused.
//!   The standard shared pointer has no stable refusal, so the safe form takes a
//!   second allocation and one more pointer on each read. The count refuses in one
//!   atomic step.
//! - [`View`] keeps the address of a part beside its owner. Safe code cannot, and
//!   selects the part again on each read.
//! - [`OwnedBlock`] erases the type of the owner behind the one pointer of a
//!   [`Block`].
//!
//! WebAssembly builds do not compile this module.

use alloc::boxed::Box;
use alloc::collections::TryReserveError;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::alloc::Layout;
use core::marker::PhantomData;
use core::ops::Deref;
use core::ptr::NonNull;
use core::sync::atomic::{AtomicUsize, Ordering, fence};

use crate::base::{self, try_boxed_one_retaining};
use crate::{SharedAllocError, SharedCloneError, StorageError};

/// The least extent, in bytes, that is resized in place. A copy of fewer bytes
/// takes less time than the call that resizes the allocation.
const IN_PLACE: usize = 1024;

/// Move a vector into storage of exactly its length by the faster of both forms.
/// A refusal leaves the original vector and its storage unchanged.
pub(crate) fn try_shrink_to_fit<T>(values: &mut Vec<T>) -> Result<(), StorageError> {
    if size_of_val(values.as_slice()) < IN_PLACE {
        return base::try_shrink_to_fit(values);
    }
    try_shrink_in_place(values)
}

/// Shrink an owned vector fallibly, restoring its original allocation on refusal.
/// Accounting and progress callbacks belong outside this ownership transition.
fn try_shrink_in_place<T>(values: &mut Vec<T>) -> Result<(), StorageError> {
    if size_of::<T>() == 0 || values.capacity() == values.len() {
        return Ok(());
    }
    if values.is_empty() {
        drop(core::mem::take(values));
        return Ok(());
    }
    let old = Layout::array::<T>(values.capacity()).map_err(|_| StorageError::SizeOverflow)?;
    let new = Layout::array::<T>(values.len()).map_err(|_| StorageError::SizeOverflow)?;
    let length = values.len();
    let capacity = values.capacity();
    let mut original = core::mem::ManuallyDrop::new(core::mem::take(values));
    let pointer = original.as_mut_ptr();
    // SAFETY: this nonempty, non-ZST Vec owns the global allocation described
    // by its original capacity. Both layouts are checked and have T's alignment;
    // the new nonzero extent retains every initialized element. No callback or
    // fallible operation intervenes before exactly one Vec owner is restored.
    let resized = unsafe { alloc::alloc::realloc(pointer.cast(), old, new.size()) }.cast::<T>();
    let refused = resized.is_null();
    // SAFETY: null preserves the original allocation, length and capacity.
    // Success transfers that allocation to the returned pointer with exactly
    // the requested layout. ManuallyDrop never destroys the superseded owner.
    *values = unsafe {
        Vec::from_raw_parts(
            if refused { pointer } else { resized },
            length,
            if refused { capacity } else { length },
        )
    };
    if refused {
        Err(StorageError::AllocationFailed)
    } else {
        Ok(())
    }
}

/// Allocate one sized payload, returning the value beside a refusal.
pub(crate) fn try_boxed_retaining<T>(value: T) -> Result<Box<T>, (T, TryReserveError)> {
    let storage = try_boxed_one_retaining(value)?;
    // SAFETY: a one-element array and its element have identical layout and
    // alignment. The returned Box owns the same allocation exactly once.
    Ok(unsafe { Box::from_raw(Box::into_raw(storage).cast::<T>()) })
}

/// Count one more owner or refuse, in one atomic step.
fn clone_count(strong: &AtomicUsize) -> Result<(), SharedCloneError> {
    let mut count = strong.load(Ordering::Relaxed);
    loop {
        if count >= usize::MAX / 2 {
            return Err(SharedCloneError);
        }
        match strong.compare_exchange_weak(count, count + 1, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return Ok(()),
            Err(current) => count = current,
        }
    }
}

struct Header<T> {
    strong: AtomicUsize,
    value: T,
}

// Only the uninitialized allocation is owned. The initialized Header<T>
// transfers directly to Block; unwinding a factory cannot leak this block.
struct UninitializedAllocation {
    pointer: NonNull<u8>,
    layout: Layout,
}
impl Drop for UninitializedAllocation {
    fn drop(&mut self) {
        // SAFETY: this guard owns fresh global-allocator storage for this layout.
        unsafe { alloc::alloc::dealloc(self.pointer.as_ptr(), self.layout) };
    }
}

/// A counted value in one allocation, without weak owners.
pub(crate) struct Block<T> {
    pointer: NonNull<Header<T>>,
    // The allocation owns a T; drop-check and unwinding follow a shared owner.
    _owner: PhantomData<Arc<Header<T>>>,
}

// Moving the owner moves only its pointer, never the allocated payload. Like
// Arc, this pointer is Unpin even when the pointee is not; pinning the owner
// does not structurally pin T. Avoid deriving this property through T's entire
// recursive ownership graph.
impl<T> Unpin for Block<T> {}

// SAFETY: References expose only &T. Ownership may cross threads only when T
// permits both transfer and shared access. The strong count is atomic.
unsafe impl<T: Send + Sync> Send for Block<T> {}
// SAFETY: Same immutable access and atomic lifetime protocol as Send above.
unsafe impl<T: Send + Sync> Sync for Block<T> {}

impl<T> Block<T> {
    pub(crate) fn same(left: &Self, right: &Self) -> bool {
        left.pointer == right.pointer
    }

    pub(crate) fn count(&self) -> usize {
        // SAFETY: this reference owns one strong count in the live header.
        unsafe { self.pointer.as_ref() }
            .strong
            .load(Ordering::Acquire)
    }

    pub(crate) fn get_mut(&mut self) -> Option<&mut T> {
        // SAFETY: this live reference owns the header. Acquire synchronizes
        // with prior owner releases; exclusivity plus count one excludes any
        // simultaneous payload borrow or reference-count increment.
        let unique = unsafe { self.pointer.as_ref() }
            .strong
            .load(Ordering::Acquire)
            == 1;
        if unique {
            // SAFETY: uniqueness was established before creating any mutable
            // header reference; no weak owner can acquire a new strong owner.
            Some(unsafe { &mut self.pointer.as_mut().value })
        } else {
            None
        }
    }

    pub(crate) fn try_new_with(factory: impl FnOnce() -> T) -> Result<Self, SharedAllocError> {
        // SAFETY: alloc supplies null or global-allocator storage for this layout.
        unsafe { Self::try_new_with_allocator(factory, |layout| alloc::alloc::alloc(layout)) }
    }

    /// Internal allocation boundary, also exercised by null-allocator tests.
    ///
    /// # Safety
    /// The allocator returns null, or fresh global-allocator storage for exactly
    /// the supplied nonzero layout. It must not return an alias or other storage.
    unsafe fn try_new_with_allocator(
        factory: impl FnOnce() -> T,
        allocate: impl FnOnce(Layout) -> *mut u8,
    ) -> Result<Self, SharedAllocError> {
        const {
            let (charged, layout) = (
                Layout::new::<(AtomicUsize, T)>(),
                Layout::new::<Header<T>>(),
            );
            assert!(charged.size() == layout.size() && charged.align() == layout.align());
        }
        let layout = Layout::new::<Header<T>>();
        let pointer = NonNull::new(allocate(layout).cast::<Header<T>>()).ok_or(SharedAllocError)?;
        // Keep the still-uninitialized destination under a deallocation guard
        // while arbitrary caller code runs. No T drop can run on this storage.
        let pending = UninitializedAllocation {
            pointer: pointer.cast(),
            layout,
        };
        let value = factory();
        // SAFETY: the allocation contract provides aligned, fresh storage;
        // no reference is exposed before this initialization.
        unsafe {
            pointer.as_ptr().write(Header {
                strong: AtomicUsize::new(1),
                value,
            });
        };
        #[expect(
            clippy::mem_forget,
            reason = "the published header owns this storage now"
        )]
        core::mem::forget(pending);
        Ok(Self {
            pointer,
            _owner: PhantomData,
        })
    }

    pub(crate) fn try_clone(&self) -> Result<Self, SharedCloneError> {
        // SAFETY: self holds a strong reference, so the header is live.
        let header = unsafe { self.pointer.as_ref() };
        clone_count(&header.strong)?;
        Ok(Self {
            pointer: self.pointer,
            _owner: PhantomData,
        })
    }
}

impl<T> Deref for Block<T> {
    type Target = T;
    fn deref(&self) -> &T {
        // SAFETY: this strong owner keeps the initialized allocation alive;
        // mutation and raw pointer extraction are not exposed.
        unsafe { &self.pointer.as_ref().value }
    }
}

impl<T> Drop for Block<T> {
    fn drop(&mut self) {
        // SAFETY: this owner has not yet released its strong reference.
        let header = unsafe { self.pointer.as_ref() };
        if header.strong.fetch_sub(1, Ordering::Release) != 1 {
            return;
        }
        // Synchronize with earlier Release decrements before destroying T.
        fence(Ordering::Acquire);
        // SAFETY: this was the last owner. Move its unpinned T onto the stack
        // before freeing the concrete control block. A payload-held workspace
        // grant therefore remains live through the original header deallocation.
        let value = unsafe { core::ptr::addr_of!((*self.pointer.as_ptr()).value).read() };
        // SAFETY: this header came from the global allocator for this layout,
        // and no live owner or payload remains in it. Deallocation precedes any
        // T destructor, including one that releases admission or unwinds.
        unsafe { alloc::alloc::dealloc(self.pointer.as_ptr().cast(), Layout::new::<Header<T>>()) };
        drop(value);
    }
}

/// A value that shares the one allocation of a [`Block`] as it stands.
pub(crate) type Counted<T> = Block<T>;

/// A descendant of a counted value, kept by its address.
pub(crate) struct View<T, U> {
    owner: Block<T>,
    value: NonNull<U>,
    // Gives the handle the width that it has in every form, so that a caller who
    // charges an array of handles is refused at the same limit.
    _width: usize,
}

// SAFETY: the immutable descendant stays inside its retained Block owner. Both
// the owner's payload and the projected shared reference may cross threads.
unsafe impl<T: Send + Sync, U: Sync> Send for View<T, U> {}
// SAFETY: projections provide shared access only; the original atomic owner
// keeps the entire immutable descendant alive for every retained projection.
unsafe impl<T: Send + Sync, U: Sync> Sync for View<T, U> {}

impl<T, U> View<T, U> {
    pub(crate) fn new(owner: Block<T>, select: impl for<'a> Fn(&'a T) -> &'a U) -> Self {
        let value = NonNull::from(select(&owner));
        Self {
            owner,
            value,
            _width: 0,
        }
    }

    pub(crate) fn owner(&self) -> &Block<T> {
        &self.owner
    }

    pub(crate) fn try_project<V>(
        &self,
        select: impl for<'a> Fn(&'a U) -> Option<&'a V>,
    ) -> Result<Option<View<T, V>>, SharedCloneError> {
        let Some(value) = select(self).map(NonNull::from) else {
            return Ok(None);
        };
        Ok(Some(View {
            owner: self.owner.try_clone()?,
            value,
            _width: 0,
        }))
    }

    pub(crate) fn try_clone(&self) -> Result<Self, SharedCloneError> {
        Ok(Self {
            owner: self.owner.try_clone()?,
            value: self.value,
            _width: 0,
        })
    }
}

impl<T, U> Deref for View<T, U> {
    type Target = U;
    fn deref(&self) -> &U {
        // SAFETY: construction projects from the live Block<T> payload and
        // subsequent projections use only descendants of an existing view.
        // Block<T> is immutable after publication and its allocation cannot
        // move while this view retains a strong owner.
        unsafe { self.value.as_ref() }
    }
}

struct OwnedPayload<V, O> {
    value: V,
    // The actual payload dies before its original admission owner.
    _owner: O,
}

struct OwnedVtable {
    borrow: unsafe fn(NonNull<()>) -> NonNull<()>,
    clone: unsafe fn(NonNull<()>) -> Result<(), SharedCloneError>,
    drop: unsafe fn(NonNull<()>),
}

/// A counted value beside an owner whose type the private vtable erases.
/// Shallow cloning follows the single [`Block`] lifetime protocol.
pub(crate) struct OwnedBlock<V> {
    pointer: NonNull<()>,
    vtable: &'static OwnedVtable,
    _value: PhantomData<Arc<V>>,
}

// SAFETY: factories require both payload and original owner to be Send + Sync.
unsafe impl<V: Send + Sync> Send for OwnedBlock<V> {}
// SAFETY: only immutable borrowed payloads are exposed; Block is atomic.
unsafe impl<V: Send + Sync> Sync for OwnedBlock<V> {}

impl<V: Send + Sync + 'static> OwnedBlock<V> {
    pub(crate) fn try_new_with<O: Send + Sync + 'static>(
        factory: impl FnOnce() -> (V, O),
    ) -> Result<Self, SharedAllocError> {
        let shared = Block::try_new_with(|| {
            let (value, owner) = factory();
            OwnedPayload {
                value,
                _owner: owner,
            }
        })?;
        let pointer = shared.pointer.cast();
        #[expect(clippy::mem_forget, reason = "the erased handle takes over this count")]
        core::mem::forget(shared);
        Ok(Self {
            pointer,
            vtable: const {
                &OwnedVtable {
                    borrow: owned_borrow::<V, O>,
                    clone: owned_clone::<V, O>,
                    drop: owned_drop::<V, O>,
                }
            },
            _value: PhantomData,
        })
    }
}

impl<V> OwnedBlock<V> {
    pub(crate) fn try_clone(&self) -> Result<Self, SharedCloneError> {
        // SAFETY: self owns a live reference installed by the matching factory.
        unsafe {
            (self.vtable.clone)(self.pointer)?;
        }
        Ok(Self {
            pointer: self.pointer,
            vtable: self.vtable,
            _value: PhantomData,
        })
    }
}

/// Find the value beside its owner.
///
/// # Safety
/// `pointer` is the live header of a `Block<OwnedPayload<V, O>>` of exactly these
/// types, and a strong count of it lives for as long as the result is used.
unsafe fn owned_borrow<V, O>(pointer: NonNull<()>) -> NonNull<()> {
    // SAFETY: only the corresponding OwnedPayload<V,O> factory installs this.
    let header = unsafe { pointer.cast::<Header<OwnedPayload<V, O>>>().as_ref() };
    NonNull::from(&header.value.value).cast()
}

/// Count one more owner of a payload of an erased type.
///
/// # Safety
/// `pointer` is the live header of a `Block<OwnedPayload<V, O>>` of exactly these
/// types, and the caller holds a strong count of it during the call.
unsafe fn owned_clone<V, O>(pointer: NonNull<()>) -> Result<(), SharedCloneError> {
    let shared = core::mem::ManuallyDrop::new(Block::<OwnedPayload<V, O>> {
        pointer: pointer.cast(),
        _owner: PhantomData,
    });
    let clone = shared.try_clone()?;
    #[expect(clippy::mem_forget, reason = "the erased handle takes over this count")]
    core::mem::forget(clone);
    Ok(())
}

/// Give up one strong count of a payload of an erased type.
///
/// # Safety
/// `pointer` is the live header of a `Block<OwnedPayload<V, O>>` of exactly these
/// types. The caller transfers one strong count and does not use it again.
unsafe fn owned_drop<V, O>(pointer: NonNull<()>) {
    // Block frees the concrete header before payload and original owner.
    drop(Block::<OwnedPayload<V, O>> {
        pointer: pointer.cast(),
        _owner: PhantomData,
    });
}

impl<V> Drop for OwnedBlock<V> {
    fn drop(&mut self) {
        // SAFETY: each carrier owns one reference of its factory's type.
        unsafe {
            (self.vtable.drop)(self.pointer);
        }
    }
}

impl<V> Deref for OwnedBlock<V> {
    type Target = V;
    fn deref(&self) -> &V {
        // SAFETY: matching factory and a live reference; borrow tied to self.
        unsafe { (self.vtable.borrow)(self.pointer).cast().as_ref() }
    }
}

#[cfg(test)]
mod tests {
    use alloc::sync::Arc;
    use core::cell::Cell;
    use core::sync::atomic::{AtomicUsize, Ordering};

    use super::{Block, clone_count};
    use crate::{SharedAllocError, SharedCloneError};

    struct DropProbe(Arc<AtomicUsize>);
    impl Drop for DropProbe {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    #[test]
    fn null_allocator_refusal_drops_input_once() {
        let drops = Arc::new(AtomicUsize::new(0));
        let original = DropProbe(drops.clone());
        let refuse = |_| core::ptr::null_mut();
        // SAFETY: null satisfies the allocation boundary's refusal contract.
        let result = unsafe { Block::try_new_with_allocator(|| original, refuse) };
        assert!(matches!(result, Err(SharedAllocError)));
        assert_eq!(drops.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn allocation_refusal_never_invokes_payload_factory() {
        let invoked = Cell::new(false);
        // SAFETY: null satisfies the exact allocation-refusal contract.
        let result = unsafe {
            Block::try_new_with_allocator(
                || {
                    invoked.set(true);
                    7u8
                },
                |_| core::ptr::null_mut(),
            )
        };
        assert!(matches!(result, Err(SharedAllocError)));
        assert!(!invoked.get());
    }

    #[test]
    fn checked_clone_refuses_without_wrapping_count() {
        let owner = Block::try_new_with(|| 7u8).expect("test allocation");
        // SAFETY: test owns the only strong reference; no other thread can use
        // it. Restore the real count before its destructor executes.
        let count = unsafe { &owner.pointer.as_ref().strong };
        count.store(usize::MAX / 2, Ordering::Relaxed);
        let refused = owner.try_clone();
        assert!(matches!(refused, Err(SharedCloneError)));
        assert_eq!(count.load(Ordering::Relaxed), usize::MAX / 2);
        count.store(1, Ordering::Relaxed);
    }

    /// Threads that race for the last place get it once, and the count never
    /// passes the limit.
    #[test]
    fn racing_clones_stop_exactly_at_the_limit() {
        let count = AtomicUsize::new(usize::MAX / 2 - 3);
        let admitted = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    if clone_count(&count).is_ok() {
                        admitted.fetch_add(1, Ordering::Relaxed);
                    }
                });
            }
        });
        assert_eq!(admitted.into_inner(), 3);
        assert_eq!(count.into_inner(), usize::MAX / 2);
    }
}
