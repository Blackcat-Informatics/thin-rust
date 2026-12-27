// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The base form of every owner, in safe code.
//!
//! A payload stands in storage of its own, which is reserved with a typed
//! refusal. The standard shared pointer counts the owners of that storage, and
//! its control block is allocated without a refusal. The public types hold these
//! forms and add no second one.

use alloc::boxed::Box;
use alloc::collections::TryReserveError;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::marker::PhantomData;
use core::ops::Deref;
use core::panic::{RefUnwindSafe, UnwindSafe};
use core::sync::atomic::{Ordering, fence};

use crate::{SharedAllocError, SharedCloneError, StorageError};

/// Reserve the storage of exactly one element before its value exists.
fn reserve_one<T>() -> Result<Vec<T>, TryReserveError> {
    let mut storage = Vec::new();
    storage.try_reserve_exact(1)?;
    if size_of::<T>() != 0 && storage.capacity() != 1 {
        // The contract promises at least one element. More would make the
        // conversion to a box reallocate without a refusal, so this asks for
        // an extent that no allocator serves and returns that typed refusal.
        storage.try_reserve_exact(usize::MAX)?;
    }
    Ok(storage)
}

/// Fill reserved storage and freeze it without a second allocation.
fn fill_one<T>(mut storage: Vec<T>, value: T) -> Box<[T; 1]> {
    storage.push(value);
    storage
        .into_boxed_slice()
        .try_into()
        .unwrap_or_else(|_| unreachable!("one element was inserted"))
}

/// Move the value out and free its storage, in that order.
#[expect(clippy::boxed_local, reason = "the box is freed here")]
fn unbox<T>(storage: Box<[T; 1]>) -> T {
    let [value] = *storage;
    value
}

pub(crate) fn try_boxed_one_retaining<T>(value: T) -> Result<Box<[T; 1]>, (T, TryReserveError)> {
    match reserve_one() {
        Ok(storage) => Ok(fill_one(storage, value)),
        Err(cause) => Err((value, cause)),
    }
}

/// Box one value behind a reservation of the same layout.
///
/// Safe code cannot turn the storage of a `Box<[T; 1]>` into a `Box<T>`. The
/// reservation reports the refusal, then gives its storage back, and the box
/// asks for the same layout again. The process stops only where the allocator
/// refuses that second request.
pub(crate) fn try_boxed_retaining<T>(value: T) -> Result<Box<T>, (T, TryReserveError)> {
    match reserve_one::<T>() {
        // Without the opaque use the optimizer removes the unused reservation
        // together with its refusal.
        Ok(storage) => drop(core::hint::black_box(storage)),
        Err(cause) => return Err((value, cause)),
    }
    Ok(Box::new(value))
}

/// Move a vector into storage of exactly its length.
/// A refusal leaves the original vector and its storage unchanged.
pub(crate) fn try_shrink_to_fit<T>(values: &mut Vec<T>) -> Result<(), StorageError> {
    if size_of::<T>() == 0 || values.capacity() == values.len() {
        return Ok(());
    }
    let mut exact = Vec::new();
    if exact.try_reserve_exact(values.len()).is_err() {
        return Err(StorageError::AllocationFailed);
    }
    if exact.capacity() != values.len() {
        return Err(StorageError::SizeOverflow);
    }
    exact.append(values);
    *values = exact;
    Ok(())
}

/// Move all elements into an empty, preallocated vector.
///
/// The callback admits every piece of at most 256 bytes before the first element
/// moves, so a refusal or a panic leaves the source complete and the destination
/// empty.
pub(crate) fn relocate<T>(
    source: &mut Vec<T>,
    destination: &mut Vec<T>,
    mut checkpoint: impl FnMut(u64) -> Result<(), StorageError>,
) -> Result<(), StorageError> {
    assert!(destination.is_empty());
    assert!(destination.capacity() >= source.len());
    let bytes = source
        .len()
        .checked_mul(size_of::<T>())
        .ok_or(StorageError::SizeOverflow)?;
    let mut offset = 0;
    while offset < bytes {
        let count = (bytes - offset).min(256);
        checkpoint(count as u64)?;
        offset += count;
    }
    destination.append(source);
    Ok(())
}

/// Refuse one more owner at half of the greatest count.
fn admit_clone(count: usize) -> Result<(), SharedCloneError> {
    if count >= usize::MAX / 2 {
        return Err(SharedCloneError);
    }
    Ok(())
}

/// One counted reference to a block. It holds the block until it is dropped.
struct Handle<B>(Option<Arc<B>>);

impl<B> Handle<B> {
    fn new(block: B) -> Self {
        Self(Some(Arc::new(block)))
    }

    fn owner(&self) -> &Arc<B> {
        match &self.0 {
            Some(owner) => owner,
            None => unreachable!("a handle gives its block up only when it is dropped"),
        }
    }

