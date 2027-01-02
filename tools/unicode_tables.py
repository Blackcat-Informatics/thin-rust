# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

"""Generate the Unicode tables of the crates from the tracked data files.

Without an option, fail unless each tracked table equals the output. With
--write, replace the tracked tables. The inventory of the crate names each data
file with its digest, and a changed file stops the run. File formats follow
UAX 44.

Each data file is the one that unicode.org serves for this release, below
https://www.unicode.org/Public/16.0.0/ucd/. thin-rust-regex takes its tables from all
of them, and thin-rust-markdown takes the full case folds from CaseFolding.txt, the
rows with status C or F.
"""

import argparse
import hashlib
import json
import subprocess
from pathlib import Path

from provenance import TABLES, require

VERSION = (16, 0, 0)
RELEASE = ".".join(map(str, VERSION))
FOLDER = f"tools/unicode/{RELEASE}"
INVENTORY = "provenance/thin-rust-regex.json"
CRATE = Path("crates/thin-rust-regex/src")
MARKDOWN = "provenance/thin-rust-markdown.json"
FOLDS = Path("crates/thin-rust-markdown/src/folds.rs")

LAST = 0x10FFFF
SURROGATES = (0xD800, 0xDFFF)


class Data:
    """The data files of one release, each read after its digest agrees."""

    def __init__(self, root, inventory=INVENTORY):
        self.root = root
        self.inventory = inventory
        record = json.loads((root / inventory).read_text(encoding="utf-8"))
        self.digests = record["data"]

    def text(self, name):
        path = f"{FOLDER}/{name}"
        require(path in self.digests, f"{self.inventory}: data names no {path}")
        data = (self.root / path).read_bytes()
        require(
            hashlib.sha256(data).hexdigest() == self.digests[path],
            f"{path}: differs from the digest in {self.inventory}",
        )
        return data.decode("utf-8")

    def rows(self, name):
        """Give the fields of each data line, without comments."""
        return rows(self.text(name))


def rows(text):
    found = []
    for line in text.splitlines():
        line = line.partition("#")[0]
        if line.strip():
            found.append([field.strip() for field in line.split(";")])
    return found


def span(field):
    """Read `XXXX` or `XXXX..YYYY` as an inclusive range."""
    low, _, high = field.partition("..")
    return int(low, 16), int(high or low, 16)


def merge(spans):
    """Sort spans and join those that overlap or touch."""
    result = []
    for low, high in sorted(spans):
        if result and low <= result[-1][1] + 1:
            result[-1] = (result[-1][0], max(result[-1][1], high))
        else:
            result.append((low, high))
    return result


def subtract(spans, cuts):
    """Take the merged cuts out of the merged spans."""
    result = []
    for low, high in spans:
        for left, right in cuts:
            if right < low:
                continue
            if left > high:
                break
            if left > low:
                result.append((low, left - 1))
            low = right + 1
        if low <= high:
            result.append((low, high))
    return result


def complement(spans):
    return subtract([(0, LAST)], merge(spans))


def categories(text):
    """Give the spans of each general category and of each group of them.

    `Cn` holds what no line assigns. `Cs` stays in no set, because a surrogate
    is no scalar.
    """
    found = {}
    first = None
    for row in rows(text):
        point, name, category = int(row[0], 16), row[1], row[2]
        if name.endswith(", First>"):
            first = (point, category)
            continue
        low = point
        if name.endswith(", Last>"):
            require(
                first is not None and first[1] == category,
                f"UnicodeData.txt: a range ends at {point:04X} without its start",
            )
            low = first[0]
            first = None
        require(first is None, f"UnicodeData.txt: a range is open at {point:04X}")
        found.setdefault(category, []).append((low, point))
    require(first is None, "UnicodeData.txt: the last range is open")
    found["Cn"] = complement(s for spans in found.values() for s in spans)
    for group in "LMNPZSC":
        found[group] = [s for name, spans in found.items() if name[0] == group for s in spans]
    del found["Cs"]
    found = {name: merge(spans) for name, spans in found.items()}
    found["C"] = subtract(found["C"], [SURROGATES])
    return found


def key(name):
    """Spell a name for loose matching: no case, space, underscore or hyphen."""
    return "".join(c for c in name if c not in "_- ").lower()


def name_alias(table, alias, name):
    """Add one alias and refuse a second meaning for it."""
    require(
        table.setdefault(alias, name) == name,
        f"alias {alias} names both {table[alias]} and {name}",
    )


