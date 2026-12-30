// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Whole documents in the order of the sections of TOML 1.1. Each was written
//! for this crate and covers the constructs of one example there.

use crate::{READ, error, read, round_trip};
use thin_rust_toml::Kind::{self, Conflict, Syntax};

pub(crate) const DOCUMENTS: &[&str] = &[
    // Comment.
    "# A line for the reader\nport = \"8080\"  # and one beside a value\nnote = \"# inside a string\"\n",
    // Key/Value Pair.
    "lamp = \"on\"\n",
    // Keys: bare, quoted, empty, dotted, spaced and look-alike names.
    "lamp = 1\nred_lamp = 2\nblue-lamp = 3\n2048 = 4\n",
    "\"10.0.0.7\" = \"a\"\n\"two words\" = \"b\"\n\"ñandú\" = \"c\"\n'plain' = \"d\"\n'a \"b\" c' = \"e\"\n",
    "\"\" = \"empty\"\n",
    "'' = 'empty'\n",
    "title = \"Boat\"\nhull.width = 3\nhull.length = 11\nport.\"example.org\" = false\n",
    "boat.name = \"Ida\"        # tight\nboat. sail = \"white\"      # after the dot\nboat . flag = \"blue\"      # on both sides\n",
    "# one letter in two spellings\n\"caf\\xe9\" = 1\n\"cafe\\u0301\" = 2\n",
    "# the table grows\nboat.engine.fuel = \"diesel\"\nboat.crew = 4\n",
    "cat.legs = 4\nbird.legs = 2\n\ncat.tail = true\nbird.tail = true\n",
    "cat.legs = 4\ncat.tail = true\n\nbird.legs = 2\nbird.tail = true\n",
    "2.71828 = \"e\"\n",
    // String.
    "s = \"She said \\\"no\\\".\\tThen\\nÅse left for \\xC5rhus.\"\n",
    "poem = \"\"\"\nThe first line\nand the second\"\"\"\n",
    "unix = \"first\\nsecond\"\ndos = \"first\\r\\nsecond\"\n",
    "one = \"a long line in parts\"\n\ntwo = \"\"\"\na long \\\n\n\n    line in \\\n  parts\"\"\"\n\nthree = \"\"\"\\\n    a long \\\n    line in \\\n    parts\\\n    \"\"\"\n",
    "q1 = \"\"\"A pair \"\" in the text.\"\"\"\nq2 = \"\"\"Three \"\"\\\" in the text.\"\"\"\nq3 = \"\"\"\"Quoted\" from \"end to end.\"\"\"\"\n",
    "path = 'D:\\data\\new'\nshare = '\\\\host\\c$\\'\nsaid = 'the \"old\" way'\nmatch = '^\\w+\\s*$'\n",
    "re = '''don't \\d+ stop'''\ntext = '''\nThe newline above goes.\n  This indent stays.\n'''\n",
    "many = '''\"\"\"\"\"\"\"\"'''\nmarks = \"''''''\"\nends = ''''Quoted' from 'end to end.''''\n",
    // Integer.
    "a = +7\nb = 365\nc = 0\nd = -40\ne = +0\nf = -0\n",
    "a = 10_000\nb = 1_234_567\nc = 12_34_567\nd = 9_8_7\n",
    "a = 0xCAFE\nb = 0xcafe\nc = 0xca_fe\n\nd = 0o00644\ne = 0o755 # a mode\n\nf = 0b1001_0110\n",
    // Float.
    "a = +2.5\nb = 0.125\nc = -7.0\n\nd = 6e+23\ne = 2e08\nf = -3E-4\n\ng = 1.602e-19\n",
    "a = 31_557.600_000_1\nb = -0.0\n",
    "a = inf\nb = +inf # the same\nc = -inf\n\nd = nan\ne = +nan\nf = -nan\n",
    // Boolean.
    "yes = true\nno = false\n",
    // Offset Date-Time.
    "a = 1996-02-29T23:15:00Z\nb = 1996-02-29T18:15:00-05:00\nc = 1996-02-29T18:15:00.25+05:30\nd = 1996-02-29T18:15:00.123456789-05:00\n",
    "a = 1996-02-29 23:15:00Z\n",
    "a = 1996-02-29 23:15Z\nb = 1996-02-29 23:15+01:00\n",
    // Local Date-Time, Local Date and Local Time.
    "a = 1996-02-29T23:15:00\nb = 1996-02-29T23:15:00.5\nc = 1996-02-29 23:15:00.000001\n",
    "a = 1996-02-29T23:15\n",
    "a = 1996-02-29\n",
    "a = 23:15:00\nb = 00:00:00.5\nc = 12:30:45.123456\n",
    "a = 23:15\n",
    // Array.
    "n = [ 4, 5, 6 ]\ns = [ \"x\", \"y\" ]\nnn = [ [ 1 ], [2, 3] ]\nmix = [ [ 1, 2 ], [\"x\"] ]\nforms = [ \"a\", 'b', \"\"\"c\"\"\", '''d''' ]\nreal = [ 0.5, 1, 1.5 ]\npeople = [\n  \"Ida <ida@example.org>\",\n  { name = \"Åse\", site = \"https://example.org/\" }\n]\n",
    "a = [\n  7, 8\n]\n\nb = [\n  7,\n  8, # with a comma\n  # and a line alone\n]\n",
    // Table.
    "[harbor]\n",
    "[north]\ndepth = 12\nname = \"N\"\n\n[south]\ndepth = 9\nname = \"S\"\n",
    "[boat.\"M.S. Ida\"]\nhull.color = \"red\"\n",
    "[a.b.c]          # tight\n[ d.e ]          # inside the brackets\n[ f .  g  . h ]  # around the dots\n[ i . \"ł\" . 'k' ]\n",
    "[w.x.y.z] # the tables on the way come by themselves\n\n[w] # and one of them later\n",
    "[boat.sail]\n[pier]\n[boat.hull]\n",
    "[boat.sail]\n[boat.hull]\n[pier]\n",
    "# the root\nname = \"Ida\"\ncrew = 4\n\n[owner]\nname = \"Åse\"\nsince = 1996-02-29\n",
    "boat.sail.color = \"white\"\nboat.sail.size.height = 8\n",
    "[boat]\nsail.color = \"white\"\nsail.size.height = 8\n\n[boat.sail.maker]\nname = \"Loft\"\n",
    // Inline Table.
    "who = { first = \"Ida\", last = \"Berg\" }\nat = {x=3, y=-4}\nboat = { hull.color = \"red\" }\nties = {\n    fore = {\n        length = 10,\n        spare = true,\n    },\n    aft = { length = 12 }, # shorter\n}\n",
    "[who]\nfirst = \"Ida\"\nlast = \"Berg\"\n\n[at]\nx = 3\n\n[boat]\nhull.color = \"red\"\n\n[ties.fore]\nlength = 10\n\n[ties.aft]\nlength = 12\n",
    "[boat]\nhull = { color = \"red\" }\n",
    "[boat]\nhull.color = \"red\"\n",
    // Array of Tables.
    "[[boat]]\nname = \"Ida\"\nsail = 1234567\n\n[[boat]]  # nothing in this one\n\n[[boat]]\nname = \"Bris\"\n\ncolor = \"blue\"\n",
    "boat = [\n    { name = \"Ida\", sail = 1234567 },\n    {},\n    { name = \"Bris\",  color = \"blue\" },\n]\n",
    "[[boats]]\nname = \"Ida\"\n\n[boats.hull]  # of the first\ncolor = \"red\"\n\n[[boats.trips]]\nto = \"Moss\"\n\n[[boats.trips]]\nto = \"Horten\"\n\n\n[[boats]]\nname = \"Bris\"\n\n[[boats.trips]]\nto = \"Larvik\"\n",
    "[[boat]]\nname = \"Ida\"\n\n[pier]\nname = \"Ivar 'n Son\"\n\n[[crane]]\nname = \"big\"\n\n[[boat]]\nname = \"Bris\"\n\n[[crane]]\nname = \"small\"\n",
    "[pier]\nname = \"Ivar 'n Son\"\n\n[[boat]]\nname = \"Ida\"\n\n[[boat]]\nname = \"Bris\"\n\n[[crane]]\nname = \"big\"\n",
    // Newlines of both forms, and no newline at the end.
    "# dos\r\n[a]\r\nb = \"\"\"\r\nc\\\r\n d\"\"\"\r\n\r\ne = [\r\n1, # f\r\n]",
];

