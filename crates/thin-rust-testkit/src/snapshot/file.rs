// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Filesystem checks and explicit review capture.
use super::{Comparison, Error, Settings};
use crate::vectors::sha256_hex;
use std::borrow::Cow;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::panic::Location;
use std::path::{Path, PathBuf};

/// Accept one portable snapshot identifier. It cannot introduce a directory.
#[must_use]
pub fn valid_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default();
    if stem.is_empty() || name.ends_with('.') || name.len() > 240 {
        return false;
    }
    !(["aux", "con", "nul", "prn"]
        .iter()
        .any(|s| stem.eq_ignore_ascii_case(s))
        || stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()
            && ["com", "lpt"]
                .iter()
                .any(|s| stem.as_bytes()[..3].eq_ignore_ascii_case(s.as_bytes())))
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'@'))
}

pub(super) fn path(settings: &Settings<'_>, root: &Path) -> Result<PathBuf, Error> {
    let name = match settings.suffix {
        Some(s) if valid_name(s) && valid_name(settings.name) => {
            Cow::Owned(format!("{}@{s}", settings.name))
        }
        Some(_) => return Err(Error::Invalid("invalid snapshot name or suffix")),
        None => Cow::Borrowed(settings.name),
    };
    if !valid_name(&name) {
        return Err(Error::Invalid("invalid snapshot name"));
    }
    let mut path = PathBuf::with_capacity(root.as_os_str().len() + name.len() + 18);
    path.push(root);
    path.push("tests/snapshots");
    path.push(&*name);
    Ok(path)
}

#[track_caller]
pub(super) fn check(settings: &Settings<'_>, root: &Path, actual: &[u8]) -> Result<(), Error> {
    let path = path(settings, root)?;
    let map = |e| Error::File(path.clone(), e);
    let mut file = match File::open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            capture(&path, None, actual, Location::caller()).map_err(map)?;
            return Err(map(e));
        }
        Err(e) => return Err(map(e)),
    };
    let mut comparison = Comparison::new(actual);
    io::copy(&mut file, &mut comparison).map_err(map)?;
    let Err(mut d) = comparison.finish() else {
        return Ok(());
    };
    // The stream is the reference and the resident side the produced value.
    std::mem::swap(&mut d.expected, &mut d.actual);
    capture(&path, Some(&mut file), actual, Location::caller()).map_err(map)?;
    let mut buf = [0; 8192];
    let start = d.offset.saturating_sub(buf.len() / 2);
    file.seek(SeekFrom::Start(start as u64)).map_err(map)?;
    let window = &mut buf[..(d.expected - start).min(8192)];
    file.read_exact(window).map_err(map)?;
    Err(settings.mismatch(window, actual, d, start))
}

/// Digest approved bytes without holding a second fixture in memory.
///
/// # Errors
/// Returns the first read error.
pub fn digest(reader: &mut File) -> io::Result<String> {
    let mut sha = thin_rust_sha2::Sha256::new();
    let mut buf = [0; 8192];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            return Ok(thin_rust_hex::encode(&sha.finalize()));
        }
        sha.update(&buf[..n]);
    }
}

fn capture(
    path: &Path,
    baseline: Option<&mut File>,
    actual: &[u8],
    location: &Location<'_>,
) -> io::Result<()> {
    let Some(dir) = std::env::var_os("THIN_SNAP_CAPTURE") else {
        return Ok(());
    };
    let dir = PathBuf::from(dir);
    let root = fs::read_to_string(dir.join("root"))?;
    let relative = path
        .strip_prefix(root)
        .map_err(|_error| io::Error::other("snapshot outside review workspace"))?;
    let relative = relative
        .to_str()
        .ok_or_else(|| io::Error::other("review requires a UTF-8 relative path"))?;
    if relative.contains(['\n', '\r']) {
        return Err(io::Error::other("newline in fixture path"));
    }
    let original = if let Some(file) = baseline {
        file.rewind()?;
        digest(file)?
    } else {
        "missing".to_owned()
    };
    let thread = std::thread::current();
    let source = format!("{:?} at {location:?}", thread.name().unwrap_or("unnamed"));
    let id = sha256_hex(relative.as_bytes());
    let entry = dir.join(&id);
    let mut file = match File::create_new(&entry) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            File::create_new(dir.join(format!("{id}.conflict")))?;
            return Err(io::Error::other(
                "duplicate snapshot target in capture session",
            ));
        }
        Err(e) => return Err(e),
    };
    writeln!(
        file,
        "{relative}\n{original}\n{}\n{source}",
        sha256_hex(actual)
    )?;
    file.write_all(actual)?;
    file.flush()
}