    fn try_clone(&self) -> Result<Self, SharedCloneError> {
        let owner = self.owner();
        admit_clone(Arc::strong_count(owner))?;
        Ok(Self(Some(Arc::clone(owner))))
    }

    fn get_mut(&mut self) -> Option<&mut B> {
        self.0.as_mut().and_then(Arc::get_mut)
    }

    /// Give the reference up. The last one receives the block, after the control
    /// block of the count is freed.
    fn release(&mut self) -> Option<B> {
        self.0.take().and_then(Arc::into_inner)
    }
}

impl<B> Deref for Handle<B> {
    type Target = B;
    fn deref(&self) -> &B {
        self.owner()
    }
}

/// A counted value in fallibly reserved storage.
pub(crate) struct Block<T>(Handle<Box<[T; 1]>>);

impl<T> Block<T> {
    pub(crate) fn try_new_with(factory: impl FnOnce() -> T) -> Result<Self, SharedAllocError> {
        let Ok(storage) = reserve_one() else {
            return Err(SharedAllocError);
        };
        Ok(Self(Handle::new(fill_one(storage, factory()))))
    }

    pub(crate) fn same(left: &Self, right: &Self) -> bool {
        Arc::ptr_eq(left.0.owner(), right.0.owner())
    }

    pub(crate) fn count(&self) -> usize {
        let count = Arc::strong_count(self.0.owner());
        // Pairs with the release of every owner that is gone from the count.
        fence(Ordering::Acquire);
        count
    }

    pub(crate) fn try_clone(&self) -> Result<Self, SharedCloneError> {
        self.0.try_clone().map(Self)
    }

    pub(crate) fn get_mut(&mut self) -> Option<&mut T> {
        let [value] = &mut **self.0.get_mut()?;
        Some(value)
    }
}

impl<T> Deref for Block<T> {
    type Target = T;
    fn deref(&self) -> &T {
        let [value] = &**self.0;
        value
    }
}

impl<T> Drop for Block<T> {
    fn drop(&mut self) {
        // The storage is free before the value is destroyed, so a value that
        // refunds an account does it for storage that no longer exists.
        drop(self.0.release().map(unbox));
    }
}

/// A value and the owner of its admission, whose type this trait erases.
trait Owned<V> {
    fn value(&self) -> &V;
    /// Free the storage, then destroy the value and at last its owner.
    fn destroy(self: Box<Self>);
}

/// A value that dies before the owner of its admission.
pub(crate) struct OwnedPayload<V, O> {
    value: V,
    _owner: O,
}

impl<V, O> Owned<V> for [OwnedPayload<V, O>; 1] {
    fn value(&self) -> &V {
        let [payload] = self;
        &payload.value
    }

    fn destroy(self: Box<Self>) {
        drop(unbox(self));
    }
}

/// A counted value beside an owner of an erased type.
pub(crate) struct OwnedBlock<V> {
    handle: Handle<Box<dyn Owned<V> + Send + Sync>>,
    // Crossing a thread needs a value that can be sent and shared.
    _value: PhantomData<Arc<V>>,
}

impl<V: Send + Sync + 'static> OwnedBlock<V> {
    pub(crate) fn try_new_with<O: Send + Sync + 'static>(
        factory: impl FnOnce() -> (V, O),
    ) -> Result<Self, SharedAllocError> {
        let Ok(storage) = reserve_one() else {
            return Err(SharedAllocError);
        };
        let (value, owner) = factory();
        let payload = OwnedPayload {
            value,
            _owner: owner,
        };
        Ok(Self {
            handle: Handle::new(fill_one(storage, payload)),
            _value: PhantomData,
        })
    }
}

impl<V> OwnedBlock<V> {
    pub(crate) fn try_clone(&self) -> Result<Self, SharedCloneError> {
        Ok(Self {
            handle: self.handle.try_clone()?,
            _value: PhantomData,
        })
    }
}

impl<V> Deref for OwnedBlock<V> {
    type Target = V;
    fn deref(&self) -> &V {
        (**self.handle).value()
    }
}

impl<V> Drop for OwnedBlock<V> {
    fn drop(&mut self) {
        if let Some(payload) = self.handle.release() {
            payload.destroy();
        }
    }
}

// The erased owner is never lent, so unwinding shows the value alone.
impl<V: UnwindSafe> UnwindSafe for OwnedBlock<V> {}
impl<V: RefUnwindSafe> RefUnwindSafe for OwnedBlock<V> {}

/// The words of one shared destination, and how many of them are in use.
///
/// Every handle keeps the length. Only a sole owner changes it, so all handles
/// of one destination agree.
pub(crate) struct Range<T> {
    words: Handle<Vec<T>>,
    length: usize,
}

impl<T: Copy> Range<T> {
    /// Reserve and fill one destination of `capacity` words.
    pub(crate) fn try_new(capacity: usize, zero: T) -> Result<Self, SharedAllocError> {
        let mut words = Vec::new();
        if words.try_reserve_exact(capacity).is_err() {
            return Err(SharedAllocError);
        }
        words.resize(capacity, zero);
        Ok(Self {
            words: Handle::new(words),
            length: 0,
        })
    }

