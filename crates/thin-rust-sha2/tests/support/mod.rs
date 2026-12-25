// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The four hashers as one table, so that a case runs on every width, on
//! every path and in both forms.

use thin_rust_sha2::{Digest, Sha224, Sha256, Sha256Backend, Sha384, Sha512, Sha512Backend};

/// What each path this host runs gives, behind the name of the path.
type ByPath<T> = Vec<(&'static str, T)>;

/// One digest width.
pub(crate) struct Width {
    pub(crate) name: &'static str,
    pub(crate) block_len: usize,
    /// The one-shot function on the selected path.
    pub(crate) digest: fn(&[u8]) -> Vec<u8>,
    /// The name of each path this host runs, with its one-shot digest.
    pub(crate) paths: fn(&[u8]) -> ByPath<Vec<u8>>,
    /// A streaming hasher on each of the same paths.
    pub(crate) hashers: fn() -> ByPath<Box<dyn Digest>>,
}

macro_rules! width {
    ($hasher:ident, $backend:ident) => {
        Width {
            name: stringify!($hasher),
            block_len: $hasher::BLOCK_LEN,
            digest: |data| $hasher::digest(data).to_vec(),
            paths: |data| {
                $backend::all_available()
                    .map(|path| {
                        let digest = $hasher::digest_with_backend(path, data).expect("available");
                        (path.name(), digest.to_vec())
                    })
                    .collect()
            },
            hashers: || {
                $backend::all_available()
                    .map(|path| {
                        let hasher = $hasher::with_backend(path).expect("available");
                        (path.name(), Box::new(hasher) as Box<dyn Digest>)
                    })
                    .collect()
            },
        }
    };
}

pub(crate) const WIDTHS: [Width; 4] = [
    width!(Sha224, Sha256Backend),
    width!(Sha256, Sha256Backend),
    width!(Sha384, Sha512Backend),
    width!(Sha512, Sha512Backend),
];

/// The digest of what `hasher` has absorbed. The hasher starts anew.
pub(crate) fn finish(hasher: &mut dyn Digest) -> Vec<u8> {
    let mut out = vec![0; hasher.output_len()];
    assert_eq!(hasher.finalize_reset(&mut out), out.len());
    out
}
