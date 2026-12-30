// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use alloc::vec::Vec;
use core::{
    borrow::{Borrow, BorrowMut},
    fmt::Debug,
    marker::PhantomData,
    ops::{Deref, DerefMut},
};
use thin_rust_cbor_core::{
    Kind, Storage,
    storage::{Buffer, Slots},
};

/// Use inline storage for shallow items and fallible heap storage for larger ones.
#[derive(Default, Debug)]
pub struct Grow;

impl Storage for Grow {
    type Frames<T: Copy + Default + Debug, const N: usize> = List<T, N>;
    type Keys<T: Copy + Default + Debug, const N: usize> = List<T, N>;
    type Bytes = Vector<u8, Vec<u8>>;
    type Slots = Vector<u64, Vec<u64>>;
    type Destination = Vec<u8>;
    type Output<'a> = Vector<u8, &'a mut Vec<u8>>;
    fn output(out: &mut Vec<u8>) -> Self::Output<'_> {
        Vector(out, PhantomData)
    }
}

/// Byte stores, table slots and the destination have no inline variant.
#[derive(Debug, Default)]
pub struct Vector<T, V>(V, PhantomData<T>);
impl<T, V: Borrow<Vec<T>>> Deref for Vector<T, V> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        self.0.borrow()
    }
}
impl<T, V: BorrowMut<Vec<T>>> DerefMut for Vector<T, V> {
    fn deref_mut(&mut self) -> &mut [T] {
        self.0.borrow_mut()
    }
}
impl<T: Copy + Debug, V: BorrowMut<Vec<T>> + Debug> Buffer<T> for Vector<T, V> {
    fn try_reserve(&mut self, n: usize) -> Result<(), Kind> {
        self.0
            .borrow_mut()
            .try_reserve(n)
            .map_err(|_failure| Kind::Allocation)
    }
    fn capacity(&self) -> usize {
        self.0.borrow().capacity()
    }
    fn truncate(&mut self, len: usize) {
        self.0.borrow_mut().truncate(len);
    }
    fn resize(&mut self, len: usize, value: T) {
        self.0.borrow_mut().resize(len, value);
    }
    fn extend_from_slice(&mut self, values: &[T]) {
        self.0.borrow_mut().extend_from_slice(values);
    }
    fn heap_bytes(&self) -> usize {
        self.capacity() * size_of::<T>()
    }
}

/// Once the inline buffer fills, retain the spill allocation across resets.
#[derive(Debug)]
pub enum List<T, const N: usize> {
    Inline(Slots<T, [T; N]>),
    Heap(Vec<T>),
}
impl<T: Default + Copy, const N: usize> Default for List<T, N> {
    fn default() -> Self {
        if N == 0 {
            Self::Heap(Vec::new())
        } else {
            Self::Inline(Slots::default())
        }
    }
}
impl<T, const N: usize> Deref for List<T, N> {
    type Target = [T];
    /// Borrow the live prefix from the active inline or heap store.
    fn deref(&self) -> &[T] {
        match self {
            Self::Inline(a) => a,
            Self::Heap(v) => v,
        }
    }
}
impl<T, const N: usize> DerefMut for List<T, N> {
    /// Borrow the same prefix exclusively without changing its length.
    fn deref_mut(&mut self) -> &mut [T] {
        match self {
            Self::Inline(a) => a,
            Self::Heap(v) => v,
        }
    }
}
impl<T: Copy + Debug, const N: usize> Buffer<T> for List<T, N> {
    fn try_reserve(&mut self, n: usize) -> Result<(), Kind> {
        match self {
            Self::Inline(a) if n <= N - a.len() => Ok(()),
            Self::Inline(a) => {
                let mut v = Vec::new();
                v.try_reserve(a.len().saturating_add(n))
                    .map_err(|_failure| Kind::Allocation)?;
                v.extend_from_slice(a);
                *self = Self::Heap(v);
                Ok(())
            }
            Self::Heap(v) => v.try_reserve(n).map_err(|_failure| Kind::Allocation),
        }
    }
    fn capacity(&self) -> usize {
        match self {
            Self::Inline(_) => N,
            Self::Heap(v) => v.capacity(),
        }
    }
    fn heap_bytes(&self) -> usize {
        match self {
            Self::Inline(_) => 0,
            Self::Heap(v) => v.capacity() * size_of::<T>(),
        }
    }
    fn truncate(&mut self, len: usize) {
        match self {
            Self::Inline(a) => a.truncate(len),
            Self::Heap(v) => v.truncate(len),
        }
    }
    fn resize(&mut self, len: usize, value: T) {
        match self {
            Self::Inline(a) => a.resize(len, value),
            Self::Heap(v) => v.resize(len, value),
        }
    }
    fn extend_from_slice(&mut self, values: &[T]) {
        match self {
            Self::Inline(a) => a.extend_from_slice(values),
            Self::Heap(v) => v.extend_from_slice(values),
        }
    }
}
