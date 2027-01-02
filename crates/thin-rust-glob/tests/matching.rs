// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Native grammar, denotation, work and physical ownership of compiled globs.

#![forbid(unsafe_code)]
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::items_after_statements,
    clippy::string_slice,
    clippy::too_many_lines,
    reason = "a fixture that fails its case is a test failure, and helpers sit beside the cases that use them"
)]

use std::cell::Cell;
use std::io::Write;
use std::rc::Rc;
use thin_rust_glob::{
    Admission, CompileError, CompiledGlob, CompiledGlobSet, MatchError, Mode, Resident,
    StorageError, SyntaxReason,
};

#[global_allocator]
static ALLOCATOR: thin_rust_alloc_probe::CountingAllocator =
    thin_rust_alloc_probe::CountingAllocator;

/// Each expected answer follows by hand from the grammar and the matching rules in
/// `SPEC.md`. No other matcher produced one.
fn grammar_and_path_boundaries() {
    for (pattern, input, mode, expected) in [
        ("", "", Mode::Text, true),
        ("", "a", Mode::Text, false),
        ("a?", "a猫", Mode::Text, true),
        ("?", "e\u{301}", Mode::Text, false),
        ("é", "e\u{301}", Mode::Text, false),
        ("a", "A", Mode::Text, false),
        ("a*", "a/猫", Mode::Text, true),
        ("a*", "a/猫", Mode::Path, false),
        ("[α-ω][!0-9][^a]", "β猫z", Mode::Text, true),
        ("[α-ω]", "A", Mode::Text, false),
        ("[!a]", "a", Mode::Text, false),
        ("[-a][a-][\\]]", "-a]", Mode::Text, true),
        ("[--0]", ".", Mode::Text, false),
        (r"\*\?\[\{\}\\", "*?[{}\\", Mode::Text, true),
        ("[{]", "{", Mode::Text, true),
        ("[/-0]", "/", Mode::Text, true),
        ("[/-0]", "/", Mode::Path, false),
        ("[!a]", "/", Mode::Path, false),
        ("?", "/", Mode::Path, false),
        ("a/**/b", "a/b", Mode::Path, true),
        ("a/**/b", "a//b", Mode::Path, true),
        ("a/**/b", "a/猫/d/b", Mode::Path, true),
        ("a/**", "a/", Mode::Path, true),
        ("a/**", "a", Mode::Path, false),
        ("**/", "", Mode::Path, true),
        ("**/", "a/", Mode::Path, true),
        ("**/", "a", Mode::Path, false),
        ("**", "a//猫/", Mode::Path, true),
        ("a/", "a", Mode::Path, false),
        ("a/b", "a//b", Mode::Path, false),
        ("a/*/b", "a//b", Mode::Path, true),
        ("**/a*b/c", "axxx/y/ab/c", Mode::Path, true),
        (r"**\/a*b/c", "axxx/y/ab/c", Mode::Path, true),
        ("**/a*/**/b?", "z/ax/y/b猫", Mode::Path, true),
        ("**/a*/**/b?", "z/ax/y/b", Mode::Path, false),
        ("a***b", "a/b", Mode::Text, true),
        ("*", "", Mode::Text, true),
        ("?", "", Mode::Text, false),
        ("[a]", "", Mode::Text, false),
        // An escape quotes one scalar, so it also ends a run of stars.
        (r"\*", "a", Mode::Text, false),
        (r"\**", "*/a", Mode::Path, false),
        (r"\/", "/", Mode::Text, true),
        (r"[a\-z]", "-", Mode::Text, true),
        (r"[a\-z]", "b", Mode::Text, false),
        (r"[Z-\]]", "\\", Mode::Text, true),
        // A hyphen is literal first after a negation and last in a class.
        ("[!-a]", "-", Mode::Text, false),
        ("[!a-]", "-", Mode::Text, false),
        // Only a leading `!` or `^` negates.
        ("[a^!]", "^", Mode::Text, true),
        ("[a^!]", "b", Mode::Text, false),
        ("[[]", "[", Mode::Text, true),
        ("]", "]", Mode::Text, true),
        // A backslash in the input is no separator, a dot is no special name and
        // a percent escape is not decoded.
        ("a*b", r"a\b", Mode::Path, true),
        ("*", ".a", Mode::Path, true),
        ("a/b", "a%2Fb", Mode::Path, false),
    ] {
        let glob = CompiledGlob::compile(pattern, mode).unwrap();
        assert_eq!(
            glob.match_literal(input, u64::MAX).unwrap().matched,
            expected,
            "{mode:?} {pattern:?} {input:?}"
        );
    }
    for (pattern, reason, offset) in [
        ("é\\", SyntaxReason::TrailingEscape, 2),
        ("[]", SyntaxReason::EmptyClass, 0),
        ("[!]", SyntaxReason::EmptyClass, 0),
        ("[a", SyntaxReason::UnclosedClass, 0),
        ("[a-", SyntaxReason::UnclosedClass, 3),
        ("[z-a]", SyntaxReason::ReversedRange, 1),
        ("[[:alpha:]]", SyntaxReason::NamedClass, 1),
        ("a{b,c}", SyntaxReason::BraceAlternative, 1),
        ("é}", SyntaxReason::BraceAlternative, 2),
        ("[^]", SyntaxReason::EmptyClass, 0),
        ("[", SyntaxReason::UnclosedClass, 0),
        ("é[a\\", SyntaxReason::TrailingEscape, 4),
        ("[a-\\", SyntaxReason::TrailingEscape, 3),
        ("[!z-a]", SyntaxReason::ReversedRange, 2),
        ("[é[:alpha:]]", SyntaxReason::NamedClass, 3),
        // A named class is refused where a range's upper scalar begins, too.
        ("[Z-[:alpha:]]", SyntaxReason::NamedClass, 3),
        // A quoted lower scalar is reported at its backslash, the first byte of the scalar.
        (r"[\z-a]", SyntaxReason::ReversedRange, 1),
    ] {
        assert!(
            matches!(CompiledGlob::compile(pattern, Mode::Text), Err(CompileError::Syntax { reason: actual, offset: at }) if actual == reason && at == offset),
            "{pattern}"
        );
    }
    for (pattern, input, expected) in [
        ("***", "abc", true),
        ("***", "a/b", false),
        ("a**b", "axxb", true),
        ("**a", "ba", true),
        ("a/***/b", "a/x/b", true),
        ("a/***/b", "a/x/y/b", false),
        ("a/**b", "a/xb", true),
        ("[a]**", "abc", true),
        ("[za-cb-d]", "b", true),
    ] {
        assert_eq!(
            CompiledGlob::compile(pattern, Mode::Path)
                .unwrap()
                .match_literal(input, 1000)
                .unwrap()
                .matched,
            expected,
            "{pattern}"
        );
    }
}

