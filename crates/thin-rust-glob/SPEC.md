<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Compiled glob language

`purrdf-glob-v2` matches an entire UTF-8 surface, case-sensitively and without
normalization. `?` consumes one Unicode scalar; `*` consumes zero or more.
Brackets contain scalar members and inclusive scalar ranges. Leading `!` or `^`
negates a class. A first or final hyphen is literal. Backslash quotes exactly the
next scalar, inside or outside a class. An empty/unclosed class, reversed range,
trailing escape, named POSIX class or unescaped brace outside a class is a typed
syntax refusal at an original pattern byte offset. A pattern reports its first refusal in
left-to-right scan order. A trailing escape is reported at its backslash. An empty or
unclosed class is reported at its opening bracket, except that a range whose upper scalar
is missing is reported where that scalar is expected. A named class is reported at its
inner `[:`, wherever a member or a range's upper scalar begins. A reversed range is
reported at the first byte of its lower scalar, which is its backslash when quoted. An
unescaped brace is reported at the brace. Quote a closing bracket to include it.
Other punctuation is literal. This language does not claim POSIX conformance.

Text mode treats slash as ordinary text and collapses consecutive stars.
Path mode uses only `/` as separator; a backslash never becomes a separator.
Literal separators are retained, including leading, trailing and repeated ones.
Ordinary stars, question marks and classes never consume a slash. A star can match
an empty component; a question mark or class always consumes one scalar.
No special dotfile rule exists.

In path mode, exactly two unescaped stars occupying an entire component are recursive.
`**/` consumes zero or more complete components, each ending with a slash;
terminal `**` consumes any remaining suffix, including empty. Thus `a/**/b`
matches `a/b` and `a//b`, `a/**` matches `a/` but not `a`, and `**/` matches
empty text. `a/` does not match `a`; `a/b` does not match `a//b`.
Every other run of unescaped stars has ordinary star semantics, so `a**b` is
equivalent to `a*b`, and `***` cannot cross a path separator. Quoted slashes are
literal separators too, including after a recursive component.

Compilation validates/counts before admitting exactly sized token/range arrays.
Each class is sorted and merged in place, then tested by a binary search over its
ascending, disjoint scalar ranges. Compilation takes at most `O(P log P)` time for `P` pattern
bytes, with linear owned storage and no alternative expansion.
The plan owns its initially empty admission account; copied input text is not
retained. Failed compilation destroys buffers before refunding admission.
Successful plans retain admission until destruction. No sharing or deep clone is
implied by this uniquely owned plan.

Execution uses constant workspace and allocates nothing. Separate checkpoints
retain a component star and a directory globstar: a later component failure can
retry the next directory even after the inner star has matched. Execution can
rescan suffixes; this is not a claim of linear running time. One work unit is
charged before each token/end dispatch, each class-membership predicate attempted,
and each scalar consumed while retrying either checkpoint. A refused
unit reports the input byte offset, consumed work and original allowance; no
partial match decision is returned. Even an empty pattern/input needs its end
dispatch. For a pattern of `P` scalars and an input of `N` scalars, a decision
consumes at most `2(P + 1)(N + 1)(S + 1) + N` units. `S` is the number of slashes
in the input in path mode and zero in text mode. A star checkpoint only advances,
so one directory attempt makes at most `N` star retries. A directory checkpoint
advances past one slash for each retry. An attempt costs at most two units for each
token and one for the end, and each star retry costs one more. The final `N`
covers the scalars that directory retries consume. A set decision consumes at most
the sum of its patterns' bounds. `u64::MAX` permits every representable work count, and the next unit
still refuses. Repeated decisions have identical work under identical inputs.

Matching reads the input text verbatim: no case folding, normalization or
percent decoding is performed.

## Ordered pattern sets

A compiled set uses the same language and one mode for every source pattern.
It retains source order and duplicate occurrences. Matching returns every matching
source index in order, rather than a chosen winner or a deduplicated pattern.
An empty set returns no indices and consumes no work.

Compilation validates every pattern before allocating flat token, range and
program-descriptor arrays under one initially empty admission account. Each
descriptor includes its token boundary and the token count and UTF-8 byte extent
of its common leading literal run with the preceding source occurrence. Literal
characters and path separators can share; every wildcard and class ends the run. A pattern
failure retains its original index and compiler cause; combined storage failure
retains its native cause without inventing a responsible pattern. Arrays die
before their account is refunded. No source text or separately owned single-pattern
plans are retained. Storage grows linearly with total pattern size and count.

The caller supplies an index workspace with at least one slot per source pattern.
Insufficient workspace refuses before execution. Matching allocates nothing and
uses constant internal workspace beyond that caller-owned output. Patterns execute
in source order through the same matcher, with one shared work meter. Each call
retains only the preceding program's verified leading literal progress, frozen
before the first wildcard or class. A whole-pattern failure after that point
does not invalidate its verified prefix. A failure inside the common run rejects
the next program; otherwise execution resumes at its common run's token and byte
positions with empty retry checkpoints over the original input.

Each cached prefix decision costs one unit before reuse: a cached failure uses
the original mismatch byte offset, and a successful reuse uses the common run's
ending byte offset. Remaining token dispatches, predicates and retries use the
single-pattern work law above. Programs without a shared literal prefix execute
normally. Every source occurrence therefore costs at least one unit. Successful
set work can be less than the sum of individual decisions. Exhaustion retains the responsible pattern index, original
input offset, aggregate consumed work and original aggregate allowance. No report
is returned on refusal; workspace contents then remain scratch, not a partial answer.
The immutable set can be reused after any execution refusal.

Programs occupy flat storage and share only adjacent leading literal decisions.
No wildcard state, non-adjacent transition sharing, throughput improvement or
linear-time matching guarantee is claimed.

Version 2 retains the version 1 matching language and single-pattern work law.
Its set execution law changes deterministic work totals and exact refusal points;
work totals can decrease when adjacent source occurrences share literal progress.

## Contained filesystem expansion

`CompiledGlobSet::expand_files` accepts a path-mode set and an explicit
directory source. The source opens the root with an empty relative path and
pulls one direct child at a time. Every name must be exact UTF-8, nonempty, and
contain neither slash nor a null character. The components `.` and `..` are
not children. The source must classify the entry itself without following links
and distinguish completed enumeration from a source failure.

Visit directories depth first and order siblings by their original UTF-8
bytes. Only regular files are eligible to match. Their exact root-relative
paths use one slash between components, including in the presence of dotfiles
or Unicode names. Identical observations of a path and kind collapse after
reading them, and disagreement about a path's kind refuses the expansion.
Distinct paths stay distinct even if they name the same hard-linked file.
Links and other kinds refuse, even if a pattern would not match their names.
No file contents are read.

Charge one work unit before each directory open and each cursor read, including
the final read that returns no child. One meter covers all these operations and
the ordered matcher, with the same pattern charges as a standalone match.
Work units count these logical operations, not byte comparisons during sorting
or host kernel calls. Core traversal scratch, path text, and results use a
dedicated admission account. A source owns its own
cursor and any host resources. Work, storage, source, and invalid-entry refusals
return no completed result.