/// Each document is valid, and its events survive writing and reading.
#[test]
fn whole_documents_survive_a_round_trip() {
    for document in DOCUMENTS {
        round_trip(document);
    }
}

/// A document, the kind of its fault, the offset, the line and the column.
const FAULTS: &[(&str, Kind, usize, usize, usize)] = &[
    // Key/Value Pair: no value, and two pairs on one line.
    ("lamp = # nothing\n", Syntax, 7, 1, 8),
    ("first = \"Ida\" last = \"Berg\"\n", Syntax, 14, 1, 15),
    // Keys: none, a string of several lines, and a name defined twice.
    ("= \"no name\"\n", Syntax, 0, 1, 1),
    ("\"\"\"lamp\"\"\" = \"on\"\n", Syntax, 2, 1, 3),
    ("name = \"Ida\"\nname = \"Bris\"\n", Conflict, 13, 2, 1),
    (
        "color = \"red\"\n\"color\" = \"blue\"\n",
        Conflict,
        14,
        2,
        1,
    ),
    ("boat.crew = 4\nboat.crew.cook = true\n", Conflict, 19, 2, 6),
    // String: three quotes inside a string of several lines.
    ("s = \"\"\"Three: \"\"\".\"\"\"\n", Syntax, 17, 1, 18),
    ("s = '''Six: ''''''.'''\n", Syntax, 17, 1, 18),
    // Float: a point without a digit on one side.
    ("f = .5\n", Syntax, 4, 1, 5),
    ("f = 5.\n", Syntax, 6, 1, 7),
    ("f = 5.e+10\n", Syntax, 6, 1, 7),
    // Table: defined twice, a value as a table, and a dotted table again.
    ("[boat]\ncrew = 4\n\n[boat]\nsail = 1\n", Conflict, 18, 4, 2),
    (
        "[boat]\nhull = \"red\"\n\n[boat.hull]\ncolor = 1\n",
        Conflict,
        27,
        4,
        7,
    ),
    (
        "[boat]\nhull.color = 1\nhull.size.width = 2\n\n[boat.hull]\n",
        Conflict,
        49,
        5,
        7,
    ),
    (
        "[boat]\nhull.color = 1\nhull.size.width = 2\n\n[boat.hull.size]\n",
        Conflict,
        54,
        5,
        12,
    ),
    // Inline Table: additions from outside, and one over a dotted table.
    (
        "[boat]\nhull = { color = 1 }\nhull.size = 2\n",
        Conflict,
        28,
        3,
        1,
    ),
    (
        "[boat]\nhull.color = 1\nhull = { size = 2 }\n",
        Conflict,
        22,
        3,
        1,
    ),
    // Array of Tables: a child first, a static array, and one name for a
    // table and an array in both orders.
    (
        "[boat.hull]\ncolor = 1\n\n[[boat]]\nname = 2\n",
        Conflict,
        25,
        4,
        3,
    ),
    ("boats = []\n\n[[boats]]\n", Conflict, 14, 3, 3),
    (
        "[[boats]]\n[[boats.trips]]\nto = 1\n\n[boats.trips]\n",
        Conflict,
        41,
        5,
        8,
    ),
    (
        "[[boats]]\n[boats.hull]\ncolor = 1\n\n[[boats.hull]]\n",
        Conflict,
        42,
        5,
        9,
    ),
];

/// Documents for each example that TOML 1.1 marks as invalid, with the lines
/// that the fault depends on.
#[test]
fn whole_documents_with_one_fault_are_refused() {
    for &(document, kind, offset, line, column) in FAULTS {
        let expected = error(kind, offset, line, column);
        let found = read(document.as_bytes(), READ).1;
        assert_eq!(found, Some(expected), "in {document:?}");
    }
}