#[derive(Debug)]
struct Budget {
    state: Rc<Cell<(usize, usize)>>,
    limit: usize,
}
impl Admission for Budget {
    fn resize(&mut self, live: usize) -> Result<(), StorageError> {
        let (_, peak) = self.state.get();
        if live > self.limit {
            return Err(StorageError::AdmissionFailed);
        }
        self.state.set((live, peak.max(live)));
        Ok(())
    }
}

fn compiled_storage_is_admitted_retained_and_refunded() {
    let state = Rc::new(Cell::new((0, 0)));
    let window = thin_rust_alloc_probe::CurrentThreadWindow::open();
    let compiled = CompiledGlob::compile_with_storage(
        "[a-z]?/**/猫*",
        Mode::Path,
        Budget {
            state: state.clone(),
            limit: usize::MAX,
        },
    )
    .unwrap();
    let bytes = state.get().0;
    let measured = window.close();
    assert!(bytes > 0);
    assert_eq!(measured.allocations, 2);
    assert_eq!(usize::try_from(measured.retained_bytes).unwrap(), bytes);
    assert_eq!(usize::try_from(measured.requested_bytes).unwrap(), bytes);
    assert!(compiled.match_literal("ab/z/猫", 1000).unwrap().matched);
    assert_eq!(state.get().0, bytes);
    drop(compiled);
    assert_eq!(state.get().0, 0);
    for limit in [bytes, bytes - 1, 0] {
        state.set((0, 0));
        let result = CompiledGlob::compile_with_storage(
            "[a-z]?/**/猫*",
            Mode::Path,
            Budget {
                state: state.clone(),
                limit,
            },
        );
        if limit == bytes {
            assert!(result.is_ok());
        } else {
            assert!(matches!(
                result,
                Err(CompileError::Storage(StorageError::AdmissionFailed))
            ));
        }
        drop(result);
        assert_eq!(state.get().0, 0);
    }
    let window = thin_rust_alloc_probe::CurrentThreadWindow::open();
    let invalid = CompiledGlob::compile("[z-a]", Mode::Text);
    let measured = window.close();
    assert!(matches!(invalid, Err(CompileError::Syntax { .. })));
    assert_eq!(
        measured.allocations, 0,
        "syntax validation precedes physical allocation"
    );
    #[derive(Debug)]
    struct Refuse(StorageError);
    impl Admission for Refuse {
        fn resize(&mut self, live: usize) -> Result<(), StorageError> {
            if live == 0 { Ok(()) } else { Err(self.0) }
        }
    }
    for cause in [
        StorageError::SizeOverflow,
        StorageError::AllocationFailed,
        StorageError::AdmissionFailed,
    ] {
        assert!(
            matches!(CompiledGlob::compile_with_storage("a", Mode::Text, Refuse(cause)), Err(CompileError::Storage(actual)) if actual == cause)
        );
    }
}

