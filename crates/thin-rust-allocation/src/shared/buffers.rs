// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Bounded shared destinations that are admitted together.

use alloc::vec::Vec;
use core::alloc::Layout;
use core::fmt;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::AtomicUsize;

use super::{SharedAllocError, SharedCloneError};
use crate::form::Counted;
use crate::{Admission, Memory, StorageError};

/// The admitted count and length of one destination.
type Slot = (AtomicUsize, usize);

/// The admitted control of one whole array: a count, two vectors and a capacity,
/// which are eight machine words.
type Control = [usize; 8];

/// The words of one shared destination, and how many of them are in use.
///
/// Every handle keeps the length. Only a sole owner changes it, so all handles
/// of one destination agree.
struct Range<T> {
    words: Counted<Vec<T>>,
    length: usize,
}

impl<T: Copy> Range<T> {
    /// Reserve and fill one destination of `capacity` words.
    fn try_new(capacity: usize, zero: T) -> Result<Self, SharedAllocError> {
        let mut words = Vec::new();
        if words.try_reserve_exact(capacity).is_err() {
            return Err(SharedAllocError);
        }
        words.resize(capacity, zero);
        Ok(Self {
            words: Counted::try_new_with(|| words)?,
            length: 0,
        })
    }

    fn capacity(&self) -> usize {
        self.words.len()
    }

    fn try_clone(&self) -> Result<Self, SharedCloneError> {
        Ok(Self {
            words: self.words.try_clone()?,
            length: self.length,
        })
    }

    /// Lend every word and the length to a sole owner.
    fn exclusive(&mut self) -> Option<(&mut [T], &mut usize)> {
        Some((self.words.get_mut()?, &mut self.length))
    }
}

impl<T: Copy> Deref for Range<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        &self.words[..self.length]
    }
}

/// One bounded destination of an array that is admitted as a whole. Immutable
/// clones do not allocate. Its elements stay initialized for its lifetime, and
/// mutation is possible only through the sole handle to this destination.
pub struct SharedBuffer<T: Copy>(Range<T>);

impl<T: Copy> SharedBuffer<T> {
    /// The bytes that a caller admits for `buffers` destinations of `capacity`
    /// elements: their handles, counts, lengths and elements, and one control.
    /// It is the same on every path.
    ///
    /// # Errors
    /// Refuses checked array or address-space overflow.
    pub fn required_bytes(buffers: usize, capacity: usize) -> Result<usize, StorageError> {
        if buffers == 0 {
            return Ok(0);
        }
        let words = buffers
            .checked_mul(capacity)
            .ok_or(StorageError::SizeOverflow)?;
        let arrays = [
            Layout::array::<Self>(buffers),
            Layout::array::<Slot>(buffers),
            Layout::array::<T>(words),
        ];
        arrays
            .into_iter()
            .try_fold(Layout::new::<Control>().size(), |bytes, layout| {
                bytes
                    .checked_add(layout.map_err(|_| StorageError::SizeOverflow)?.size())
                    .ok_or(StorageError::SizeOverflow)
            })
    }

    /// Construct all destinations through the original admission account.
    /// The enclosing native owner retains this account through final destruction.
    ///
    /// # Errors
    /// Preserves original admission, layout or allocation refusal. Partial
    /// arrays are destroyed before the scope refunds their admitted capacity.
    pub fn new_array_with_memory<S: Admission + ?Sized>(
        buffers: usize,
        capacity: usize,
        zero: T,
        memory: &mut Memory<'_, S>,
    ) -> Result<Vec<Self>, StorageError> {
        Self::required_bytes(buffers, capacity)?;
        if buffers == 0 {
            return Ok(Vec::new());
        }
        let words = buffers
            .checked_mul(capacity)
            .ok_or(StorageError::SizeOverflow)?;
        memory.scope(|memory| {
            let mut handles = Vec::new();
            memory.reserve(&mut handles, buffers)?;
            memory.add_bytes(
                Layout::array::<Slot>(buffers)
                    .map_err(|_| StorageError::SizeOverflow)?
                    .size(),
            )?;
            let elements = Layout::array::<T>(words)
                .map_err(|_| StorageError::SizeOverflow)?
                .size();
            memory.add_bytes(elements)?;
            for _ in 0..buffers {
                let Ok(range) = Range::try_new(capacity, zero) else {
                    drop(handles);
                    let _ = memory.release_bytes(elements);
                    return Err(StorageError::AllocationFailed);
                };
                handles.push(Self(range));
            }
            memory.add_bytes(Layout::new::<Control>().size())?;
            Ok(handles)
        })
    }

    /// This destination's admitted element capacity. It never grows.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.0.capacity()
    }

    /// Borrow this destination for mutation only when no immutable clone exists.
    pub fn get_mut(&mut self) -> Option<SharedBufferMut<'_, T>> {
        self.0
            .exclusive()
            .map(|(words, length)| SharedBufferMut { words, length })
    }

    /// Clone this range without allocating or copying its elements.
    ///
    /// # Errors
    /// Refuses a shared-owner count overflow without changing the source.
    pub fn try_clone(&self) -> Result<Self, SharedCloneError> {
        self.0.try_clone().map(Self)
    }
}

