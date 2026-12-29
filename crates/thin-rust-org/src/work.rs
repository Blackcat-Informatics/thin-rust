// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A count of the bytes and entries that loops visit, and the tests of its growth
//! with the source. The module is compiled for tests alone.

std::thread_local! {
    pub(crate) static STEPS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

/// Records `count` visited bytes or entries.
pub(crate) fn visited(count: usize) {
    STEPS.set(STEPS.get() + count);
}

#[cfg(test)]
mod tests {
    use core::fmt::Write as _;
    use std::{format, string::String};

    use super::STEPS;
    use crate::{Limits, parse};

    /// The source of a size.
    type Source<'f> = (&'static str, &'f dyn Fn(usize) -> String);

    /// The counted steps to read a source.
    fn steps(source: &str) -> usize {
        let limits = Limits {
            length: usize::MAX,
            occurrences: usize::MAX,
            level: usize::MAX,
            task_words: 1,
            task_word_length: 4,
        };
        STEPS.set(0);
        assert!(parse(source, &["TODO"], limits).is_ok());
        STEPS.get()
    }

    /// INVARIANT: twice the input takes at most twice the counted steps. Every
    /// line that the reader visits is counted each time, so an opener that
    /// searches the rest of the source again shows here.
    #[test]
    fn work_is_linear_in_the_input() {
        let sources: [Source<'_>; 11] = [
            ("unclosed drawers", &|n| ":a:\n".repeat(n)),
            ("unclosed property drawers", &|n| {
                "* h\n:PROPERTIES:\n".repeat(n)
            }),
            ("unclosed blocks", &|n| "#+begin_a\n".repeat(n)),
            ("unclosed dynamic blocks", &|n| "#+begin: a\n".repeat(n)),
            ("unclosed blocks in a drawer", &|n| {
                format!(":_:\n{}:end:\n{0}#+end_a\n", "#+begin_a\n".repeat(n))
            }),
            ("borders without a second one", &|n| {
                String::from("+-+\n") + &"| a\n".repeat(n)
            }),
            ("unclosed brackets", &|n| "[[a][".repeat(n)),
            ("unclosed descriptions before a link", &|n| {
                "[[a][".repeat(n) + "]]"
            }),
            ("unclosed citations", &|n| "[cite:@a [cite/x".repeat(n)),
            ("unclosed dates", &|n| "<2026-01-02 [2026-01-02 ".repeat(n)),
            ("tags and blanks", &|n| {
                format!("* {}:{}", " x".repeat(n), "a:".repeat(n))
            }),
        ];
        for (name, source) in sources {
            let (once, twice) = (steps(&source(100)), steps(&source(200)));
            assert!(
                once > 0 && twice <= 2 * once + 64,
                "{name}: {once} steps became {twice}"
            );
        }
    }

    /// INVARIANT: the end lines of blocks are sorted by name, so twice the names
    /// take a little more than twice the counted steps, and never the four times
    /// of a search through all of them.
    #[test]
    fn block_names_add_no_more_than_a_sort() {
        let names = |n: usize| {
            (0..n).fold(String::new(), |mut out, i| {
                assert!(write!(out, "#+begin_n{i:04}\n#+end_m{i:04}\n").is_ok());
                out
            })
        };
        let (once, twice) = (steps(&names(100)), steps(&names(200)));
        assert!(
            once > 0 && twice <= 2 * once + once / 2,
            "{once} steps became {twice}"
        );
    }
}