fn deterministic_work_refuses_at_the_exact_boundary() {
    let glob = CompiledGlob::compile("**/a*[b-d]x/c", Mode::Path).unwrap();
    for (input, expected) in [
        ("q/abx/c", true),
        ("q/abx/no", false),
        ("axxx/y/abx/c", true),
    ] {
        let report = glob.match_literal(input, u64::MAX).unwrap();
        assert_eq!(report.matched, expected);
        assert_eq!(glob.match_literal(input, report.work).unwrap(), report);
        assert_eq!(glob.match_literal(input, u64::MAX).unwrap(), report);
        assert!(
            matches!(glob.match_literal(input, report.work - 1), Err(MatchError::WorkExceeded { consumed, limit, .. }) if consumed == report.work - 1 && limit == consumed)
        );
    }
    // An empty pattern and input still dispatch the end once.
    let empty = CompiledGlob::compile("", Mode::Text).unwrap();
    assert_eq!(empty.match_literal("", 1).unwrap().work, 1);
    assert_eq!(
        empty.match_literal("", 0),
        Err(MatchError::WorkExceeded {
            consumed: 0,
            limit: 0,
            offset: 0
        })
    );
    let glob = CompiledGlob::compile("*aaaaaaaaab", Mode::Text).unwrap();
    for count in [32, 64, 128, 256] {
        let input = "a".repeat(count);
        let report = glob.match_literal(&input, u64::MAX).unwrap();
        assert!(!report.matched);
        // Counted by hand from the work law: one unit for the star, one for each of
        // `count` retries, ten for each attempt with nine or more scalars left and
        // `left + 1` for each of the nine shorter ones: 1 + n + 10(n - 8) + 45.
        assert_eq!(report.work, 11 * u64::try_from(count).unwrap() - 34);
        assert!(matches!(
            glob.match_literal(&input, 100),
            Err(MatchError::WorkExceeded {
                consumed: 100,
                limit: 100,
                ..
            })
        ));
    }
}

/// The bound that `SPEC.md` states for one decision, from the pattern and input alone.
fn work_bound(pattern: &str, input: &str, mode: Mode) -> u64 {
    let slashes = match mode {
        Mode::Text => 0,
        Mode::Path => input.matches('/').count(),
    };
    let scalars = input.chars().count();
    u64::try_from(2 * (pattern.chars().count() + 1) * (scalars + 1) * (slashes + 1) + scalars)
        .unwrap()
}

/// Patterns that force the most rescanning stay within the stated bound.
fn pathological_patterns_stay_within_the_stated_bound() {
    let stars = "*a".repeat(16) + "*b";
    let classes = "*".to_owned() + &"[ab]".repeat(16) + "c";
    let directories = "**/".repeat(8) + "b";
    let mixed = "**/*a*a/".repeat(4) + "b";
    let flat = "a".repeat(512);
    let nested = "aaaaaaaa/".repeat(64) + "a";
    for pattern in [&stars, &classes, &directories, &mixed] {
        for mode in [Mode::Text, Mode::Path] {
            let glob = CompiledGlob::compile(pattern, mode).unwrap();
            for input in [&flat, &nested] {
                let bound = work_bound(pattern, input, mode);
                // An allowance of the bound always gives a decision. No input holds
                // the final `b` or `c`, so the decision is a refusal to match.
                let report = glob.match_literal(input, bound).unwrap();
                assert!(!report.matched, "{mode:?} {pattern:?}");
            }
        }
    }
}

// Independent finite denotation: enumerate each wildcard's possible consumption,
// rather than reusing the production greedy checkpoints. Inputs stay tiny.
fn denotes(pattern: &str, input: &str, path: bool, component_start: bool) -> bool {
    if pattern.is_empty() {
        return input.is_empty();
    }
    if path
        && component_start
        && let Some(rest) = pattern.strip_prefix("**/")
    {
        return denotes(rest, input, path, true)
            || input
                .char_indices()
                .filter(|(_, ch)| *ch == '/')
                .any(|(at, _)| denotes(rest, &input[at + 1..], path, true));
    }
    if path && component_start && pattern == "**" {
        return true;
    }
    let ch = pattern.chars().next().unwrap();
    let rest = &pattern[ch.len_utf8()..];
    if ch == '*' {
        let rest = rest.trim_start_matches('*');
        if denotes(rest, input, path, false) {
            return true;
        }
        for (at, ch) in input.char_indices() {
            if path && ch == '/' {
                break;
            }
            if denotes(rest, &input[at + ch.len_utf8()..], path, false) {
                return true;
            }
        }
        false
    } else if let Some(first) = input.chars().next() {
        (ch == first || ch == '?' && (!path || first != '/'))
            && denotes(rest, &input[first.len_utf8()..], path, ch == '/')
    } else {
        false
    }
}

