// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The host owns capture and approval. The command never runs saved commands.
use std::error::Error;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode};
use thin_rust_testkit::snapshot::{Settings, Storage, valid_name};
use thin_rust_testkit::vectors::sha256_hex;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const USAGE: &str = "cargo thin-snap test|verify -- COMMAND [ARGS...] | pending | review [-- COMMAND [ARGS...]] | inventory --complete FILE | discard | accept NAME | reject NAME | import FILE NAME";
const CAPTURE: &str = "THIN_SNAP_CAPTURE";

struct Candidate {
    record: PathBuf,
    target: PathBuf,
    original: String,
    source: String,
    bytes: Vec<u8>,
}

fn regular(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() => fs::read(path).map(Some),
        Ok(_) => Err(io::Error::other(format!(
            "expected regular file {}",
            path.display()
        ))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn directory(path: &Path, create: bool) -> Result<()> {
    if create {
        match fs::create_dir(path) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    if !path.symlink_metadata()?.is_dir() {
        return Err(format!("expected directory {}", path.display()).into());
    }
    Ok(())
}

// Resolve only existing package roots and plain directories below this checkout.
fn destination(path: &Path, create: bool) -> Result<()> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("missing snapshot name")?;
    let parent = path.parent().ok_or("missing snapshot parent")?;
    let package = parent
        .parent()
        .and_then(Path::parent)
        .ok_or("missing package")?;
    if !valid_name(name)
        || !parent.ends_with("tests/snapshots")
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err("invalid snapshot destination".into());
    }
    let mut here = PathBuf::new();
    for component in package.components() {
        here.push(component);
        directory(&here, false)?;
    }
    if !package.join("Cargo.toml").symlink_metadata()?.is_file() {
        return Err("missing package manifest".into());
    }
    for item in ["tests", "snapshots"] {
        here.push(item);
        if !create && !here.try_exists()? && here.symlink_metadata().is_err() {
            break;
        }
        directory(&here, create)?;
    }
    Ok(())
}

impl Candidate {
    fn load(record: PathBuf) -> Result<Self> {
        let mut contents = regular(&record)?.ok_or("missing candidate")?;
        let mut parts = contents.splitn(5, |&b| b == b'\n');
        let mut field =
            || -> Result<&str> { Ok(str::from_utf8(parts.next().ok_or("incomplete candidate")?)?) };
        let relative = field()?;
        let original = field()?.to_owned();
        let hash = field()?;
        let source = field()?.to_owned();
        let bytes = parts.next().ok_or("incomplete candidate body")?;
        if record.file_name().and_then(|n| n.to_str()) != Some(&sha256_hex(relative.as_bytes()))
            || sha256_hex(bytes) != hash
            || source.is_empty()
            || relative.chars().any(char::is_control)
            || (original != "missing" && !is_digest(&original))
        {
            return Err(format!("invalid candidate {}", record.display()).into());
        }
        let target = PathBuf::from(relative);
        destination(&target, false)?;
        let header = contents.len() - bytes.len();
        contents.drain(..header);
        Ok(Self {
            record,
            target,
            original,
            source,
            bytes: contents,
        })
    }

    fn baseline(&self) -> Result<Option<Vec<u8>>> {
        let current = regular(&self.target)?;
        let id = current
            .as_deref()
            .map_or_else(|| "missing".to_owned(), sha256_hex);
        if id != self.original {
            return Err(format!("stale snapshot {}", self.target.display()).into());
        }
        Ok(current)
    }

    fn display(&self, out: &mut impl Write, full: bool) -> Result<()> {
        writeln!(
            out,
            "{} ({})",
            self.target.display(),
            self.source.escape_debug()
        )?;
        let old = self.baseline()?;
        if full {
            for (label, value) in [
                ("expected", old.as_deref()),
                ("actual", Some(self.bytes.as_slice())),
            ] {
                writeln!(out, "--- {label}")?;
                match value {
                    None => writeln!(out, "(missing)")?,
                    Some(data) => match str::from_utf8(data) {
                        Ok(s) => {
                            for line in s.split_inclusive('\n') {
                                writeln!(out, "{line:?}")?;
                            }
                        }
                        Err(_) => {
                            for row in data.chunks(16) {
                                writeln!(out, "{}", thin_rust_hex::encode(row))?;
                            }
                        }
                    },
                }
            }
        } else if let Some(old) = old {
            if let Err(diff) = Settings::new("snapshot", Storage::Resident(&old)).check(&self.bytes)
            {
                writeln!(out, "{diff}")?;
            }
        } else {
            writeln!(out, "new snapshot ({} bytes)", self.bytes.len())?;
        }
        Ok(())
    }

    fn decide(&self, accept: bool) -> Result<()> {
        if accept {
            destination(&self.target, true)?;
            let temp = self
                .target
                .with_file_name(format!(".thin-snap-{}", std::process::id()));
            let mut file = File::create_new(&temp)?;
            let result = (|| -> Result<()> {
                file.write_all(&self.bytes)?;
                file.flush()?;
                drop(file);
                self.baseline()?;
                fs::rename(&temp, &self.target)?;
                Ok(())
            })();
            if result.is_err() {
                fs::remove_file(&temp)?;
            }
            result?;
        }
        fs::remove_file(&self.record)?;
        Ok(())
    }
}

fn is_digest(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

// Keep one body in memory at a time. Validate every record before review.
fn list(store: &Path) -> Result<Vec<(PathBuf, PathBuf)>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(store)? {
        let entry = entry?;
        if entry.file_name() != "root" {
            let item = Candidate::load(entry.path()).map_err(|e| {
                format!(
                    "invalid or conflicting session ({e}). Use discard to remove captured records"
                )
            })?;
            entries.push((item.target, item.record));
        }
    }
    entries.sort_unstable();
    Ok(entries)
}

// Delete only capture records. Never recurse or follow links.
fn discard(store: &Path) -> Result<()> {
    for entry in fs::read_dir(store)? {
        let entry = entry?;
        let file = entry.file_name();
        let Some(name) = file.to_str() else { continue };
        if is_digest(name.strip_suffix(".conflict").unwrap_or(name)) && entry.file_type()?.is_file()
        {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

// The caller supplies a complete list of fixture names for this package.
// Captured mismatches or filtered test results cannot establish disuse.
fn inventory(path: &Path, out: &mut impl Write) -> Result<()> {
    let names = fs::read_to_string(path)?;
    let mut used = std::collections::BTreeSet::new();
    for line in names.lines() {
        if !valid_name(line) || !used.insert(line) {
            return Err("expected one unique snapshot name per line".into());
        }
    }
    if used.is_empty() {
        return Err("empty snapshot inventory".into());
    }
    destination(Path::new("tests/snapshots/inventory"), false)?;
    let mut unused = Vec::new();
    for entry in fs::read_dir("tests/snapshots")? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_name| "invalid fixture name")?;
        if !entry.file_type()?.is_file() || !valid_name(&name) {
            return Err("invalid fixture in snapshot directory".into());
        }
        if !used.remove(name.as_str()) {
            unused.push(name);
        }
    }
    if !used.is_empty() {
        return Err(format!("missing fixtures {used:?}").into());
    }
    unused.sort_unstable();
    for name in unused {
        writeln!(out, "unused {name}")?;
    }
    Ok(())
}

fn child(store: &Path, capture: bool, args: &[OsString]) -> Result<ExitCode> {
    let [separator, program, rest @ ..] = args else {
        return Err(USAGE.into());
    };
    if separator != "--" {
        return Err(USAGE.into());
    }
    if !list(store)?.is_empty() {
        return Err("resolve pending snapshots first".into());
    }
    let mut cmd = Command::new(program);
    cmd.args(rest)
        .env_remove(CAPTURE)
        .env_remove(thin_rust_testkit::golden::REGENERATE_ENV);
    if capture {
        cmd.env(CAPTURE, store);
    }
    let status = cmd.status()?;
    if !status.success() {
        return Ok(ExitCode::from(
            status
                .code()
                .and_then(|n| n.try_into().ok())
                .filter(|&n| n != 0)
                .unwrap_or(1),
        ));
    }
    if !list(store)?.is_empty() {
        return Err("pending snapshots need review".into());
    }
    Ok(ExitCode::SUCCESS)
}

fn import(store: &Path, path: &Path, name: &str) -> Result<()> {
    if !valid_name(name) {
        return Err("invalid snapshot identifier".into());
    }
    let doc = fs::read_to_string(path)?;
    let mut lines = doc.split_inclusive('\n');
    let delimiter = lines.next().ok_or("empty snapshot")?;
    if !matches!(delimiter, "---\n" | "---\r\n") {
        return Err("missing snapshot header".into());
    }
    let mut source = false;
    let mut offset = delimiter.len();
    for line in lines {
        offset += line.len();
        if matches!(line, "---\n" | "---\r\n") {
            if !source {
                return Err("missing source in snapshot header".into());
            }
            let target = format!("tests/snapshots/{name}");
            destination(Path::new(&target), false)?;
            if regular(Path::new(&target))?.is_some() {
                return Err("import requires an absent destination".into());
            }
            let payload = &doc.as_bytes()[offset..];
            let mut record = File::create_new(store.join(sha256_hex(target.as_bytes())))?;
            writeln!(
                record,
                "{target}\nmissing\n{}\nimport {}",
                sha256_hex(payload),
                path.display().to_string().escape_debug()
            )?;
            record.write_all(payload)?;
            return Ok(());
        }
        if let Some(value) = line.strip_prefix("source: ") {
            if source || value.trim().is_empty() {
                return Err("invalid source in snapshot header".into());
            }
            source = true;
        }
    }
    Err("unrecognized snapshot header".into())
}

#[expect(
    clippy::disallowed_methods,
    reason = "standard output carries this program's result"
)]
fn action(store: &Path, args: &[OsString]) -> Result<ExitCode> {
    let mut out = io::stdout().lock();
    let (operation, rest) = args.split_first().ok_or(USAGE)?;
    match (operation.to_str(), rest) {
        (Some("test" | "verify"), args) => return child(store, operation == "test", args),
        (Some("inventory"), [flag, path]) if flag == "--complete" => {
            inventory(Path::new(path), &mut out)?;
        }
        (Some("discard"), []) => discard(store)?,
        (Some("pending"), []) => {
            for (_, record) in list(store)? {
                let item = Candidate::load(record)?;
                item.display(&mut out, false)?;
            }
        }
        (Some("review"), args) => {
            if !args.is_empty() && !matches!(args,[flag,_,..] if flag == "--") {
                return Err(USAGE.into());
            }
            for (_, record) in list(store)? {
                let item = Candidate::load(record)?;
                item.display(&mut out, true)?;
                write!(out, "[a]ccept, [r]eject, or [s]kip? ")?;
                out.flush()?;
                let mut choice = String::new();
                io::stdin().read_line(&mut choice)?;
                match choice.trim() {
                    "a" => item.decide(true)?,
                    "r" => item.decide(false)?,
                    "s" => {}
                    _ => return Err("review interrupted".into()),
                }
            }
            if !args.is_empty() {
                return child(store, false, args);
            }
        }
        (Some("accept" | "reject"), [name]) => {
            let matches: Vec<_> = list(store)?
                .into_iter()
                .filter(|(target, _)| {
                    target == Path::new(name) || target.file_name() == Some(name.as_os_str())
                })
                .collect();
            let [item] = matches.as_slice() else {
                return Err("supply one unique pending snapshot path".into());
            };
            Candidate::load(item.1.clone())?.decide(operation == "accept")?;
        }
        (Some("import"), [path, name]) => import(
            store,
            Path::new(path),
            name.to_str().ok_or("expected UTF-8 name")?,
        )?,
        _ => return Err(USAGE.into()),
    }
    Ok(ExitCode::SUCCESS)
}

#[expect(
    clippy::disallowed_methods,
    reason = "standard output carries this program's result"
)]
pub(super) fn run() -> Result<ExitCode> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let args = if args.first().is_some_and(|a| a == "thin-snap") {
        &args[1..]
    } else {
        &args
    };
    if args.is_empty() || args[0] == "--help" {
        writeln!(io::stdout(), "{USAGE}")?;
        return Ok(ExitCode::SUCCESS);
    }
    let root = std::env::current_dir()?;
    let target = root.join(".thin-snap");
    directory(&target, true)?;
    let store = target.join("session");
    directory(&store, true)?;
    let lock_path = target.join(".thin-snap.lock");
    if lock_path.symlink_metadata().is_ok_and(|m| !m.is_file()) {
        return Err("expected a regular review lock".into());
    }
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock_path)?;
    lock.try_lock()?;
    let marker = store.join("root");
    let identity = root
        .to_str()
        .ok_or("review requires a UTF-8 workspace path")?;
    if let Some(data) = regular(&marker)? {
        if data != identity.as_bytes() {
            return Err("review directory belongs to another workspace".into());
        }
    } else {
        File::create_new(marker)?.write_all(identity.as_bytes())?;
    }
    action(&store, args)
}
