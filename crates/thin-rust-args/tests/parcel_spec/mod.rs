// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The acceptance command of the argument contract.

use thin_rust_args::{Arg, Kind, Meta, Spec, ValueChoice, Variant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Fast,
    Small,
}

impl ValueChoice for Mode {
    const NAMES: &'static [&'static str] = &["fast", "small"];

    fn from_choice(raw: &str) -> Option<Self> {
        match raw {
            "fast" => Some(Self::Fast),
            "small" => Some(Self::Small),
            _ => None,
        }
    }
}

pub(crate) const META: Meta = Meta {
    name: "parcel",
    version: "1.0.0",
    about: "",
};

/// `parcel pack [-q|--quiet] [--tag TEXT]... [--mode MODE] [PATH]...`
pub(crate) fn spec() -> Spec {
    let pack = Spec {
        args: vec![
            Arg::new("quiet", Kind::Switch, "", "")
                .long("quiet")
                .short('q'),
            Arg::new("tag", Kind::Multiple, "TEXT", "").long("tag"),
            Arg::new("mode", Kind::Value, "MODE", "")
                .long("mode")
                .choice::<Mode>(),
            Arg::new("path", Kind::Positional, "PATH", "")
                .binary()
                .many(),
        ],
        groups: Vec::new(),
        subcommands: None,
    };
    Spec {
        args: Vec::new(),
        groups: Vec::new(),
        subcommands: Some(vec![Variant {
            name: "pack",
            summary: "",
            details: "",
            spec: pack,
        }]),
    }
}