def value_aliases(values, prop, field):
    """Map every alias of the values of a property to one of its fields."""
    table = {}
    for row in values:
        if row[0] == prop:
            for alias in row[1:]:
                name_alias(table, alias, row[field])
    require(table, f"PropertyValueAliases.txt: no value of {prop}")
    return table


def scripts(data, names, properties):
    """Add each script and its extensions.

    A listed extension replaces the script of its range. Every other point
    keeps its script.
    """
    primary = {}
    for points, name in data.rows("Scripts.txt"):
        primary.setdefault(name, []).append(span(points))
    primary["Unknown"] = complement(s for spans in primary.values() for s in spans)
    extensions = [
        (span(points), {names[alias] for alias in listed.split()})
        for points, listed in data.rows("ScriptExtensions.txt")
    ]
    replaced = merge(points for points, _ in extensions)
    for name in set(names.values()):
        spans = merge(primary.get(name, []))
        properties[f"Script={name}"] = spans
        properties[f"Script_Extensions={name}"] = subtract(spans, replaced) + [
            points for points, listed in extensions if name in listed
        ]


def enumerated(data, values, properties, aliases):
    """Add the age and the three break properties with the names of their values."""
    for domain, file in (
        ("age", "DerivedAge.txt"),
        ("GCB", "GraphemeBreakProperty.txt"),
        ("SB", "SentenceBreakProperty.txt"),
        ("WB", "WordBreakProperty.txt"),
    ):
        sets = {}
        for row in data.rows(file):
            sets.setdefault(row[1], []).append(span(row[0]))
        if domain == "age":
            # UTS 18: an age holds the characters of every earlier release.
            earlier = []
            for version in sorted(sets, key=lambda v: tuple(map(int, v.split(".")))):
                earlier = merge(earlier + sets[version])
                sets[version] = earlier
        else:
            # A break property gives Other to every point that it does not list.
            require("Other" not in sets, f"{file}: lists the value Other")
            sets["Other"] = complement(s for spans in sets.values() for s in spans)
        field = 1 if domain == "age" else 2
        for alias, name in value_aliases(values, domain, field).items():
            if name in sets:
                name_alias(aliases, f"{key(domain)}={key(alias)}", f"{domain}={name}")
        for name, spans in sets.items():
            properties[f"{domain}={name}"] = spans


def resolve(data, kinds):
    """Give the properties beside the categories, and every alias."""
    values = data.rows("PropertyValueAliases.txt")
    names = value_aliases(values, "sc", 2)
    properties, aliases = {}, {}
    scripts(data, names, properties)
    enumerated(data, values, properties, aliases)
    for alias, name in names.items():
        name_alias(aliases, f"sc={key(alias)}", f"Script={name}")
        name_alias(aliases, f"scx={key(alias)}", f"Script_Extensions={name}")
    for alias, name in value_aliases(values, "gc", 1).items():
        name_alias(aliases, f"gc={key(alias)}", name)
    for file in ("DerivedCoreProperties.txt", "PropList.txt", "emoji-data.txt"):
        for row in data.rows(file):
            if len(row) == 2:
                properties.setdefault(row[1], []).append(span(row[0]))
    properties["Bidi_Mirrored"] = [
        span(row[0]) for row in data.rows("UnicodeData.txt") if row[9] == "Y"
    ]
    for row in data.rows("PropertyAliases.txt"):
        if row[1] in properties:
            for alias in row:
                name_alias(aliases, key(alias), row[1])
    # UTS 18, Annex C.
    properties["Word"] = [
        *properties["Alphabetic"],
        *properties["Join_Control"],
        *(s for tag in ("M", "Nd", "Pc") for s in kinds[tag]),
    ]
    properties["LC"] = [s for tag in ("Lu", "Ll", "Lt") for s in kinds[tag]]
    properties = {
        name: subtract(merge(spans), [SURROGATES]) for name, spans in properties.items()
    }
    return properties, aliases


def case_folding(text, statuses):
    """Map each scalar to its fold under the rows with one of the given statuses."""
    require(
        text.startswith(f"# CaseFolding-{RELEASE}.txt\n"),
        f"CaseFolding.txt: expected release {RELEASE}",
    )
    return {
        int(row[0], 16): [int(point, 16) for point in row[2].split()]
        for row in rows(text)
        if row[1] in statuses
    }


