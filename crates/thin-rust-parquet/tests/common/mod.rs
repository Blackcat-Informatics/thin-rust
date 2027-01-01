// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Limits that no fixture reaches.

use thin_rust_parquet::Limits;

pub(crate) const WIDE: Limits = Limits {
    input_bytes: 1 << 20,
    decoded_bytes: 1 << 20,
    memory_bytes: 1 << 20,
    depth: 16,
    fields: 256,
    rows: 1 << 16,
    cells: 1 << 16,
    text_bytes: 1 << 16,
    work: 1 << 20,
};
