// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A bounded line edit script and a byte window for binary data.
use super::{Difference, Settings};
use std::fmt::{self, Write};

const EDITS: usize = 48;
const WIDTH: usize = 2 * EDITS + 3;
const CENTER: usize = EDITS + 1;
const WINDOW: usize = 8192;
const TRUNCATED: &str = "\n... [truncated]\n";

struct Output {
    text: String,
    remaining: usize,
    cut: bool,
}
impl Write for Output {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if s.len() > self.remaining {
            self.text
                .push_str(s.split_at(s.floor_char_boundary(self.remaining)).0);
            self.remaining = 0;
            self.cut = true;
            return Err(fmt::Error);
        }
        self.text.push_str(s);
        self.remaining -= s.len();
        Ok(())
    }
}

pub(super) fn annotate(detail: &str, diagnostic: &str, limit: usize) -> String {
    let mut out = Output {
        text: String::new(),
        remaining: limit - TRUNCATED.len(),
        cut: false,
    };
    if write!(out, "{detail}\n{diagnostic}").is_err() {
        out.text.push_str(TRUNCATED);
    }
    out.text
}

pub(super) fn render(
    settings: &Settings<'_>,
    old: &[u8],
    new: &[u8],
    d: Difference,
    start: usize,
) -> String {
    let mut out = Output {
        text: String::new(),
        remaining: settings.limit - TRUNCATED.len(),
        cut: false,
    };
    let before = &new[..d.offset];
    let line = before.split(|&byte| byte == b'\n').count();
    let column = before.len() + 1
        - before
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1);
    let _ = write!(out, "{}", settings.name);
    if let Some(s) = settings.suffix {
        let _ = write!(out, "@{s}");
    }
    let _ = writeln!(
        out,
        ": byte {}, line {line}, byte column {column} (expected {} bytes, actual {})",
        d.offset, d.expected, d.actual
    );
    let skip = (d.offset - start).saturating_sub(WINDOW);
    let old = &old[skip..];
    let start = start + skip;
    let left = &old[..old.len().min(d.offset - start + WINDOW)];
    let right = &new[start..new.len().min(d.offset + WINDOW)];
    let mut bounded = start > 0 || left.len() < d.expected || right.len() < d.actual;
    // A clipped line could hide the change or falsely suggest a missing
    // newline. Fall back to the exact byte window for oversized lines.
    let at = d.offset - start;
    let complete = |bytes: &[u8], total| {
        let begin = if start == 0 {
            0
        } else {
            thin_rust_byte_search::find_byte(&bytes[..at], b'\n')? + 1
        };
        let end = if start + bytes.len() == total {
            bytes.len()
        } else {
            at + bytes[at..].iter().rposition(|&b| b == b'\n')? + 1
        };
        Some(begin..end)
    };
    if !settings.binary
        && let (Some(l), Some(r)) = (complete(left, d.expected), complete(right, d.actual))
        && let (Ok(a), Ok(b)) = (str::from_utf8(&left[l]), str::from_utf8(&right[r]))
        && a.lines()
            .chain(b.lines())
            .all(|line| line.len() <= out.remaining / 8)
    {
        bounded |= lines(&mut out, a, b, settings.context.min(32));
    } else {
        for (label, bytes) in [("-", left), ("+", right)] {
            let lo = at.saturating_sub(16);
            let hi = bytes.len().min(at + 16);
            let _ = writeln!(out, "{label} base offset {}", start + lo);
            let _ = crate::text::write_hex_dump(&mut out, &bytes[lo..hi]);
            bounded |= lo > 0 || hi < bytes.len();
        }
    }
    if out.cut || bounded {
        out.text.push_str(TRUNCATED);
    }
    out.text
}

fn show(out: &mut Output, tag: char, line: &str) {
    let body = line.strip_suffix('\n').unwrap_or(line);
    let _ = writeln!(out, "{tag} {body:?}");
    if !line.ends_with('\n') {
        let _ = writeln!(out, "\\ no final newline");
    }
}

fn lines(out: &mut Output, a: &str, b: &str, context: usize) -> bool {
    let a: Vec<_> = a.split_inclusive('\n').collect();
    let b: Vec<_> = b.split_inclusive('\n').collect();
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suffix = a[prefix..]
        .iter()
        .rev()
        .zip(b[prefix..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    for line in &a[prefix.saturating_sub(context)..prefix] {
        show(out, ' ', line);
    }
    let old = &a[prefix..a.len() - suffix];
    let new = &b[prefix..b.len() - suffix];
    let Some(script) = edits(old, new) else {
        for (tag, rows) in [('-', old), ('+', new)] {
            for row in rows.iter().take(context + 1) {
                show(out, tag, row);
            }
        }
        return true;
    };
    for (tag, row) in script.into_iter().rev() {
        show(out, tag, row);
        if out.cut {
            return true;
        }
    }
    for line in a[a.len() - suffix..].iter().take(context) {
        show(out, ' ', line);
    }
    prefix > context || suffix > context
}

// Myers' furthest reaching x on each diagonal k = x - y. Only the
// small edit budget bounds the trace, even on unrelated inputs.
fn edits<'a>(a: &[&'a str], b: &[&'a str]) -> Option<Vec<(char, &'a str)>> {
    let mut frontier = [0usize; WIDTH];
    let mut trace = Vec::new();
    for depth in 0..=EDITS {
        for k in (CENTER - depth..=CENTER + depth).step_by(2) {
            let down = vertical(&frontier, k, depth);
            let mut x = if down {
                frontier[k + 1]
            } else {
                frontier[k - 1] + 1
            };
            let mut y = x + CENTER - k;
            while x < a.len() && y < b.len() && a[x] == b[y] {
                x += 1;
                y += 1;
            }
            frontier[k] = x;
            if x == a.len() && y == b.len() {
                let mut script = Vec::new();
                for (index, previous) in trace.iter().enumerate().rev() {
                    let diag = x + CENTER - y;
                    let insert = vertical(previous, diag, index + 1);
                    let prev = if insert { diag + 1 } else { diag - 1 };
                    let from = previous[prev];
                    while x > from && y > from + CENTER - prev {
                        x -= 1;
                        y -= 1;
                        script.push((' ', a[x]));
                    }
                    if insert {
                        y -= 1;
                        script.push(('+', b[y]));
                    } else {
                        x -= 1;
                        script.push(('-', a[x]));
                    }
                }
                return Some(script);
            }
        }
        trace.push(frontier);
    }
    None
}
fn vertical(frontier: &[usize; WIDTH], k: usize, depth: usize) -> bool {
    k == CENTER - depth || (k != CENTER + depth && frontier[k - 1] < frontier[k + 1])
}
