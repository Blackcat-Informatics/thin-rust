<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Date and time text

`thin-rust-time` reads and writes the date and time text of
[RFC 3339](https://www.rfc-editor.org/rfc/rfc3339) and holds the calendar
arithmetic that it needs. The only library dependency is
[thin-rust-error](error.md). The crate reads no clock, no locale and no time
zone database.

## Reading

| Form | Reader |
| --- | --- |
| `full-date` | `parse_date` |
| `full-time`, which has an offset | `parse_full_time` |
| `date-time` | `parse_date_time` |

The whole text must match the grammar of section 5.6. `T` and `Z` may be in
lower case. Years run from 0000 to 9999 in the Gregorian calendar, carried
back before its adoption. Hours run from 00 to 23, in a time and in an offset.
A fraction has one to nine digits. A longer one is refused, because a shorter
value would differ from the text.

The caller makes two choices:

- `Separator` admits `T` alone, or `T` and one space.
- `LeapSecond` admits a second of 60 on any day, or only on the last day of a
  month. Under both, the second must fall at 23:59:60 in UTC once the offset is
  applied, and the day is the day in UTC. A time that stands alone has no day,
  so the month-end policy refuses a second of 60 in it. The crate has no list
  of the leap seconds that took place.

The parsed value keeps the local fields and the offset, and not the separator,
the letter case or the trailing zeros of a fraction. `Z`
and `-00:00` both state that the local offset is unknown, and `+00:00` that UTC
is the reference, as [RFC 9557](https://www.rfc-editor.org/rfc/rfc9557) revises
section 4.3.

## Local forms belong to the adapter

A date and time without an offset names no instant, and RFC 3339 has no form
for it. `parse_date_time` and `parse_full_time` refuse it with `MissingOffset`
at the end of the text. They refuse omitted seconds as malformed.

TOML has local values and lets a writer omit the seconds. Its adapter owns
both. An adapter that completes a local value in order to validate it must:

- report the value as local, in the form in which it was written;
- discard the offset it added, and never return or store an instant computed
  from it;
- report a byte offset in the original text.

## Instants and writing

An `Instant` is Unix time with nanoseconds, within the years 0000 to 9999 in
UTC. An offset that moves a value outside those years is refused when the
instant is taken. Unix time has no value for a leap second: a second of 60
takes the seconds of the 23:59:59 before it and keeps its fraction.

The writer gives `YYYY-MM-DDTHH:MM:SS[.fraction]Z` in capitals. The fraction is
absent when it is zero and has no trailing zeros. Equal instants have equal
texts, and the writer never gives a second of 60. A buffer that is too short is
left unchanged.

## Refusals

A read reports the first fault from left to right with its byte offset. A field
outside its range is reported where the field begins, and a fault at the end of
the text at its length. A second of 60 that is not admitted is reported at the
seconds, after the offset has been read. The refusal of an instant or of an
output buffer has no offset.

## Acceptance

The tests read the examples of section 5.8 to instants computed by another
implementation. They compare the calendar with a count of every day from
0000-01-01 to 9999-12-31, move an instant across a day, a month and a year by
its offset, and refuse each local form. The portable example checks the same
bytes natively and in WebAssembly.
