// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Bounded shared destinations that are admitted together.

use alloc::vec::Vec;
use core::alloc::Layout;
use core::fmt;
use core::ops::{Deref, DerefMut};

use super::SharedCloneError;
use crate::base::Lent;
use crate::form::Range;
use crate::{Admission, Memory, StorageError};

/// The head of an array: the count of its living destinations, how many there are,
/// and their capacity.
pub(crate) type Head = [usize; 3];

/// The head of one destination: the count of its handles and the address of its array.
pub(crate) type Slot = [usize; 2];

/// The one block of a whole array, the offset of its first destination and the
/// distance from one to the next. The words of a destination follow its [`Slot`].
///
/// A caller admits this layout on every path, and the native kernel requests it.
pub(crate) fn block_layout<T>(
    buffers: usize,
    capacity: usize,
) -> Result<(Layout, usize, usize), StorageError> {
    let block = || {
        let words = Layout::array::<T>(capacity).ok()?;
        let (one, _) = Layout::new::<Slot>().extend(words).ok()?;
        let one = one.pad_to_align();
        let all = one.size().checked_mul(buffers)?;
        let all = Layout::from_size_align(all, one.align()).ok()?;
        let (block, first) = Layout::new::<Head>().extend(all).ok()?;
        Some((block.pad_to_align(), first, one.size()))
    };
    block().ok_or(StorageError::SizeOverflow)
}

/// One bounded destination of an array that is admitted as a whole. On the native
/// kernel the array is one block, which lives as long as any handle to any of its
/// destinations. Immutable clones do not allocate. Its elements stay initialized for its lifetime, and
/// mutation is possible only through the sole handle to this destination.
pub struct SharedBuffer<T: Copy>(Range<T>);

impl<T: Copy> SharedBuffer<T> {
    /// The bytes that a caller admits for `buffers` destinations of `capacity`
    /// elements: their handles, and one block with a head of three words and, for each
    /// destination, two words and its elements, padded to the alignment of both.
    /// It is the same on every path, and the native kernel requests exactly this.
    ///
    /// # Errors
    /// Refuses checked array or address-space overflow.
    pub fn required_bytes(buffers: usize, capacity: usize) -> Result<usize, StorageError> {
        if buffers == 0 {
            return Ok(0);
        }
        Layout::array::<Self>(buffers)
            .map_err(|_| StorageError::SizeOverflow)?
            .size()
            .checked_add(block_layout::<T>(buffers, capacity)?.0.size())
            .ok_or(StorageError::SizeOverflow)
    }

    /// Construct all destinations through the original admission account.
    /// The enclosing native owner retains this account through final destruction.
    /// Every byte is admitted before the destinations are allocated.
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
        let (block, ..) = block_layout::<T>(buffers, capacity)?;
        memory.scope(|memory| {
            let mut handles = Vec::new();
            memory.reserve(&mut handles, buffers)?;
            memory.add_bytes(block.size())?;
            Range::try_each(buffers, capacity, zero, |range| handles.push(Self(range)))
                .map_err(|_| StorageError::AllocationFailed)?;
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
        self.0.exclusive().map(SharedBufferMut)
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
pub struct SharedBufferMut<'a, T: Copy>(Lent<'a, T>);

impl<T: Copy + fmt::Debug> fmt::Debug for SharedBufferMut<'_, T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, formatter)
    }
}

impl<'a, T: Copy> SharedBufferMut<'a, T> {
    /// Consume the guard into its exclusively borrowed initialized range.
    #[must_use]
    pub fn into_slice(self) -> &'a mut [T] {
        self.0.into_used()
    }

    /// The original admitted capacity, unchanged by mutation.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.0.capacity()
    }

    /// Empty the initialized destination without releasing or reallocating it.
    pub fn clear(&mut self) {
        self.0.set_length(0);
    }

    /// Append within the original admitted capacity.
    ///
    /// # Panics
    /// Panics if the caller exceeds the admitted destination capacity.
    pub fn push(&mut self, value: T) {
        let length = self.len();
        assert!(length < self.capacity(), "admitted shared buffer capacity");
        self.0.words()[length] = value;
        self.0.set_length(length + 1);
    }

    /// Remove the last initialized element without allocating.
    pub fn pop(&mut self) -> Option<T> {
        let length = self.len().checked_sub(1)?;
        let value = self[length];
        self.0.set_length(length);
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
        self.0.set_length(length);
    }
}

impl<T: Copy> Deref for SharedBufferMut<'_, T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        self.0.used()
    }
}

impl<T: Copy> DerefMut for SharedBufferMut<'_, T> {
    fn deref_mut(&mut self) -> &mut [T] {
        let length = self.len();
        &mut self.0.words()[..length]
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
