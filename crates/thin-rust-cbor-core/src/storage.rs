// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Storage policies for the shared wire engine.
use crate::Kind;
use core::{
    fmt::Debug,
    ops::{Deref, DerefMut},
};

/// Internal operations for a fallible contiguous store. Reserve before growing.
#[doc(hidden)]
pub trait Buffer<T: Copy>: DerefMut<Target = [T]> + Debug {
    fn try_reserve(&mut self, additional: usize) -> Result<(), Kind>;
    fn capacity(&self) -> usize;
    fn truncate(&mut self, len: usize);
    fn resize(&mut self, len: usize, value: T);
    fn extend_from_slice(&mut self, values: &[T]);
    fn push(&mut self, value: T) {
        self.extend_from_slice(core::slice::from_ref(&value));
    }
    fn pop(&mut self) -> Option<T> {
        let value = *self.last()?;
        self.truncate(self.len() - 1);
        Some(value)
    }
    fn clear(&mut self) {
        self.truncate(0);
    }
    fn limit(&self) -> usize {
        usize::MAX
    }
    fn heap_bytes(&self) -> usize {
        0
    }
}

/// Select the working storage and destination of a reader or writer.
/// Use [`Fixed`] for caller-sized arrays.
pub trait Storage: Default + Debug + 'static {
    /// Nesting frames, open maps and canonical containers.
    type Frames<T: Copy + Default + Debug, const N: usize>: Buffer<T> + Default;
    /// Live keys, pairs and sort records.
    type Keys<T: Copy + Default + Debug, const N: usize>: Buffer<T> + Default;
    /// Hash table slots.
    type Slots: Buffer<u64> + Default;
    /// Normalized keys and temporary sort space.
    type Bytes: Buffer<u8> + Default;
    /// Destination accepted by the writer.
    type Destination: ?Sized;
    /// View of the destination with its current length.
    type Output<'a>: Buffer<u8>;
    /// Open a destination for a new item.
    fn output(out: &mut Self::Destination) -> Self::Output<'_>;
}

/// Fixed storage with room per stack for D levels, K live keys, B scratch bytes
/// per byte store and H hash slots. A map in disorder with more than nine keys
/// can require the next power of two above twice the key count in slots.
/// Short scratch returns [`Kind::Workspace`]. Output starts at slice offset zero.
#[derive(Debug, Default)]
pub struct Fixed<const D: usize = 8, const K: usize = 8, const B: usize = 128, const H: usize = 0>;

impl<const D: usize, const K: usize, const B: usize, const H: usize> Storage for Fixed<D, K, B, H> {
    type Frames<T: Copy + Default + Debug, const N: usize> = Slots<T, [T; D]>;
    type Keys<T: Copy + Default + Debug, const N: usize> = Slots<T, [T; K]>;
    type Bytes = Slots<u8, [u8; B]>;
    type Slots = Slots<u64, [u64; H]>;
    type Destination = [u8];
    type Output<'a> = Slots<u8, &'a mut [u8]>;
    fn output(out: &mut [u8]) -> Self::Output<'_> {
        Slots::new(out, Kind::Output)
    }
}

/// A contiguous prefix of fixed storage.
#[doc(hidden)]
#[derive(Debug)]
pub struct Slots<T, A> {
    storage: A,
    len: usize,
    error: Kind,
    element: core::marker::PhantomData<T>,
}
impl<T, A> Slots<T, A> {
    fn new(storage: A, error: Kind) -> Self {
        Self {
            storage,
            len: 0,
            error,
            element: core::marker::PhantomData,
        }
    }
}
impl<T: Copy + Default, const N: usize> Default for Slots<T, [T; N]> {
    fn default() -> Self {
        Self::new([T::default(); N], Kind::Workspace)
    }
}
impl<T, A: AsRef<[T]>> Deref for Slots<T, A> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        &self.storage.as_ref()[..self.len]
    }
}
impl<T, A: AsRef<[T]> + AsMut<[T]>> DerefMut for Slots<T, A> {
    fn deref_mut(&mut self) -> &mut [T] {
        &mut self.storage.as_mut()[..self.len]
    }
}
impl<T: Copy + Debug, A: AsRef<[T]> + AsMut<[T]> + Debug> Buffer<T> for Slots<T, A> {
    fn limit(&self) -> usize {
        self.capacity()
    }
    fn try_reserve(&mut self, additional: usize) -> Result<(), Kind> {
        if additional > self.capacity() - self.len {
            Err(self.error)
        } else {
            Ok(())
        }
    }
    fn capacity(&self) -> usize {
        self.storage.as_ref().len()
    }
    fn truncate(&mut self, len: usize) {
        self.len = self.len.min(len);
    }
    fn resize(&mut self, len: usize, value: T) {
        if len > self.len {
            self.storage.as_mut()[self.len..len].fill(value);
        }
        self.len = len;
    }
    fn extend_from_slice(&mut self, values: &[T]) {
        let end = self.len + values.len();
        self.storage.as_mut()[self.len..end].copy_from_slice(values);
        self.len = end;
    }
}

#[cfg(test)]
mod tests {
    use crate::{Decoder, Encoder, Event, Fixed, Kind, Options, Profile};
    #[test]
    fn promoting_a_disordered_prefix_requires_key_and_table_slots() {
        let map = [
            0xaa, 0, 0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0, 7, 0, 9, 0, 8, 0,
        ];
        let options = Options::default();
        assert!(
            Decoder::<Fixed<1, 10, 0, 32>>::default()
                .validate(&map, options)
                .is_ok()
        );
        assert_eq!(
            Decoder::<Fixed<1, 9, 0, 32>>::default()
                .validate(&map, options)
                .expect_err("short key store")
                .kind,
            Kind::Workspace
        );
        assert_eq!(
            Decoder::<Fixed<1, 10, 0, 31>>::default()
                .validate(&map, options)
                .expect_err("short table")
                .kind,
            Kind::Workspace
        );
    }

    #[test]
    fn normalization_and_reordering_each_respect_their_byte_store() {
        let map = [0xa1, 24, 0, 0];
        let options = Options::default();
        assert!(
            Decoder::<Fixed<1, 1, 1>>::default()
                .validate(&map, options)
                .is_ok()
        );
        assert_eq!(
            Decoder::<Fixed<1, 1, 0>>::default()
                .validate(&map, options)
                .expect_err("no normalized bytes")
                .kind,
            Kind::Workspace
        );
        let events = [
            Event::BeginMap(Some(2)),
            Event::Unsigned(1),
            Event::Null,
            Event::Unsigned(0),
            Event::Null,
            Event::End,
        ];
        let mut out = [0; 5];
        let strict = Options {
            profile: Profile::Deterministic,
            ..options
        };
        assert_eq!(
            Encoder::<Fixed<1, 2, 3>>::default()
                .encode_into(&events, strict, &mut out)
                .expect_err("short sort space")
                .kind,
            Kind::Workspace
        );
        assert_eq!(
            Encoder::<Fixed<1, 2, 4>>::default().encode_into(&events, strict, &mut out),
            Ok(5)
        );
        assert_eq!(out, [0xa2, 0, 0xf6, 1, 0xf6]);
    }
}