fn greedy_checkpoints_agree_with_finite_denotation() {
    let mut inputs = vec![String::new()];
    let mut layer = vec![String::new()];
    for _ in 0..5 {
        layer = layer
            .iter()
            .flat_map(|prefix| ['a', 'b', '/'].map(|ch| format!("{prefix}{ch}")))
            .collect();
        inputs.extend(layer.iter().cloned());
    }
    for mode in [Mode::Text, Mode::Path] {
        let mut patterns = vec![String::new()];
        let mut layer = vec![String::new()];
        for _ in 0..3 {
            layer = layer
                .iter()
                .flat_map(|prefix| {
                    ["a", "b", "*", "?", "/", "**/", "**"].map(|atom| format!("{prefix}{atom}"))
                })
                .collect();
            patterns.extend(layer.iter().cloned());
        }
        for pattern in patterns {
            let glob = CompiledGlob::compile(&pattern, mode)
                .unwrap_or_else(|error| panic!("{mode:?} {pattern:?}: {error}"));
            for input in &inputs {
                let bound = work_bound(&pattern, input, mode);
                assert_eq!(
                    glob.match_literal(input, bound).unwrap().matched,
                    denotes(&pattern, input, mode == Mode::Path, true),
                    "{mode:?} {pattern:?} {input:?}"
                );
            }
        }
    }
}

fn ordered_sets_agree_with_individual_patterns() {
    use thin_rust_glob::CompiledGlobSet;
    let patterns = [
        "",
        "**/a*b/c",
        "**",
        "[α-ω]*",
        "**/a*b/c",
        "?",
        "猫β/a*b/c",
        "猫β/a*b/d",
        "猫β/",
        "猫β/**/a*b/c",
        "猫β/a?",
        "猫β/[a-z]*",
        "猫β/a*b/c",
        "猫β/a*b/c",
        r"猫β\/a*",
        "猫β/no",
        "猫β",
        "猫β",
        "猫",
        "猫γ",
    ];
    for mode in [Mode::Text, Mode::Path] {
        let set = CompiledGlobSet::compile(&patterns, mode).unwrap();
        let singles: Vec<_> = patterns
            .iter()
            .map(|pattern| CompiledGlob::compile(pattern, mode).unwrap())
            .collect();
        for input in [
            "",
            "猫",
            "β猫",
            "axxx/y/ab/c",
            "a/b",
            "/a/%2F",
            "猫β/axxx/y/ab/c",
            "猫β/ab/c",
            "猫β/ab/d",
            "猫β/",
            "猫β",
            "猫γ",
            "犬",
        ] {
            let reports: Vec<_> = singles
                .iter()
                .map(|glob| glob.match_literal(input, u64::MAX).unwrap())
                .collect();
            let expected: Vec<_> = reports
                .iter()
                .enumerate()
                .filter_map(|(index, report)| report.matched.then_some(index))
                .collect();
            let mut workspace = [usize::MAX; 20];
            let report = set.match_literal(input, u64::MAX, &mut workspace).unwrap();
            assert_eq!(report.indices, expected, "{mode:?} {input:?}");
            assert!(report.work <= reports.iter().map(|report| report.work).sum::<u64>());
        }
    }
    let empty = CompiledGlobSet::compile(&[] as &[&str], Mode::Text).unwrap();
    let report = empty.match_literal("anything", 0, &mut []).unwrap();
    assert_eq!(report.indices, []);
    assert_eq!(report.work, 0);
}

