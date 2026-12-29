<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-time

Date and time as [RFC 3339](https://www.rfc-editor.org/rfc/rfc3339): read a
date, a time with its offset or both, write an instant in one UTC spelling,
and count days in the Gregorian calendar over the years 0000 to 9999. The
caller chooses the separator and where a leap second may stand. A refused
text names the byte offset of the fault.

The only dependency is `thin-rust-error`. The crate links `core` only,
allocates nothing and builds for `wasm32-unknown-unknown`. It reads no clock
and holds no time zone database.

```toml
[dependencies]
thin-rust-time = "0.1.0"
```

## Example

```rust
use thin_rust_time::{
    Date, DateTime, Instant, LeapSecond, Separator, TimeError, parse_date_time,
};

let read = |text| parse_date_time(text, Separator::Rfc3339, LeapSecond::MonthEnd);

let instant = read("1996-12-19T16:39:57-08:00").and_then(DateTime::instant).expect("a valid text");
let mut out = [0; Instant::MAX_TEXT_LEN];
let written = instant.format_to_slice(&mut out).expect("room for every text");
assert_eq!(&out[..written], b"1996-12-20T00:39:57Z");

// A local value names no instant, so it is refused.
assert_eq!(read("1979-05-27T07:32:00"), Err(TimeError::MissingOffset { offset: 19 }));

assert_eq!(Date::new(1900, 2, 29), None);
assert_eq!(Date::new(1970, 3, 1).map(Date::days_since_epoch), Some(59));
```

## What it reads and writes

| Job | Items |
| --- | --- |
| Read text | `parse_date`, `parse_full_time`, `parse_date_time` |
| Choose what is admitted | `Separator`, `LeapSecond` |
| Take the parts as written | `DateTime`, `FullTime`, `Date`, `TimeOfDay`, `Offset` |
| Get and write an instant | `DateTime::instant`, `Instant` |
| Count days | `Date::days_since_epoch`, `Date::from_days`, `days_in_month`, `is_leap_year` |

An `Instant` is Unix time, which has no value for a leap second. A second of
60 takes the seconds of the 23:59:59 before it and keeps its fraction. Read
`DateTime::time` to see the second as written. A fraction has at most nine
digits: a longer one is refused and never cut.

The [time contract](https://github.com/Blackcat-Informatics/thin-rust/blob/main/docs/contracts/time.md)
gives every rule, with the local forms that a format adapter completes.
