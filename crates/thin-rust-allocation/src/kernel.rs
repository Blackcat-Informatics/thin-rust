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
//! - [`Range`] is one of many counted slices in a single allocation, each of which its
//!   sole owner may change. Safe code cannot divide an allocation between owners, and
//!   takes two allocations for each.
//!
//! WebAssembly builds do not compile this module.

use alloc::boxed::Box;
use alloc::collections::TryReserveError;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::alloc::Layout;
use core::marker::PhantomData;
use core::mem::offset_of;
use core::ops::Deref;
use core::ptr::NonNull;
use core::sync::atomic::{AtomicUsize, Ordering, fence};

use crate::base::{self, Lent, try_boxed_one_retaining};
use crate::growth::IN_PLACE;
use crate::shared::{Head, Slot, block_layout};
use crate::{SharedAllocError, SharedCloneError, StorageError};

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

// The count stands first, so that an owner of an erased type reaches it.
#[repr(C)]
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
        // SAFETY: this was the last owner, and nothing uses the pointer again.
        unsafe { destroy(self.pointer) };
    }
}

/// Free the storage of a counted value, then destroy the value.
///
/// # Safety
/// `pointer` is the header of a [`Block`] whose count its last owner gave up, after an
/// Acquire fence. Nothing else refers to it, and it is not used again.
unsafe fn destroy<T>(pointer: NonNull<Header<T>>) {
    // SAFETY: this was the last owner. Move its unpinned T onto the stack
    // before freeing the concrete control block. A payload-held workspace
    // grant therefore remains live through the original header deallocation.
    let value = unsafe { core::ptr::addr_of!((*pointer.as_ptr()).value).read() };
    // SAFETY: this header came from the global allocator for this layout,
    // and no live owner or payload remains in it. Deallocation precedes any
    // T destructor, including one that releases admission or unwinds.
    unsafe { alloc::alloc::dealloc(pointer.as_ptr().cast(), Layout::new::<Header<T>>()) };
    drop(value);
}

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
    /// The bytes from the header to the value.
    value: usize,
    destroy: unsafe fn(NonNull<()>),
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
                    value: offset_of!(Header<OwnedPayload<V, O>>, value.value),
                    destroy: owned_destroy::<V, O>,
                }
            },
            _value: PhantomData,
        })
    }
}

impl<V> OwnedBlock<V> {
    fn strong(&self) -> &AtomicUsize {
        // SAFETY: the factory erased a Header, which starts with its count under
        // repr(C). This handle owns one count, so the header is live, and only
        // atomic operations touch the count.
        unsafe { self.pointer.cast::<AtomicUsize>().as_ref() }
    }

    pub(crate) fn try_clone(&self) -> Result<Self, SharedCloneError> {
        clone_count(self.strong())?;
        Ok(Self {
            pointer: self.pointer,
            vtable: self.vtable,
            _value: PhantomData,
        })
    }
}

/// Destroy a payload of an erased type.
///
/// # Safety
/// `pointer` is the header of a `Block<OwnedPayload<V, O>>` of exactly these types and
/// meets the contract of [`destroy`].
unsafe fn owned_destroy<V, O>(pointer: NonNull<()>) {
    // SAFETY: the caller keeps the contract for these types.
    unsafe { destroy(pointer.cast::<Header<OwnedPayload<V, O>>>()) };
}

impl<V> Drop for OwnedBlock<V> {
    fn drop(&mut self) {
        if self.strong().fetch_sub(1, Ordering::Release) != 1 {
            return;
        }
        // Synchronize with earlier Release decrements before destroying the payload.
        fence(Ordering::Acquire);
        // SAFETY: this was the last owner of a header of the types of its factory,
        // which installed the matching function. The pointer is not used again.
        unsafe { (self.vtable.destroy)(self.pointer) };
    }
}

impl<V> Deref for OwnedBlock<V> {
    type Target = V;
    fn deref(&self) -> &V {
        // SAFETY: the matching factory stored the offset of the value in its header.
        // The pointer has the provenance of the whole block, this handle keeps the
        // block alive, and the value is immutable while the borrow of self lasts.
        unsafe { self.pointer.byte_add(self.vtable.value).cast().as_ref() }
    }
}

/// One of many counted slices in a single block, and how many of its words are in use.
///
/// The block has the layout of [`block_layout`]: a [`Head`] of the count of living
/// slices, their number and their capacity, then for each slice a [`Slot`] of the count
/// of its handles and the address of the block, with its words after it. Every handle
/// keeps the length, which only a sole owner changes, so all handles of one slice agree.
///
/// Invariant: `slot` points to an initialized [`Slot`] of a live block with the
/// provenance of the whole block. This handle owns one of the counts of the slot, a slot
/// with a count owns one of the counts of the block, and `length` is at most the capacity, which [`Lent`]
/// checks at each change.
pub(crate) struct Range<T> {
    slot: NonNull<Slot>,
    length: usize,
    // The block owns words of T, which all handles of a slice share.
    _words: PhantomData<Arc<[T]>>,
}

// SAFETY: handles share words that nobody changes, and a sole owner may change or hand
// over the words of its slice alone, as with an Arc<[T]>. All counts are atomic.
unsafe impl<T: Send + Sync> Send for Range<T> {}
// SAFETY: a shared handle gives shared access to T and atomic access to the counts.
unsafe impl<T: Send + Sync> Sync for Range<T> {}