fn set_refusals_preserve_pattern_index_original_cause_and_exact_limits() {
    use thin_rust_error::ErrorValue;
    use thin_rust_glob::{CompiledGlobSet, SetCompileError, SetMatchError};
    use thin_rust_testkit::error_capture::Capture;
    let invalid = CompiledGlobSet::compile(&["*", "é[z-a]", "[]"], Mode::Text).unwrap_err();
    let native = CompileError::Syntax {
        offset: 3,
        reason: SyntaxReason::ReversedRange,
    };
    assert_eq!(
        invalid,
        SetCompileError::Pattern {
            index: 1,
            cause: native
        }
    );
    assert_eq!(
        std::error::Error::source(&invalid)
            .unwrap()
            .downcast_ref::<CompileError>(),
        Some(&native)
    );
    let inspected = Capture::read(&invalid);
    assert!(matches!(inspected.field("index"), ErrorValue::Unsigned(1)));
    assert_eq!(inspected.child("cause").code, "glob-syntax");
    assert!(CompiledGlobSet::compile(&["*", "é[a-z]", "[x]"], Mode::Text).is_ok());

    let set = CompiledGlobSet::compile(&["**", "a"], Mode::Path).unwrap();
    assert_eq!(
        set.match_literal("a", 0, &mut [0]).unwrap_err(),
        SetMatchError::Workspace {
            required: 2,
            provided: 1
        }
    );
    let mut workspace = [0; 2];
    let report = set.match_literal("a", 3, &mut workspace).unwrap();
    assert_eq!(report.indices, [0, 1]);
    assert_eq!(report.work, 3);
    let events = Vec::with_capacity(16);
    let window = thin_rust_alloc_probe::CurrentThreadWindow::open();
    let error = set.match_literal("a", 2, &mut workspace).unwrap_err();
    let inspected = Capture::read_with_buffer(&error, events);
    let measured = window.close();
    assert_eq!(measured.allocations, 0);
    let cause = MatchError::WorkExceeded {
        consumed: 2,
        limit: 2,
        offset: 1,
    };
    assert_eq!(error, SetMatchError::Pattern { index: 1, cause });
    assert_eq!(
        std::error::Error::source(&error)
            .unwrap()
            .downcast_ref::<MatchError>(),
        Some(&cause)
    );
    assert!(matches!(
        inspected.child("cause").field("consumed"),
        ErrorValue::Unsigned(2)
    ));
    assert!(matches!(
        inspected.child("cause").field("limit"),
        ErrorValue::Unsigned(2)
    ));

    // The first mismatch rejects the next two common prefixes. Shorter
    // prefixes must still restart at their own original UTF-8 boundary.
    let shared =
        CompiledGlobSet::compile(&["猫βxy", "猫βxz", "猫βx", "猫β", "猫"], Mode::Text).unwrap();
    let mut workspace = [0; 5];
    for (limit, index, offset) in [(3, 1, 5), (4, 2, 5), (5, 3, 5), (8, 4, 3)] {
        assert_eq!(
            shared
                .match_literal("猫βw", limit, &mut workspace)
                .unwrap_err(),
            SetMatchError::Pattern {
                index,
                cause: MatchError::WorkExceeded {
                    consumed: limit,
                    limit,
                    offset,
                }
            },
        );
    }
    let report = shared.match_literal("猫βw", 9, &mut workspace).unwrap();
    assert_eq!(report.indices, []);
    assert_eq!(report.work, 9);
    assert_eq!(
        shared
            .match_literal("猫βxy", 100, &mut workspace)
            .unwrap()
            .indices,
        [0]
    );
}

