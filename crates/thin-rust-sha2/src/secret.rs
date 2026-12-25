// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Storage for message bytes that is overwritten when it is no longer used.

use core::hint::black_box;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{Ordering, compiler_fence};

/// An array of message bytes that is overwritten with zeros on drop.
///
/// The stores are observed and fenced, so the compiler keeps them. Copies
/// that the compiler makes in registers or on the stack are out of reach. A
/// clone is a second array with the same rule.
pub(crate) struct SecretBytes<const N: usize> {
    bytes: [u8; N],
    #[cfg(test)]
    on_drop: Option<fn(&[u8; N])>,
}

impl<const N: usize> SecretBytes<N> {
    pub(crate) const fn new() -> Self {
        Self {
            bytes: [0; N],
            #[cfg(test)]
            on_drop: None,
        }
    }

    /// Overwrites every byte.
    pub(crate) fn clear(&mut self) {
        self.bytes.fill(0);
        black_box(&mut self.bytes);
        compiler_fence(Ordering::SeqCst);
    }
}

impl<const N: usize> Clone for SecretBytes<N> {
    fn clone(&self) -> Self {
        Self {
            bytes: self.bytes,
            #[cfg(test)]
            on_drop: self.on_drop,
        }
    }
}

impl<const N: usize> Deref for SecretBytes<N> {
    type Target = [u8; N];

    fn deref(&self) -> &Self::Target {
        &self.bytes
    }
}

impl<const N: usize> DerefMut for SecretBytes<N> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.bytes
    }
}

impl<const N: usize> Drop for SecretBytes<N> {
    fn drop(&mut self) {
        self.clear();
        #[cfg(test)]
        if let Some(observe) = self.on_drop {
            observe(&self.bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SecretBytes;
    use core::cell::Cell;

    std::thread_local!(static CLEARED: Cell<u32> = const { Cell::new(0) });

    /// The observer sees the storage after the overwrite and before it goes.
    #[test]
    fn an_array_and_its_clone_are_zero_when_they_go() {
        let mut first = SecretBytes::<168>::new();
        first.fill(0xa5);
        first.on_drop = Some(|bytes| {
            assert_eq!(bytes, &[0; 168]);
            CLEARED.set(CLEARED.get() + 1);
        });
        let second = first.clone();
        first.clear();
        assert_eq!(*first, [0; 168]);
        assert_eq!(*second, [0xa5; 168]);
        drop(first);
        drop(second);
        assert_eq!(CLEARED.get(), 2);
    }
}