impl<T: Copy> Clone for SharedBuffer<T> {
    #[expect(clippy::expect_used, reason = "the documented panic")]
    fn clone(&self) -> Self {
        self.try_clone()
            .expect("shared buffer reference count overflow")
    }
}

impl<T: Copy> Deref for SharedBuffer<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        &self.0
    }
}

impl<T: Copy + fmt::Debug> fmt::Debug for SharedBuffer<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, formatter)
    }
}

/// Exclusive mutation of one unique bounded destination. Methods never allocate.
pub struct SharedBufferMut<'a, T: Copy> {
    words: &'a mut [T],
    length: &'a mut usize,
}

impl<T: Copy + fmt::Debug> fmt::Debug for SharedBufferMut<'_, T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, formatter)
    }
}

impl<'a, T: Copy> SharedBufferMut<'a, T> {
    /// Consume the guard into its exclusively borrowed initialized range.
    #[must_use]
    pub fn into_slice(self) -> &'a mut [T] {
        &mut self.words[..*self.length]
    }

    /// The original admitted capacity, unchanged by mutation.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.words.len()
    }

    fn set_length(&mut self, length: usize) {
        *self.length = length;
    }

    /// Empty the initialized destination without releasing or reallocating it.
    pub fn clear(&mut self) {
        self.set_length(0);
    }

    /// Append within the original admitted capacity.
    ///
    /// # Panics
    /// Panics if the caller exceeds the admitted destination capacity.
    pub fn push(&mut self, value: T) {
        let length = self.len();
        assert!(length < self.capacity(), "admitted shared buffer capacity");
        self.words[length] = value;
        self.set_length(length + 1);
    }

    /// Remove the last initialized element without allocating.
    pub fn pop(&mut self) -> Option<T> {
        let length = self.len().checked_sub(1)?;
        let value = self[length];
        self.set_length(length);
        Some(value)
    }

    /// Fill or truncate within the original admitted capacity.
    ///
    /// # Panics
    /// Panics if the caller exceeds the admitted destination capacity.
    pub fn resize(&mut self, length: usize, value: T) {
        assert!(length <= self.capacity(), "admitted shared buffer capacity");
        while self.len() < length {
            self.push(value);
        }
        self.set_length(length);
    }
}

impl<T: Copy> Deref for SharedBufferMut<'_, T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        &self.words[..*self.length]
    }
}

impl<T: Copy> DerefMut for SharedBufferMut<'_, T> {
    fn deref_mut(&mut self) -> &mut [T] {
        &mut self.words[..*self.length]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Resident;

    #[test]
    fn packed_destinations_preserve_disjoint_ranges_and_immutable_clones() {
        let mut resident = Resident;
        let mut memory = Memory::new(&mut resident);
        let mut buffers = SharedBuffer::new_array_with_memory(8, 17, 0_u64, &mut memory).unwrap();
        assert_eq!(
            memory.admitted_bytes(),
            SharedBuffer::<u64>::required_bytes(8, 17).unwrap()
        );
        for (index, buffer) in buffers.iter_mut().enumerate() {
            buffer.get_mut().unwrap().resize(17, index as u64);
        }
        let escaped = buffers[3].clone();
        assert!(buffers[3].get_mut().is_none());
        let mut separate = buffers.pop().unwrap();
        separate.get_mut().unwrap().clear();
        separate.get_mut().unwrap().push(123);
        assert_eq!(&*escaped, &[3; 17]);
        assert_eq!(&*separate, &[123]);
        drop(buffers);
        assert_eq!(&*escaped, &[3; 17]);
        assert_eq!(separate.get_mut().unwrap().pop(), Some(123));
        assert!(separate.is_empty());
    }

    #[test]
    fn overflowing_layout_and_refused_birth_leave_the_original_account_empty() {
        struct Refuse;
        impl Admission for Refuse {
            fn resize(&mut self, _: usize) -> Result<(), StorageError> {
                Err(StorageError::AdmissionFailed)
            }
        }
        let mut storage = Refuse;
        let mut memory = Memory::new(&mut storage);
        assert!(matches!(
            SharedBuffer::new_array_with_memory(2, usize::MAX, 0_u64, &mut memory),
            Err(StorageError::SizeOverflow)
        ));
        assert!(matches!(
            SharedBuffer::new_array_with_memory(2, 17, 0_u64, &mut memory),
            Err(StorageError::AdmissionFailed)
        ));
        assert_eq!(memory.admitted_bytes(), 0);
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn independent_ranges_mutate_concurrently_while_a_clone_keeps_the_array_alive() {
        let mut resident = Resident;
        let mut memory = Memory::new(&mut resident);
        let mut buffers = SharedBuffer::new_array_with_memory(4, 32, 0_u64, &mut memory).unwrap();
        for buffer in &mut buffers {
            buffer.get_mut().unwrap().resize(32, 0);
        }
        let original = buffers[0].clone();
        std::thread::scope(|scope| {
            for (index, buffer) in buffers.iter_mut().enumerate().skip(1) {
                scope.spawn(move || {
                    buffer.get_mut().unwrap().fill(index as u64);
                });
            }
            scope.spawn(|| assert_eq!(&*original, &[0; 32]));
        });
        for (index, buffer) in buffers.iter().enumerate() {
            assert!(buffer.iter().all(|word| *word == index as u64));
        }
        drop(original);
        assert!(buffers[0].get_mut().is_some());
    }
}
