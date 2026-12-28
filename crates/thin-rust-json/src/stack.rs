// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use alloc::{collections::TryReserveError, vec::Vec};

// Shallow documents need no heap storage. Only excess frames spill, so
// increasing the caller's depth bound never increases the call stack.
#[derive(Debug)]
pub(super) struct Stack<T, const N: usize> {
    inline: [T; N],
    used: usize,
    spill: Vec<T>,
}

impl<T: Default + Copy, const N: usize> Default for Stack<T, N> {
    fn default() -> Self {
        Self {
            inline: [T::default(); N],
            used: 0,
            spill: Vec::new(),
        }
    }
}

impl<T: Copy, const N: usize> Stack<T, N> {
    pub(super) fn len(&self) -> usize {
        self.used + self.spill.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.used == 0
    }

    pub(super) fn last_mut(&mut self) -> Option<&mut T> {
        if self.spill.is_empty() {
            self.inline[..self.used].last_mut()
        } else {
            self.spill.last_mut()
        }
    }

    pub(super) fn push(&mut self, value: T) -> Result<(), TryReserveError> {
        if self.used < N {
            self.inline[self.used] = value;
            self.used += 1;
        } else {
            self.spill.try_reserve(1)?;
            self.spill.push(value);
        }
        Ok(())
    }

    pub(super) fn pop(&mut self) -> Option<T> {
        if let Some(value) = self.spill.pop() {
            return Some(value);
        }
        self.used = self.used.checked_sub(1)?;
        Some(self.inline[self.used])
    }

    pub(super) fn clear(&mut self) {
        self.used = 0;
        self.spill.clear();
    }

    pub(super) fn heap_bytes(&self) -> usize {
        self.spill.capacity() * size_of::<T>()
    }
}
