// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The block structure of a document, and the text of its leaf blocks.
//!
//! [`parse`] gives the nodes in document order, which hold positions in the source, and the link
//! reference definitions by their labels. [`content`] gives the text of a leaf block
//! or a table cell with the way back to the source.

mod containers;
pub(crate) mod content;
pub(crate) mod definitions;
pub(crate) mod labels;
mod leaves;
mod lines;
mod parser;
pub(crate) mod tables;
pub(crate) mod tree;
mod work;

pub(crate) use parser::{Work, parse};