    pub(crate) fn capacity(&self) -> usize {
        self.words.len()
    }

    pub(crate) fn try_clone(&self) -> Result<Self, SharedCloneError> {
        Ok(Self {
            words: self.words.try_clone()?,
            length: self.length,
        })
    }

    /// Lend every word and the length to a sole owner.
    pub(crate) fn exclusive(&mut self) -> Option<(&mut [T], &mut usize)> {
        Some((self.words.get_mut()?, &mut self.length))
    }
}

impl<T> Deref for Range<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        &self.words[..self.length]
    }
}

#[cfg(test)]
mod tests {
    use alloc::rc::Rc;
    use alloc::vec::Vec;
    use core::cell::Cell;
    use core::sync::atomic::{AtomicUsize, Ordering};

    use super::admit_clone;
    use crate::{Memory, Resident, SharedCloneError, StorageError};

    /// The refusal stands at half of the greatest count.
    #[test]
    fn a_clone_is_refused_at_half_of_the_greatest_count() {
        assert_eq!(admit_clone(1), Ok(()));
        assert_eq!(admit_clone(usize::MAX / 2 - 1), Ok(()));
        assert_eq!(admit_clone(usize::MAX / 2), Err(SharedCloneError));
        assert_eq!(admit_clone(usize::MAX), Err(SharedCloneError));
    }

    /// Cancellation and unwinding during relocation retain one payload owner;
    /// successful relocation transfers that owner without duplicating drops.
    #[test]
    #[expect(
        clippy::items_after_statements,
        reason = "each payload stands beside its part of the case"
    )]
    fn relocation_preserves_owning_payloads_across_refusal_and_unwind() {
        struct Payload(Rc<Cell<usize>>);
        impl Drop for Payload {
            fn drop(&mut self) {
                self.0.set(self.0.get() + 1);
            }
        }
        let drops = Rc::new(Cell::new(0));
        let mut source: Vec<_> = (0..100).map(|_| Payload(Rc::clone(&drops))).collect();
        let mut destination = Vec::with_capacity(source.len() + 17);
        let pointer = source.as_ptr();
        let mut calls = 0;
        let refused = super::relocate(&mut source, &mut destination, |_| {
            calls += 1;
            if calls == 2 {
                Err(StorageError::AdmissionFailed)
            } else {
                Ok(())
            }
        });
        assert!(refused.is_err());
        assert_eq!(source.as_ptr(), pointer);
        assert_eq!(source.len(), 100);
        assert!(destination.is_empty());
        assert_eq!(drops.get(), 0);
        let mut calls = 0;
        let unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            super::relocate(&mut source, &mut destination, |_| {
                calls += 1;
                assert!(calls != 2, "injected relocation callback panic");
                Ok(())
            })
        }));
        assert!(unwind.is_err());
        assert_eq!(source.len(), 100);
        assert!(destination.is_empty());
        super::relocate(&mut source, &mut destination, |_| Ok(())).unwrap();
        assert!(source.is_empty());
        assert_eq!(destination.len(), 100);
        drop(source);
        assert_eq!(drops.get(), 0);
        let mut resident = Resident;
        let mut memory =
            Memory::resume(&mut resident, destination.capacity() * size_of::<Payload>());
        let frozen = memory.boxed_slice(destination).unwrap();
        assert_eq!(frozen.len(), 100);
        assert_eq!(memory.admitted_bytes(), 100 * size_of::<Payload>());
        assert_eq!(drops.get(), 0);
        drop(frozen);
        memory.release_bytes(100 * size_of::<Payload>()).unwrap();
        assert_eq!(memory.admitted_bytes(), 0);
        assert_eq!(drops.get(), 100);

        let empty = Vec::<Payload>::with_capacity(17);
        let mut memory = Memory::resume(&mut resident, empty.capacity() * size_of::<Payload>());
        let frozen = memory.boxed_slice(empty).unwrap();
        assert!(frozen.is_empty());
        assert_eq!(memory.admitted_bytes(), 0);
        drop(frozen);
        assert_eq!(drops.get(), 100);

        static ZST_DROPS: AtomicUsize = AtomicUsize::new(0);
        struct ZeroSized;
        impl Drop for ZeroSized {
            fn drop(&mut self) {
                ZST_DROPS.fetch_add(1, Ordering::Relaxed);
            }
        }
        let mut zero_sized = Vec::new();
        zero_sized.resize_with(3, || ZeroSized);
        let mut memory = Memory::new(&mut resident);
        let frozen = memory.boxed_slice(zero_sized).unwrap();
        assert_eq!(frozen.len(), 3);
        assert_eq!(memory.admitted_bytes(), 0);
        drop(frozen);
        assert_eq!(ZST_DROPS.load(Ordering::Relaxed), 3);
    }
}
