// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! One `Scratch` serves many documents, and none of them shows in another.

#![forbid(unsafe_code)]

use thin_rust_markdown::{Document, Limits, MarkdownError, Scratch, parse_in};

const WIDE: Limits = Limits {
    length: 1 << 16,
    depth: 100,
    definitions: 100,
    nodes: 1 << 16,
};

fn read<'a>(
    source: &'a str,
    limits: Limits,
    scratch: &mut Scratch,
) -> Result<Document<'a>, MarkdownError> {
    parse_in(
        source,
        limits,
        |name| (name == "amp").then_some("&"),
        scratch,
    )
}

fn events(document: &Document<'_>) -> String {
    format!("{:?}", document.events().collect::<Vec<_>>())
}

#[test]
fn a_document_reads_the_same_after_any_other_document_or_refusal() {
    // More nodes than one block of the node list holds.
    let long = "> *a* [b] \\* &amp;\n\n".repeat(400) + "[b]: /long 'title'";
    let cases = [
        ("", WIDE),
        // The same label with another target, without one and defined twice.
        ("[a]: /one 'first'\n\n[a] and [b]", WIDE),
        ("[a] and [b]", WIDE),
        ("[a]\n\n[a]: /two\n[a]: /three", WIDE),
        ("a\\|b|c\n-|-:\n*d* `e\\|f`\n", WIDE),
        ("- a\n  > 1. *b*\n  >    - c &amp; d\n\n- e", WIDE),
        // Constructs that the source leaves open.
        ("*a **b _c [d ~~e `f <!-- g", WIDE),
        ("> ```\n> a", WIDE),
        // Constructs that what is left of another text would complete or refuse.
        ("www.a.b/c]d", WIDE),
        ("`a` `b c`", WIDE),
        ("`b c` d", WIDE),
        ("a <b c='d'> <!-- e -->", WIDE),
        (long.as_str(), WIDE),
        // Each limit, where the text before it has left something open.
        ("[a]: /one\n\nabc", Limits { length: 10, ..WIDE }),
        ("- - - > a", Limits { depth: 4, ..WIDE }),
        ("> [a *b **c ~d~***](/e)", Limits { depth: 4, ..WIDE }),
        (
            "[a]: /one\n[b]: /two\n\n[a]",
            Limits {
                definitions: 1,
                ..WIDE
            },
        ),
        (
            long.as_str(),
            Limits {
                nodes: 1100,
                ..WIDE
            },
        ),
        (
            long.as_str(),
            Limits {
                nodes: 2000,
                ..WIDE
            },
        ),
    ];
    let alone = cases.map(|(source, limits)| {
        read(source, limits, &mut Scratch::new()).map(|document| events(&document))
    });
    assert_eq!(alone.iter().filter(|outcome| outcome.is_err()).count(), 6);

    let mut scratch = Scratch::new();
    for (&(source, limits), expected) in cases.iter().zip(&alone) {
        for (&(next, next_limits), next_expected) in cases.iter().zip(&alone) {
            let first = read(source, limits, &mut scratch);
            let second = read(next, next_limits, &mut scratch);
            assert_eq!(
                &second.map(|document| events(&document)),
                next_expected,
                "{next:?} after {source:?}"
            );
            // The first document is read only now, after the storage served the second.
            assert_eq!(&first.map(|document| events(&document)), expected);
        }
    }
}

#[test]
fn storage_is_kept_for_the_next_document_until_it_is_released() {
    let source = (0..20)
        .map(|at| format!("- *a* [b{at}]\n\n[b{at}]: /c\n\na|b\n-|-\n`c`|<d e='f'>\n\n"))
        .collect::<Vec<_>>()
        .concat();
    let mut scratch = Scratch::new();
    assert_eq!(scratch.capacity_bytes(), 0);
    assert!(read(&source, WIDE, &mut scratch).is_ok());
    let kept = scratch.capacity_bytes();
    assert!(kept > 0);
    for _ in 0..20 {
        for source in [source.as_str(), "a"] {
            assert!(read(source, WIDE, &mut scratch).is_ok());
            assert_eq!(scratch.capacity_bytes(), kept);
        }
    }
    scratch.release_capacity();
    assert_eq!(scratch.capacity_bytes(), 0);
    assert!(read(&source, WIDE, &mut scratch).is_ok());
}
