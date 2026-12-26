// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Storage for message bytes, and for words made from them, that is
//! overwritten when it is no longer used.

use core::fmt;
use core::hint::black_box;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{Ordering, compiler_fence};

/// An array that is overwritten with `T::default()`, which is zero for an
/// integer, on drop. It reads and writes as the array `[T; N]`.
///
/// The code is written to keep the stores: the array goes through
/// [`black_box`] and a compiler fence follows. `black_box` is best effort and
/// does not bind the compiler. Copies that the compiler makes in registers or
/// on the stack are out of reach, among them the copy that a move of the value
/// can leave behind. A clone is a second array with the same rule. No method
/// allocates or panics.
pub struct SecretArray<T: Copy + Default, const N: usize> {
    values: [T; N],
    #[cfg(test)]
    on_drop: Option<fn(&[T; N])>,
}

/// An array of bytes that is overwritten with zeros on drop.
pub type SecretBytes<const N: usize> = SecretArray<u8, N>;

impl<T: Copy + Default, const N: usize> SecretArray<T, N> {
    /// Takes `values` into guarded storage. The caller's own copy of them is
    /// not overwritten.
    #[must_use]
    pub const fn from_array(values: [T; N]) -> Self {
        Self {
            values,
            #[cfg(test)]
            on_drop: None,
        }
    }

    /// Overwrites every element with `T::default()`.
    pub fn clear(&mut self) {
        self.values.fill(T::default());
        black_box(&mut self.values);
        compiler_fence(Ordering::SeqCst);
    }
}

impl<const N: usize> SecretArray<u8, N> {
    /// An array of zeros.
    #[must_use]
    pub const fn new() -> Self {
        Self::from_array([0; N])
    }
}

impl<T: Copy + Default, const N: usize> Default for SecretArray<T, N> {
    fn default() -> Self {
        Self::from_array([T::default(); N])
    }
}

/// Shows no element.
impl<T: Copy + Default, const N: usize> fmt::Debug for SecretArray<T, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretArray { .. }")
    }
}

impl<T: Copy + Default, const N: usize> Clone for SecretArray<T, N> {
    fn clone(&self) -> Self {
        Self {
            values: self.values,
            #[cfg(test)]
            on_drop: self.on_drop,
        }
    }
}

impl<T: Copy + Default, const N: usize> Deref for SecretArray<T, N> {
    type Target = [T; N];

    fn deref(&self) -> &Self::Target {
        &self.values
    }
}

impl<T: Copy + Default, const N: usize> DerefMut for SecretArray<T, N> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.values
    }
}

impl<T: Copy + Default, const N: usize> Drop for SecretArray<T, N> {
    fn drop(&mut self) {
        self.clear();
        #[cfg(test)]
        if let Some(observe) = self.on_drop {
            observe(&self.values);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SecretArray;
    use core::cell::Cell;

    std::thread_local!(static CLEARED: Cell<u32> = const { Cell::new(0) });

    /// Clears an array and drops it and its clone. The observer sees each
    /// storage after the overwrite and before it goes.
    fn zero_when_they_go<T, const N: usize>(element: T)
    where
        T: Copy + Default + PartialEq + core::fmt::Debug,
    {
        let before = CLEARED.get();
        let mut first = SecretArray::from_array([element; N]);
        first.on_drop = Some(|values| {
            assert_eq!(values, &[T::default(); N]);
            CLEARED.set(CLEARED.get() + 1);
        });
        let second = first.clone();
        first.clear();
        assert_eq!(*first, [T::default(); N]);
        assert_eq!(*second, [element; N]);
        drop(first);
        drop(second);
        assert_eq!(CLEARED.get(), before + 2);
    }

    #[test]
    fn an_array_and_its_clone_are_zero_when_they_go() {
        zero_when_they_go::<u8, 168>(0xa5);
        zero_when_they_go::<u64, 35>(0xa5a5_a5a5_a5a5_a5a5);
    }
}