def full_folds(text):
    """Map each scalar outside ASCII to its full case fold, filled up with zeros."""
    folds = case_folding(text, ("C", "F"))
    for point, target in folds.items():
        require(len(target) <= 3, f"CaseFolding.txt: {point:04X} has a longer fold")
        require(not folds.keys() & set(target), f"CaseFolding.txt: {point:04X} folds twice")
    return {
        point: target + [0] * (3 - len(target))
        for point, target in sorted(folds.items())
        if point > 0x7F
    }


def case_variants(text):
    """Map each scalar that has another spelling to all of its simple-fold class."""
    folds = {point: target for point, [target] in case_folding(text, ("C", "S")).items()}
    classes = {}
    for point, target in folds.items():
        require(target not in folds, f"CaseFolding.txt: {target:04X} folds again")
        classes.setdefault(target, {target}).add(point)
    return {point: sorted(members) for members in classes.values() for point in members}


def literal(number):
    """Write a code point with `_` before its last four digits."""
    high, low = divmod(number, 0x10000)
    return f"0x{high:X}_{low:04X}" if high else f"0x{low:X}"


HEADER = f"""\
// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-FileCopyrightText: Unicode, Inc. <https://www.unicode.org>
// SPDX-License-Identifier: {TABLES}

//! @generated by `python3 -B tools/unicode_tables.py --write`. Do not edit.
"""

TABLES_HEAD = f"""{HEADER}//!
//! Unicode {RELEASE} general categories, properties, aliases and simple-fold
//! equivalence classes.

const _: () = assert!(
    matches!(super::super::blocks::unicode_version(), {VERSION}),
    "the properties and the block table differ in their release"
);

"""


# A generated file has fewer than LIMIT lines. A file of spans is closed
# before a further list would take it past FILL lines, so one list longer
# than FILL has a file of its own.
LIMIT = 5000
FILL = 4000
TABLES_FILE = "unicode/tables.rs"
PARTS = "unicode/tables"


def part(number):
    return f"spans_{number:02}"


def spans_parts(groups):
    """Divide the named spans among modules, and give each table its rows.

    `groups` maps a constant prefix to a table of named spans. Each list of
    spans becomes one constant, and a module takes constants until it is full.
    """
    parts, rows = [[]], {}
    held = 0
    for prefix, table in groups.items():
        rows[prefix] = []
        for number, (name, spans) in enumerate(sorted(table.items())):
            size = len(spans) + 2
            if held and held + size > FILL:
                parts.append([])
                held = 0
            held += size
            constant = f"{prefix}_{number:04}"
            pairs = "".join(f"({literal(low)}, {literal(high)})," for low, high in spans)
            parts[-1].append(f"pub(super) const {constant}: &[(u32, u32)] = &[{pairs}];")
            rows[prefix].append(f'("{name}", {part(len(parts) - 1)}::{constant}),')
    return parts, rows


def module(summary, body):
    return f"{HEADER}//!\n//! {summary}\n\n{body}\n"


def tables(data):
    """Give the source of each table module, by its path below the crate's `src`."""
    kinds = categories(data.text("UnicodeData.txt"))
    properties, aliases = resolve(data, kinds)
    names = "\n".join(f'("{alias}", "{name}"),' for alias, name in sorted(aliases.items()))
    folds = "\n".join(
        f"({literal(point)}, &[{', '.join(map(literal, members))}]),"
        for point, members in sorted(case_variants(data.text("CaseFolding.txt")).items())
    )
    parts, rows = spans_parts({"CATEGORY": kinds, "PROPERTY": properties})
    modules = ["aliases", "case_variants", *(part(number) for number in range(len(parts)))]
    found = {
        TABLES_FILE: (
            TABLES_HEAD
            + "".join(f"mod {name};\n" for name in modules)
            + "\npub(super) use aliases::ALIASES;\npub(super) use case_variants::CASE_VARIANTS;\n\n"
            + "/// General categories, each with its spans.\n"
            + "pub(super) const CATEGORIES: &[(&str, &[(u32, u32)])] = &[\n"
            + "\n".join(rows["CATEGORY"])
            + "\n];\n\n/// Properties and their values, each with its spans.\n"
            + "pub(super) const PROPERTIES: &[(&str, &[(u32, u32)])] = &[\n"
            + "\n".join(rows["PROPERTY"])
            + "\n];\n"
        ),
        f"{PARTS}/aliases.rs": module(
            f"Unicode {RELEASE} property aliases.",
            "/// Normalized Unicode property aliases.\n"
            f"pub(in crate::unicode) const ALIASES: &[(&str, &str)] = &[\n{names}\n];",
        ),
        f"{PARTS}/case_variants.rs": module(
            f"Unicode {RELEASE} simple-fold equivalence classes.",
            "/// Each character that folds, with the members of its class.\n"
            f"pub(in crate::unicode) const CASE_VARIANTS: &[(u32, &[u32])] = &[\n{folds}\n];",
        ),
    }
    for number, constants in enumerate(parts):
        found[f"{PARTS}/{part(number)}.rs"] = module(
            f"Unicode {RELEASE} spans of general categories and properties, part {number}.",
            "\n".join(constants),
        )
    return found


