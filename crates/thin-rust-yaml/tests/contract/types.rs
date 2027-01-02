// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The types that a reader of YAML 1.1 or 1.2 gives to plain text.

use thin_rust_regex::Regex;

/// The types that a plain scalar can get, by the expressions of 10.3.2 and of the type
/// pages of YAML 1.1 for bool, float, int, merge, null, timestamp and value. One is wider
/// than its page: the parts of a date and a time may have any count of digits, and white
/// space may stand before the sign of a time zone.
#[expect(clippy::unwrap_used, reason = "a panic here is a failed test")]
pub(crate) fn resolved() -> Regex {
    let forms = [
        r"[-+]?[0-9]+|0o[0-7]+|0x[0-9a-fA-F]+",
        r"[-+]?(\.[0-9]+|[0-9]+(\.[0-9]*)?)([eE][-+]?[0-9]+)?",
        r"y|Y|yes|Yes|YES|n|N|no|No|NO|true|True|TRUE|false|False|FALSE|on|On|ON|off|Off|OFF",
        r"[-+]?0b[0-1_]+|[-+]?0[0-7_]+|[-+]?(0|[1-9][0-9_]*)|[-+]?0x[0-9a-fA-F_]+",
        r"[-+]?[1-9][0-9_]*(:[0-5]?[0-9])+",
        r"[-+]?([0-9][0-9_]*)?\.[0-9.]*([eE][-+][0-9]+)?",
        r"[-+]?[0-9][0-9_]*(:[0-5]?[0-9])+\.[0-9_]*",
        r"[-+]?\.(inf|Inf|INF)|\.(nan|NaN|NAN)|~|null|Null|NULL|<<|=",
        r"[0-9]+-[0-9]+-[0-9]+",
        r"[0-9]+-[0-9]+-[0-9]+([Tt]|[ \t]+)[0-9]+:[0-9]+:[0-9]+(\.[0-9]*)?(([ \t]*)Z|[ \t]*[-+][0-9]+(:[0-9]+)?)?",
    ];
    Regex::new(&format!("^({})$", forms.join("|"))).unwrap()
}
