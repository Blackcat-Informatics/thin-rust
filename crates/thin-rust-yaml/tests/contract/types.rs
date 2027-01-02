// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The types that a reader of YAML 1.1 or 1.2 gives to plain text.

use thin_rust_regex::Regex;

/// The types that a plain scalar can get, by the expressions of 10.3.2 and of the type
/// pages of YAML 1.1 for bool, float, int, merge, null, timestamp and value. They follow
/// the npm package `yaml`, `yq` and `PyYAML`, run as black boxes, where one of those takes
/// more than the pages. The float page admits two dots, and each of them reads such text
/// as a string.
#[expect(clippy::unwrap_used, reason = "a panic here is a failed test")]
pub(crate) fn resolved() -> Regex {
    let power = "([eE]_*[-+]?_*[0-9][0-9_]*)?";
    let forms = [
        format!(r"([-+]_*)?[0-9][0-9_]*(\.[0-9_]*)?{power}"),
        format!(r"([-+]_*)?\.[0-9_]*[0-9][0-9_]*{power}"),
        r"[-+]?\._*|[-+]?(\._*)?[eE][-+]?[0-9]+".into(),
        r"([-+]_*)?0_*([bB]_*[01][01_]*|[oO]_*[0-7][0-7_]*|[xX]_*[0-9a-fA-F][0-9a-fA-F_]*)".into(),
        r"[-+]?0[bx]_+".into(),
        r"[-+]?[0-9][0-9_]*(:[0-5]?[0-9])+(\.[0-9_]*)?".into(),
        r"y|Y|yes|Yes|YES|n|N|no|No|NO|true|True|TRUE|false|False|FALSE|on|On|ON|off|Off|OFF".into(),
        r"[-+]?\.(inf|Inf|INF)|\.(nan|NaN|NAN)|~|null|Null|NULL|<<|=".into(),
        r"[0-9]{4}-[0-9]{1,2}-[0-9]{1,2}".into(),
        r"[0-9]{4}-[0-9]{1,2}-[0-9]{1,2}([Tt]| +)[0-9]{1,2}:[0-9]{1,2}:[0-9]{1,2}(\.[0-9]*)?( *Z| *[-+][0-9]{1,2}(:[0-9]{2})?)?".into(),
    ];
    Regex::new(&format!("^({})$", forms.join("|"))).unwrap()
}