BLOCKS_HEAD = f"""{HEADER}//!
//! `UNICODE_BLOCKS` maps every XSD block-escape name (the `\\p{{IsX}}` form of
//! XML Schema Part 2, section G.4.2.3) to its inclusive range. The name is that
//! of the block in Unicode {RELEASE} without its spaces and underscores, after
//! `Is`. The rows ascend and do not overlap.
//!
//! <https://www.w3.org/TR/xmlschema11-2/#cces-blockesc>

/// Unicode version of the block table and of every other table.
#[must_use]
pub const fn unicode_version() -> (u8, u8, u8) {{
    {VERSION}
}}

pub(crate) const UNICODE_BLOCKS: &[(&str, u32, u32)] = &[
"""

BLOCKS_INDEX = '''\
];

/// The names in [`UNICODE_BLOCKS`] in ascending order, each with its row index
/// in that table, so that [`lookup`] is a binary search. The generator refuses a
/// repeated name.
pub(crate) const UNICODE_BLOCKS_BY_NAME: &[(&str, u16)] = &[
'''

BLOCKS_TAIL = r'''];

/// Looks up the inclusive range of an XSD block-escape name, such as
/// `"IsBasicLatin"`.
///
/// [`UNICODE_BLOCKS`] is sorted by code point and not by name, so this searches
/// the name-sorted [`UNICODE_BLOCKS_BY_NAME`] and reads the row that it names.
/// The comparison is exact: no normalization, case folding or closest match, so
/// a name that the table does not spell, such as `IsGreek` for
/// `IsGreekandCoptic`, is not found. What an unknown name means is a decision of
/// the caller (XML Schema Part 2, section G.4.2.4).
pub(crate) fn lookup(name: &str) -> Option<(u32, u32)> {
    let index = UNICODE_BLOCKS_BY_NAME
        .binary_search_by(|(candidate, _)| (*candidate).cmp(name))
        .ok()?;
    let (_, lo, hi) = UNICODE_BLOCKS[UNICODE_BLOCKS_BY_NAME[index].1 as usize];
    Some((lo, hi))
}

#[cfg(test)]
mod tests {
    use super::{UNICODE_BLOCKS, UNICODE_BLOCKS_BY_NAME, lookup};

    /// Each block starts above the end of the one before.
    #[test]
    fn table_is_sorted_and_non_overlapping() {
        for window in UNICODE_BLOCKS.windows(2) {
            let (_, _, prev_hi) = window[0];
            let (_, next_lo, _) = window[1];
            assert!(
                prev_hi < next_lo,
                "UNICODE_BLOCKS is not sorted-by-codepoint and non-overlapping: \
                 {:?} then {:?}",
                window[0],
                window[1],
            );
        }
    }

    /// The ranges of Blocks.txt in Unicode 16.0.0.
    #[test]
    fn known_block_ranges_match_unicode_16_0_0() {
        assert_eq!(lookup("IsBasicLatin"), Some((0x0000_0000, 0x0000_007F)));
        assert_eq!(
            lookup("IsLatin-1Supplement"),
            Some((0x0000_0080, 0x0000_00FF))
        );
        assert_eq!(lookup("IsGreekandCoptic"), Some((0x0000_0370, 0x0000_03FF)));
        assert_eq!(
            lookup("IsCJKUnifiedIdeographs"),
            Some((0x0000_4E00, 0x0000_9FFF))
        );
    }

    /// No other name is found.
    #[test]
    fn unknown_block_name_returns_none() {
        assert_eq!(lookup("IsNotARealUnicodeBlock"), None);
    }

    /// Every row is found by its name.
    #[test]
    fn name_index_is_sorted_and_complete() {
        assert_eq!(UNICODE_BLOCKS_BY_NAME.len(), UNICODE_BLOCKS.len());
        for window in UNICODE_BLOCKS_BY_NAME.windows(2) {
            assert!(
                window[0].0 < window[1].0,
                "UNICODE_BLOCKS_BY_NAME is not sorted by name: \
                 {:?} then {:?}",
                window[0],
                window[1],
            );
        }
        for (name, lo, hi) in UNICODE_BLOCKS {
            assert_eq!(lookup(name), Some((*lo, *hi)));
        }
    }
}
'''