#[expect(
    clippy::disallowed_methods,
    reason = "the test prints its measurements to standard output"
)]
fn set_admission_refunds_and_measured_growth_keep_matching_allocation_free() {
    use thin_rust_glob::{CompiledGlobSet, SetCompileError};
    let state = Rc::new(Cell::new((0, 0)));
    let patterns = ["**/a[bc]*", "**/a[bc]*", "[z-a]"];
    let window = thin_rust_alloc_probe::CurrentThreadWindow::open();
    assert!(CompiledGlobSet::compile(&patterns, Mode::Path).is_err());
    assert_eq!(
        window.close().allocations,
        0,
        "all validation precedes allocation"
    );
    let patterns = &patterns[..2];
    let window = thin_rust_alloc_probe::CurrentThreadWindow::open();
    let set = CompiledGlobSet::compile_with_storage(
        patterns,
        Mode::Path,
        Budget {
            state: state.clone(),
            limit: usize::MAX,
        },
    )
    .unwrap();
    let measured = window.close();
    let bytes = state.get().0;
    assert_eq!(measured.allocations, 3);
    assert_eq!(usize::try_from(measured.retained_bytes).unwrap(), bytes);
    assert_eq!(usize::try_from(measured.requested_bytes).unwrap(), bytes);
    let mut workspace = [0; 2];
    let window = thin_rust_alloc_probe::CurrentThreadWindow::open();
    for _ in 0..1000 {
        assert_eq!(
            set.match_literal("z/abcd", u64::MAX, &mut workspace)
                .unwrap()
                .indices,
            [0, 1]
        );
        assert!(set.match_literal("z/abcd", 0, &mut workspace).is_err());
    }
    assert_eq!(window.close().allocations, 0);
    assert_eq!(
        state.get().0,
        bytes,
        "execution retains the compilation owner"
    );
    drop(set);
    assert_eq!(state.get().0, 0);
    for limit in [bytes, bytes - 1, 0] {
        let result = CompiledGlobSet::compile_with_storage(
            patterns,
            Mode::Path,
            Budget {
                state: state.clone(),
                limit,
            },
        );
        if limit == bytes {
            assert!(result.is_ok());
        } else {
            assert!(matches!(
                result,
                Err(SetCompileError::Storage(StorageError::AdmissionFailed))
            ));
        }
        drop(result);
        assert_eq!(state.get().0, 0);
    }
    let one = CompiledGlob::compile(patterns[0], Mode::Path)
        .unwrap()
        .match_literal("z/abcd", u64::MAX)
        .unwrap()
        .work;
    for count in [1, 8, 64] {
        let patterns = vec![patterns[0]; count];
        let mut workspace = vec![0; count];
        let window = thin_rust_alloc_probe::CurrentThreadWindow::open();
        let set = CompiledGlobSet::compile(&patterns, Mode::Path).unwrap();
        let allocation = window.close();
        let window = thin_rust_alloc_probe::CurrentThreadWindow::open();
        let report = set
            .match_literal("z/abcd", u64::MAX, &mut workspace)
            .unwrap();
        let matching = window.close();
        assert_eq!(matching.allocations, 0);
        assert_eq!(report.indices.len(), count);
        assert!(report.indices.iter().copied().eq(0..count));
        assert_eq!(report.work, one * u64::try_from(count).unwrap());
        let _ = writeln!(
            std::io::stdout(),
            "glob set growth: patterns={count} work={} compilation_allocations={} compilation_bytes={} matching_allocations={}",
            report.work,
            allocation.allocations,
            allocation.requested_bytes,
            matching.allocations
        );
    }
    let mut previous_saved = 0;
    for scalars in [1, 8, 64, 512] {
        let prefix = "猫".repeat(scalars);
        let patterns = [
            format!("{prefix}/**/a*b/c"),
            format!("{prefix}/**/a*b/d"),
            format!("{prefix}/**/a*b/c"),
        ];
        let input = format!("{prefix}/axxx/y/ab/c");
        let set = CompiledGlobSet::compile(&patterns, Mode::Path).unwrap();
        let individual_work: u64 = patterns
            .iter()
            .map(|pattern| {
                CompiledGlob::compile(pattern, Mode::Path)
                    .unwrap()
                    .match_literal(&input, u64::MAX)
                    .unwrap()
                    .work
            })
            .sum();
        let mut workspace = [0; 3];
        let window = thin_rust_alloc_probe::CurrentThreadWindow::open();
        let report = set.match_literal(&input, u64::MAX, &mut workspace).unwrap();
        let matching = window.close();
        assert_eq!(report.indices, [0, 2]);
        assert_eq!(matching.allocations, 0);
        let saved = individual_work - report.work;
        assert!(saved > previous_saved);
        previous_saved = saved;
        let _ = writeln!(
            std::io::stdout(),
            "glob literal prefix: scalars={scalars} individual_work={individual_work} set_work={} matching_allocations={}",
            report.work,
            matching.allocations
        );
    }
}

type FixtureDirectory<'a> = (&'a str, &'a [thin_rust_glob::filesystem::Entry<'a>]);

struct EntryTree<'a>(&'a [FixtureDirectory<'a>]);

impl thin_rust_glob::filesystem::Source for EntryTree<'_> {
    type Error = std::io::Error;
    type Cursor<'a>
        = Entries<'a>
    where
        Self: 'a;

    fn open_directory(&mut self, relative: &str) -> Result<Self::Cursor<'_>, Self::Error> {
        self.0
            .iter()
            .find(|(path, _)| *path == relative)
            .map(|(_, entries)| Entries(entries.iter()))
            .ok_or_else(|| std::io::ErrorKind::NotFound.into())
    }
}

struct Entries<'a>(std::slice::Iter<'a, thin_rust_glob::filesystem::Entry<'a>>);

impl thin_rust_glob::filesystem::Directory for Entries<'_> {
    type Error = std::io::Error;

    fn next_entry(&mut self) -> Result<Option<thin_rust_glob::filesystem::Entry<'_>>, Self::Error> {
        Ok(self.0.next().copied())
    }
}

