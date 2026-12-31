// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A count of the work done, for the tests of its growth. Outside the unit
//! tests the count does not exist and each call compiles to nothing.

#[cfg(not(test))]
#[inline]
pub(crate) const fn count(_steps: usize) {}

#[cfg(test)]
pub(crate) use counted::{count, measure};

#[cfg(test)]
mod counted {
    extern crate std;

    use std::cell::Cell;

    std::thread_local! {
        static STEPS: Cell<usize> = const { Cell::new(0) };
    }

    /// Add `steps` to the count of this thread.
    pub(crate) fn count(steps: usize) {
        STEPS.with(|total| total.set(total.get() + steps));
    }

    /// Run `work` and give the steps that it counted on this thread.
    pub(crate) fn measure(work: impl FnOnce()) -> usize {
        STEPS.with(|total| total.set(0));
        work();
        STEPS.with(Cell::get)
    }
}

#[cfg(test)]
mod tests {
    use super::measure;
    use crate::{Event, Form, ReadLimits, ReadScratch, Reader, ScalarKind, WriteLimits, Writer};
    use alloc::{format, string::String};
    use core::fmt::Write;

    /// The steps for one byte that the code allows, as the section Automatic of
    /// `OPTIMIZATIONS.md` derives them. The same number is the fixed part. The
    /// bytes are those of the input of a reader, or those of the output of a writer
    /// with the source text of a refused event.
    const STEPS: usize = 67;

    const READ: ReadLimits = ReadLimits {
        input_bytes: u64::MAX,
        scalar_bytes: u64::MAX,
        depth: u64::MAX,
        events: u64::MAX,
        retained_bytes: u64::MAX,
    };
    const WRITE: WriteLimits = WriteLimits {
        depth: u64::MAX,
        events: u64::MAX,
        retained_bytes: u64::MAX,
        output_bytes: u64::MAX,
    };

    const COUNT: usize = 4000;

    /// Documents of which each line has a name of its own.
    fn numbered_documents() -> [String; 6] {
        let shared = "k".repeat(500);
        let mut documents = [const { String::new() }; 6];
        let [keys, tables, prefixed, extending, escaped, elements] = &mut documents;
        for i in 0..COUNT {
            writeln!(keys, "k{i} = 1").unwrap();
            writeln!(tables, "[t.k{i}]").unwrap();
            writeln!(escaped, "\"\\n{i}\\t\" = 1").unwrap();
        }
        // Each element frees the names of the one before, which have other lengths.
        for i in 0..COUNT {
            let long = "e".repeat(i % 40);
            writeln!(elements, "[[t]]\ne{long}.k{i} = 1\n\"\" = 1").unwrap();
        }
        for i in 0..100 {
            writeln!(prefixed, "{shared}{i} = 1").unwrap();
        }
        for i in 0..60 {
            writeln!(extending, "{} = 1", "a".repeat(60 - i)).unwrap();
        }
        documents
    }

    /// INVARIANT: the work of the reader and the writer is within a fixed number
    /// of steps for each byte. A search through earlier names, a second scan of
    /// a key or a walk over open containers would break it on these documents.
    #[test]
    fn work_stays_in_proportion_to_the_bytes() {
        let [keys, tables, prefixed, extending, escaped, elements] = numbered_documents();
        let documents = [
            ("many keys", keys),
            ("many tables", tables),
            ("table elements", "[[t]]\na.b = 1\n".repeat(COUNT)),
            ("elements with names of many lengths", elements),
            ("long dotted key", format!("{}k = 1", "k.".repeat(COUNT))),
            ("keys with one long prefix", prefixed),
            (
                // Each name is longer than the next, and one short name comes
                // after them in each table.
                "names that extend one another",
                extending,
            ),
            ("escaped names", escaped),
            ("array elements", format!("a = [{}]", "1,".repeat(COUNT))),
            (
                "inline tables",
                format!("a = [{}]", "{b.c=1,d=2},".repeat(COUNT)),
            ),
            (
                "deep arrays",
                format!("a = {}{}", "[".repeat(COUNT), "]".repeat(COUNT)),
            ),
            (
                "deep inline tables",
                format!("a = {}1{}", "{a=".repeat(COUNT), "}".repeat(COUNT)),
            ),
            ("tabs and runs", format!("a = \"{}\"", "\tb".repeat(COUNT))),
            (
                "quotes",
                format!("a = \"\"\"{}b\"\"\"", "b\"\"".repeat(COUNT)),
            ),
            ("blank lines", "\n \r\n".repeat(COUNT)),
            ("comments", "#c\n".repeat(COUNT)),
        ];
        for (name, document) in &documents {
            let steps = measure(|| {
                let mut reader = Reader::new(document.as_bytes(), READ);
                while reader.next_event().expect(name).is_some() {}
            });
            check(name, steps, document.len());

            // An error at the end adds the search for its place.
            let mut damaged = document.clone().into_bytes();
            damaged.push(0xff);
            let steps = measure(|| {
                let mut reader = Reader::new(&damaged, READ);
                while let Ok(Some(_)) = reader.next_event() {}
                assert!(reader.next_event().is_err(), "{name}");
            });
            check(name, steps, damaged.len());

            let mut events = alloc::vec::Vec::new();
            let mut reader = Reader::new(document.as_bytes(), READ);
            while let Some(located) = reader.next_event().expect(name) {
                events.push(located.event);
            }
            let mut out = String::new();
            let steps = measure(|| {
                let mut writer = Writer::new(&mut out, WRITE);
                for &event in &events {
                    writer.event(event).expect(name);
                }
                writer.finish().expect(name);
            });
            check(name, steps, out.len());
        }
    }