def blocks(data):
    found = []
    for points, name in data.rows("Blocks.txt"):
        low, high = span(points)
        require(
            not found or found[-1][2] < low, f"Blocks.txt: {name} is not above its predecessor"
        )
        found.append(("Is" + "".join(c for c in name if c not in " _\t"), low, high))
    index = sorted((name, row) for row, (name, _, _) in enumerate(found))
    require(len({name for name, _ in index}) == len(index), "Blocks.txt: two blocks share a name")

    def point(number):
        return f"0x{number >> 16:04X}_{number & 0xFFFF:04X}"

    return (
        BLOCKS_HEAD
        + "".join(f'("{name}", {point(low)}, {point(high)}),\n' for name, low, high in found)
        + BLOCKS_INDEX
        + "".join(f'("{name}", {row}),\n' for name, row in index)
        + BLOCKS_TAIL
    )


def char_literal(c):
    """Quote one character as a Rust escape."""
    return f"'\\u{{{c:x}}}'"


def folds(data):
    """Write the full case folds that match the labels of thin-rust-markdown."""
    table = "\n".join(
        f"('\\u{{{point:x}}}', [{', '.join(char_literal(c) for c in target)}]),"
        for point, target in full_folds(data.text("CaseFolding.txt")).items()
    )
    digest = data.digests[f"{FOLDER}/CaseFolding.txt"]
    return (
        f"{HEADER}//!\n//! Full case folds of Unicode {RELEASE}: the rows with status C or F of\n"
        f"//! <https://www.unicode.org/Public/{RELEASE}/ucd/CaseFolding.txt>, SHA-256\n"
        f"//! {digest}.\n\n"
        "/// Each character outside ASCII that folds, in ascending order, with its fold. A\n"
        "/// fold shorter than three characters is filled up with NUL.\n"
        f"pub(crate) const FOLDS: &[(char, [char; 3])] = &[\n{table}\n];\n"
    )


def render(root):
    """Give the formatted source of each generated file."""
    data = Data(root)
    return {
        FOLDS: formatted(folds(Data(root, MARKDOWN))),
        CRATE / "blocks.rs": formatted(blocks(data)),
    } | {CRATE / name: bounded(name, formatted(source)) for name, source in tables(data).items()}


def bounded(name, source):
    """Refuse a generated file of `LIMIT` lines or more."""
    lines = source.count("\n")
    require(lines < LIMIT, f"{name}: {lines} lines; divide it to keep it under {LIMIT}")
    return source


def formatted(source):
    return subprocess.run(
        ["rustfmt", "--edition", "2024"],
        input=source,
        stdout=subprocess.PIPE,
        encoding="utf-8",
        check=True,
    ).stdout


def compare(root, rendered, tracked=None):
    """Refuse a tracked table that is not the output of this tool.

    `tracked` names the files of the table folder, which holds no other file.
    """
    for path, source in rendered.items():
        require(
            (root / path).read_text(encoding="utf-8") == source,
            f"{path}: differs from its data; run tools/unicode_tables.py --write",
        )
    if tracked is None:
        tracked = [path.relative_to(root) for path in (root / CRATE / PARTS).iterdir()]
    for path in tracked:
        require(path in rendered, f"{path}: no table of this tool; delete it")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="replace the tracked tables")
    root = Path.cwd()
    rendered = render(root)
    if parser.parse_args().write:
        for path, source in rendered.items():
            (root / path).parent.mkdir(exist_ok=True)
            (root / path).write_text(source, encoding="utf-8")
    compare(root, rendered)
    print(f"Verified the Unicode {RELEASE} tables.")


if __name__ == "__main__":
    main()