fn expansion_orders_paths_and_preserves_occurrences_under_one_budget() {
    use thin_rust_glob::filesystem::{
        Entry,
        EntryKind::{Directory, File},
        Failure, FileMatch,
    };
    let root = [
        Entry {
            name: "notes.txt",
            kind: File,
        },
        Entry {
            name: "src",
            kind: Directory,
        },
        Entry {
            name: ".dot.rs",
            kind: File,
        },
        Entry {
            name: "src",
            kind: Directory,
        },
    ];
    let src = [
        Entry {
            name: "b.rs",
            kind: File,
        },
        Entry {
            name: "a.rs",
            kind: File,
        },
        Entry {
            name: "a.rs",
            kind: File,
        },
    ];
    let directories = [("", root.as_slice()), ("src", src.as_slice())];
    let patterns = CompiledGlobSet::compile(&["**/*.rs", "src/*", "**/*.rs"], Mode::Path).unwrap();
    let state = Rc::new(Cell::new((0, 0)));
    let result = patterns
        .expand_files(
            &mut EntryTree(&directories),
            u64::MAX,
            Budget {
                limit: usize::MAX,
                state: state.clone(),
            },
        )
        .unwrap();
    let expected = [
        FileMatch {
            path: ".dot.rs",
            indices: &[0, 2],
        },
        FileMatch {
            path: "src/a.rs",
            indices: &[0, 1, 2],
        },
        FileMatch {
            path: "src/b.rs",
            indices: &[0, 1, 2],
        },
    ];
    assert!(result.files().eq(expected));
    let total = result.work();
    let (live, peak) = state.get();
    assert!(peak > live && live > 0);
    drop(result);
    assert_eq!(state.get().0, 0);
    let admitted = patterns
        .expand_files(
            &mut EntryTree(&directories),
            total,
            Budget {
                limit: peak,
                state: state.clone(),
            },
        )
        .unwrap();
    assert!(admitted.files().eq(expected));
    drop(admitted);
    let short = patterns
        .expand_files(&mut EntryTree(&directories), total - 1, Resident)
        .unwrap_err();
    assert_eq!(short.path(), "src/b.rs");
    assert!(matches!(short.failure(), Failure::Match(_)));
    let short = patterns
        .expand_files(
            &mut EntryTree(&directories),
            total,
            Budget {
                limit: peak - 1,
                state: state.clone(),
            },
        )
        .unwrap_err();
    assert!(matches!(
        short.failure(),
        Failure::Storage(StorageError::AdmissionFailed)
    ));
    drop(short);
    assert_eq!(state.get().0, 0);
}

