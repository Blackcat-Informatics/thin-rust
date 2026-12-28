// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Compare two stores that took the same rows in another order, find the one
//! that lost a row, and observe the refusal of a removal from an empty set.

#![forbid(unsafe_code)]

use thin_rust_frame::Domain;
use thin_rust_multiset::{Multiset256, MultisetError, sorted_preimage_with};

const ROWS: Domain = Domain::new(b"example/rows/v1");

/// Stands for the digest of a row, which a caller takes from a hash function.
fn member(row: u8) -> [u8; 32] {
    let mut bytes = [row; 32];
    bytes[31] = 0xff;
    bytes
}

fn store(rows: &[u8]) -> Result<Multiset256, MultisetError> {
    let mut set = Multiset256::default();
    for &row in rows {
        set.insert(member(row))?;
    }
    Ok(set)
}

/// The preimage of the identity of up to four rows, and its length.
fn identity(rows: &mut [u8]) -> ([u8; 192], usize) {
    rows.sort_unstable();
    let (mut bytes, mut end) = ([0; 192], 0);
    let members = rows.iter().map(|&row| member(row));
    sorted_preimage_with(ROWS, members, &mut |part| {
        bytes[end..end + part.len()].copy_from_slice(part);
        end += part.len();
    });
    (bytes, end)
}

fn main() -> Result<(), MultisetError> {
    let mut left = Multiset256::default();
    let members = [3, 1, 2, 1].map(member);
    left.insert_slice(&members)?;
    assert_eq!(
        thin_rust_multiset::try_sorted_slice_with(ROWS, &members, |_| Ok::<_, ()>(())),
        Err(thin_rust_multiset::SortedError::Descending { index: 1 }),
    );
    let mut count = 0;
    let result =
        thin_rust_multiset::try_sorted_preimage_with(ROWS, &[1, 1, 2, 3].map(member), |part| {
            count += part.len();
            Ok::<_, ()>(())
        });
    assert!(result.is_ok());
    assert_eq!(count, 8 + ROWS.len() + 4 * 32 + 16);
    assert_eq!(
        thin_rust_multiset::sorted_preimage_len(ROWS, usize::MAX),
        None
    );
    let mut room = 8_usize;
    let refused = left.try_accounting_preimage_with(ROWS, |part| {
        room = room.checked_sub(part.len()).ok_or("full")?;
        Ok(())
    });
    assert_eq!(refused, Err("full"));
    let mut right = store(&[1, 1, 2, 3])?;
    assert_eq!(left, right);
    assert_eq!(identity(&mut [3, 1, 2, 1]), identity(&mut [1, 1, 2, 3]));

    // One of two equal rows is lost.
    right.remove(member(1))?;
    assert_ne!(left, right);
    let mut lost = left;
    lost.subtract(right)?;
    assert_eq!(lost, store(&[1])?);

    assert_eq!(
        Multiset256::default().remove(member(1)),
        Err(MultisetError::Underflow {
            before: 0,
            removed: 1
        })
    );
    Ok(())
}