impl<T> Range<T> {
    /// The bytes from a slot to its first word, as `Layout::extend` places it.
    const WORDS: usize = size_of::<Slot>().next_multiple_of(align_of::<T>());

    fn strong(&self) -> &AtomicUsize {
        // SAFETY: the first word of the live slot is its count. After the array is
        // published only atomic operations touch it.
        unsafe { self.slot.cast::<AtomicUsize>().as_ref() }
    }

    fn block(&self) -> NonNull<u8> {
        // SAFETY: the second word of the live slot holds the address of its block and
        // never changes.
        unsafe { self.slot.cast::<NonNull<u8>>().add(1).read() }
    }

    fn words(&self) -> NonNull<T> {
        // SAFETY: the words follow the slot at this offset within the same block, and
        // the pointer has the provenance of the block.
        unsafe { self.slot.byte_add(Self::WORDS) }.cast()
    }
}

impl<T: Copy> Range<T> {
    /// Make `buffers` empty slices of `capacity` words and give each to `keep`.
    pub(crate) fn try_each(
        buffers: usize,
        capacity: usize,
        zero: T,
        mut keep: impl FnMut(Self),
    ) -> Result<(), SharedAllocError> {
        if buffers == 0 {
            return Ok(());
        }
        let (layout, first, stride) =
            block_layout::<T>(buffers, capacity).map_err(|_| SharedAllocError)?;
        // SAFETY: the layout holds a Head of three words, so its size is not zero.
        let block = unsafe { alloc::alloc::alloc(layout) };
        let block = NonNull::new(block).ok_or(SharedAllocError)?;
        // SAFETY: the block starts with room for a Head at its alignment, and is fresh.
        unsafe { block.cast::<Head>().write([buffers, buffers, capacity]) };
        for index in 0..buffers {
            // SAFETY: block_layout places slot `index` at this offset within the block,
            // aligned for a Slot and for T.
            let slot = unsafe { block.byte_add(first + index * stride) }.cast::<Slot>();
            // SAFETY: a Slot is an array of two words. The first is a count and the
            // second holds a pointer, for which a word has the size and alignment.
            unsafe {
                slot.cast::<usize>().write(1);
                slot.cast::<NonNull<u8>>().add(1).write(block);
            }
            // SAFETY: the words follow the slot at this offset, inside its stride.
            let words = unsafe { slot.byte_add(Self::WORDS) }.cast::<T>();
            for at in 0..capacity {
                // SAFETY: `at` is below the capacity that the stride has room for.
                unsafe { words.add(at).write(zero) };
            }
        }
        for index in 0..buffers {
            // SAFETY: the same slot as above. The block counts one for it, and this
            // handle takes the one count that the slot starts with.
            let slot = unsafe { block.byte_add(first + index * stride) }.cast();
            keep(Self {
                slot,
                length: 0,
                _words: PhantomData,
            });
        }
        Ok(())
    }

    pub(crate) fn capacity(&self) -> usize {
        // SAFETY: the third word of the live head is the capacity and never changes.
        unsafe { self.block().cast::<usize>().add(2).read() }
    }

    pub(crate) fn try_clone(&self) -> Result<Self, SharedCloneError> {
        clone_count(self.strong())?;
        Ok(Self {
            slot: self.slot,
            length: self.length,
            _words: PhantomData,
        })
    }

    /// Lend every word and the length to a sole owner.
    pub(crate) fn exclusive(&mut self) -> Option<Lent<'_, T>> {
        // Acquire synchronizes with the release of every earlier handle.
        if self.strong().load(Ordering::Acquire) != 1 {
            return None;
        }
        let capacity = self.capacity();
        // SAFETY: this handle is the only one of its slice and is borrowed mutably, so
        // no other reference to these initialized words exists or can be made. Slices
        // do not overlap, and the counts lie outside the words.
        let words = unsafe { NonNull::slice_from_raw_parts(self.words(), capacity).as_mut() };
        Some(Lent::new(words, &mut self.length))
    }
}

impl<T: Copy> Deref for Range<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        // SAFETY: the length is at most the capacity, every word is initialized, and
        // this handle keeps the block alive. A change needs the sole handle and a
        // mutable borrow of it, which the borrow of self excludes.
        unsafe { NonNull::slice_from_raw_parts(self.words(), self.length).as_ref() }
    }
}

impl<T> Drop for Range<T> {
    fn drop(&mut self) {
        if self.strong().fetch_sub(1, Ordering::Release) != 1 {
            return;
        }
        // The slot has no other handle, but it still owns a count of the block.
        let block = self.block();
        // SAFETY: the first word of the live head counts the living slices, and only
        // atomic operations touch it after the array is published.
        let living = unsafe { block.cast::<AtomicUsize>().as_ref() };
        // The slice before this one gave up its words with Release as well.
        fence(Ordering::Acquire);
        if living.fetch_sub(1, Ordering::Release) != 1 {
            return;
        }
        // Synchronize with the last use of every other slice before freeing them all.
        fence(Ordering::Acquire);
        // SAFETY: this was the last slice of the block, so the head has no other user.
        let [_, buffers, capacity] = unsafe { block.cast::<Head>().read() };
        let Ok((layout, ..)) = block_layout::<T>(buffers, capacity) else {
            unreachable!("the block was allocated with this layout")
        };
        // SAFETY: the global allocator served the block for this same layout, nothing
        // refers to it any more, and its words are Copy and need no destructor.
        unsafe { alloc::alloc::dealloc(block.as_ptr(), layout) };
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