fn expansion_refuses_a_late_source_fault_without_consuming_its_cause() {
    use thin_rust_glob::filesystem::{
        Entry,
        EntryKind::{Directory, File},
        Failure,
    };
    let root = [
        Entry {
            name: "a.rs",
            kind: File,
        },
        Entry {
            name: "later",
            kind: Directory,
        },
    ];
    let directories = [("", root.as_slice())];
    let patterns = CompiledGlobSet::compile(&["**"], Mode::Path).unwrap();
    let state = Rc::new(Cell::new((0, 0)));
    let error = patterns
        .expand_files(
            &mut EntryTree(&directories),
            u64::MAX,
            Budget {
                limit: usize::MAX,
                state: state.clone(),
            },
        )
        .unwrap_err();
    assert_eq!(error.path(), "later");
    assert!(matches!(error.failure(), Failure::Source(cause)
        if cause.kind() == std::io::ErrorKind::NotFound));
    assert_eq!(state.get().0, "later".len());
    drop(error);
    assert_eq!(state.get().0, 0);
    let complete = [("", root.as_slice()), ("later", &[] as &[Entry<'_>])];
    let result = patterns
        .expand_files(&mut EntryTree(&complete), u64::MAX, Resident)
        .unwrap();
    assert_eq!(result.files().len(), 1);
}

fn expansion_refuses_invalid_observations_but_not_neighbors() {
    use thin_rust_glob::filesystem::{Entry, EntryKind, Failure, FileMatch};
    let set = CompiledGlobSet::compile(&["**"], Mode::Path).unwrap();
    let ordinary = Entry {
        name: "file",
        kind: EntryKind::File,
    };
    let valid = [ordinary, ordinary];
    let directories = [("", valid.as_slice())];
    let complete = set
        .expand_files(&mut EntryTree(&directories), u64::MAX, Resident)
        .unwrap();
    assert!(complete.files().eq([FileMatch {
        path: "file",
        indices: &[0],
    }]));

    let text = CompiledGlobSet::compile(&["**"], Mode::Text).unwrap();
    let refused = text
        .expand_files(&mut EntryTree(&directories), u64::MAX, Resident)
        .unwrap_err();
    assert!(matches!(refused.failure(), Failure::TextMode));

    for name in ["", ".", "..", "a/b", "a\0b"] {
        let children = [ordinary, Entry { name, ..ordinary }];
        let refused = set
            .expand_files(&mut EntryTree(&[("", &children)]), u64::MAX, Resident)
            .unwrap_err();
        assert!(matches!(refused.failure(), Failure::Component));
        assert_eq!(refused.path(), "");
    }
    for kind in [EntryKind::Link, EntryKind::Other] {
        let children = [ordinary, Entry { name: "last", kind }];
        let refused = set
            .expand_files(&mut EntryTree(&[("", &children)]), u64::MAX, Resident)
            .unwrap_err();
        assert!(matches!(refused.failure(), Failure::Unsupported(actual) if *actual == kind));
        assert_eq!(refused.path(), "last");
    }
    let conflict = [
        ordinary,
        Entry {
            kind: EntryKind::Directory,
            ..ordinary
        },
    ];
    let refused = set
        .expand_files(&mut EntryTree(&[("", &conflict)]), u64::MAX, Resident)
        .unwrap_err();
    assert!(matches!(refused.failure(), Failure::ConflictingKind));
    assert_eq!(refused.path(), "file");
}

/// One compiled pattern decides and refuses without an allocation.
fn single_decisions_allocate_nothing() {
    let glob = CompiledGlob::compile("/a/*", Mode::Path).unwrap();
    let window = thin_rust_alloc_probe::CurrentThreadWindow::open();
    let mut matched = 0;
    for _ in 0..1000 {
        matched += usize::from(glob.match_literal("/a/猫", 1000).unwrap().matched);
        matched += usize::from(glob.match_literal("/a/b/c", 1000).unwrap().matched);
        assert!(glob.match_literal("/a/猫", 0).is_err());
    }
    let measured = window.close();
    assert_eq!(matched, 1000);
    assert_eq!(measured.allocations, 0);
}

/// Expansion allocates for its scratch and its results. The account sees every retained
/// byte, and dropping the result returns them all.
#[expect(
    clippy::disallowed_methods,
    reason = "the test prints its measurements to standard output"
)]
fn expansion_allocations_follow_the_files_found() {
    use thin_rust_glob::filesystem::{Entry, EntryKind::File};
    let set = CompiledGlobSet::compile(&["**/*.rs", "*.rs"], Mode::Path).unwrap();
    let mut out = std::io::stdout().lock();
    for (count, allocations, admitted) in [
        (0_usize, 1, 16),
        (1, 6, 472),
        (16, 30, 2384),
        (256, 286, 37904),
    ] {
        let names: Vec<String> = (0..count).map(|index| format!("f{index:04}.rs")).collect();
        let entries: Vec<Entry<'_>> = names
            .iter()
            .map(|name| Entry { name, kind: File })
            .collect();
        let state = Rc::new(Cell::new((0, 0)));
        let budget = Budget {
            limit: usize::MAX,
            state: state.clone(),
        };
        let tree = [("", entries.as_slice())];
        let window = thin_rust_alloc_probe::CurrentThreadWindow::open();
        let result = set
            .expand_files(&mut EntryTree(&tree), u64::MAX, budget)
            .unwrap();
        let measured = window.close();
        assert_eq!(result.files().count(), count);
        assert_eq!(measured.allocations, allocations);
        let (live, peak) = state.get();
        // The stated peaks follow the element layouts of a 64-bit target.
        if cfg!(target_pointer_width = "64") {
            assert_eq!(peak, admitted);
        }
        assert_eq!(usize::try_from(measured.retained_bytes).unwrap(), live);
        writeln!(
            out,
            "glob expansion: files={count} allocations={} requested={} admitted_peak={peak} retained={live}",
            measured.allocations, measured.requested_bytes
        )
        .unwrap();
        drop(result);
        assert_eq!(state.get().0, 0);
    }
}

thin_rust_testkit::harness_main!(
    grammar_and_path_boundaries,
    compiled_storage_is_admitted_retained_and_refunded,
    deterministic_work_refuses_at_the_exact_boundary,
    pathological_patterns_stay_within_the_stated_bound,
    greedy_checkpoints_agree_with_finite_denotation,
    ordered_sets_agree_with_individual_patterns,
    set_refusals_preserve_pattern_index_original_cause_and_exact_limits,
    set_admission_refunds_and_measured_growth_keep_matching_allocation_free,
    expansion_orders_paths_and_preserves_occurrences_under_one_budget,
    expansion_allocations_follow_the_files_found,
    single_decisions_allocate_nothing,
    expansion_refuses_a_late_source_fault_without_consuming_its_cause,
    expansion_refuses_invalid_observations_but_not_neighbors
);
