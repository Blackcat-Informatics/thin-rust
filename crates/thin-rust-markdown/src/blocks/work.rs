// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A count of the bytes and entries that loops visit, kept in tests only.

#[cfg(test)]
std::thread_local! {
    pub(crate) static STEPS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

/// Records `count` visited bytes or entries.
#[cfg(test)]
pub(crate) fn step(count: usize) {
    STEPS.with(|steps| steps.set(steps.get() + count));
}

/// Records nothing outside tests.
#[cfg(not(test))]
pub(crate) fn step(_: usize) {}

#[cfg(test)]
mod tests {
    use core::fmt::Write as _;
    use std::string::String;

    use super::STEPS;
    use crate::{Limits, parse};

    /// A kind of source, the steps that twice its size may take beyond twice the
    /// steps, and the source of a size.
    type Growth<'f> = (&'static str, usize, &'f dyn Fn(usize) -> String);

    /// The counted steps to read a source.
    fn steps(source: &str) -> usize {
        let limits = Limits {
            length: usize::MAX,
            depth: usize::MAX,
            definitions: usize::MAX,
            nodes: usize::MAX,
        };
        STEPS.set(0);
        assert!(parse(source, limits, |_| None::<&str>).is_ok());
        STEPS.get()
    }

    /// INVARIANT: twice the input takes at most twice the counted steps. Twice as
    /// many different labels may take one fork more on each of the two walks of an
    /// insertion. The bits of a label bound the forks on a walk.
    #[test]
    fn work_is_linear_in_the_input() {
        let prefix = "\u{e9}".repeat(60);
        let numbered = |prefix: &str, n: usize| {
            (0..n).fold(String::new(), |mut out, i| {
                assert!(writeln!(out, "[{prefix}{i:04}]: /u").is_ok());
                out
            })
        };
        let sources: [Growth<'_>; 8] = [
            ("different definitions", 400, &|n| numbered("", n)),
            (
                "different definitions with a long common start",
                400,
                &|n| numbered(&prefix, n),
            ),
            ("one definition repeated", 16, &|n| {
                "[a]: /u 't'\n".repeat(n)
            }),
            ("definitions without their titles' ends", 16, &|n| {
                "[a]: /u\n'\n\n".repeat(n)
            }),
            ("table rows", 16, &|n| {
                String::from("a|b\n-|-\n") + &"c|d\\||\n".repeat(n)
            }),
            ("rows that delimit nothing", 16, &|n| {
                "-|-|-\n-|-\n".repeat(n)
            }),
            ("lists at a fixed depth", 16, &|n| {
                "- - - - a\n        b\n\n        c\n".repeat(n)
            }),
            ("lists that deepen in one line", 16, &|n| {
                "- ".repeat(n) + "a"
            }),
        ];
        for (name, more, source) in sources {
            let (once, twice) = (steps(&source(100)), steps(&source(200)));
            assert!(
                once > 0 && twice <= 2 * once + more,
                "{name}: {once} steps became {twice}"
            );
        }
    }
}