    fn check(name: &str, steps: usize, bytes: usize) {
        let mut found = String::new();
        write!(found, "{name}: {steps} steps for {bytes} bytes").expect("a string takes text");
        assert!(steps >= bytes, "the count misses work: {found}");
        assert!(steps <= STEPS * bytes + STEPS, "{found}");
    }

    /// INVARIANT: a document pays for its own bytes and not for the names that an earlier
    /// document left in the storage, here freed names of many lengths.
    #[test]
    fn earlier_names_add_no_work_to_the_next_document() {
        let mut document = String::from("[[a]]\n");
        for length in (1..2000).step_by(3) {
            writeln!(document, "{} = 1", "k".repeat(length)).unwrap();
        }
        document.push_str(&"[[a]]\nb = 1\n".repeat(COUNT));
        let mut scratch = ReadScratch::new();
        for (name, text) in [("many lengths", document.as_str()), ("small", "a = 1")] {
            let storage = core::mem::take(&mut scratch);
            let steps = measure(|| {
                let mut reader = Reader::new_in(text.as_bytes(), READ, storage);
                while reader.next_event().expect(name).is_some() {}
                scratch = reader.into_scratch();
            });
            check(name, steps, text.len());
        }
    }

    /// INVARIANT: a refused event costs work in proportion to its own text, which
    /// the writer checks before the limits, and a later call does no work.
    #[test]
    fn a_refused_event_costs_its_source_text() {
        let limits = WriteLimits {
            output_bytes: 10,
            ..WRITE
        };
        let comment = format!("#{}", "c".repeat(4000));
        let tabs = format!("#{}", "\tc".repeat(2000));
        let string = format!("\"{}\"", "\\n".repeat(2000));
        let digits = "1".repeat(4000);
        let name = format!("\"{}\"", "\\tk".repeat(1000));
        let key = Event::KeySegment {
            form: Form::Bare,
            source: "k",
        };
        let scalar = |kind, source| Event::Scalar { kind, source };
        let cases: [(&[Event<'_>], Event<'_>, &str); 5] = [
            (&[], Event::Comment(&comment), &comment),
            (&[], Event::Comment(&tabs), &tabs),
            (
                &[Event::KeyValue, key],
                scalar(ScalarKind::BasicString, &string),
                &string,
            ),
            (
                &[Event::KeyValue, key],
                scalar(ScalarKind::Integer, &digits),
                &digits,
            ),
            (
                &[Event::KeyValue],
                Event::KeySegment {
                    form: Form::Basic,
                    source: &name,
                },
                &name,
            ),
        ];
        for (before, refused, source) in cases {
            let mut out = String::new();
            let mut writer = Writer::new(&mut out, limits);
            let mut first = Ok(());
            let steps = measure(|| {
                for &event in before {
                    writer.event(event).expect("the limit admits it");
                }
                first = writer.event(refused);
            });
            assert!(first.is_err());
            assert_eq!(measure(|| assert_eq!(writer.event(refused), first)), 0);
            check("refused", steps, out.len() + source.len());
        }
    }

    /// INVARIANT: the steps for an escape run in a spelling helper do not grow
    /// with the text that is still to come.
    #[test]
    fn spelling_reads_each_run_once() {
        let text = "a\u{7f}".repeat(4000);
        let mut out = String::new();
        let steps = measure(|| crate::push_string(&mut out, &text));
        check("deletes", steps, text.len());
        assert_eq!(out.len(), 2 + 7 * 4000);
    }
}
