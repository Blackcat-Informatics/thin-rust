// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The choice of the backend. This version has the portable form alone.

use crate::{Backend, portable};

/// Declares the key of one mode in every form, and its operation.
macro_rules! keys {
    (
        $(#[$doc:meta])*
        $name:ident = $key:ident, $new:ident, $run:ident;
    ) => {
        $(#[$doc])*
        pub(crate) enum $name {
            Portable(portable::$key),
        }

        impl $name {
            /// The key for the fastest form.
            pub(crate) fn new(key: &[u8; 32]) -> Self {
                Self::Portable(portable::$new(key))
            }

            /// The key for `backend`, if this build and processor can run it.
            pub(crate) fn with_backend(key: &[u8; 32], backend: Backend) -> Option<Self> {
                match backend {
                    Backend::Portable => Some(Self::Portable(portable::$new(key))),
                    _ => None,
                }
            }

            /// Encrypts the buffer, or decrypts it where a tag came with it, and
            /// gives the tag that the message must have.
            pub(crate) fn run(
                &self,
                nonce: &[u8; 12],
                aad: &[u8],
                buffer: &mut [u8],
                received: Option<&[u8; 16]>,
            ) -> [u8; 16] {
                match self {
                    Self::Portable(key) => portable::$run(key, nonce, aad, buffer, received),
                }
            }
        }
    };
}

keys! {
    /// A GCM key.
    Gcm = GcmKey, gcm_new, gcm;
}
keys! {
    /// A GCM-SIV key.
    Siv = SivKey, siv_new, siv;
}
