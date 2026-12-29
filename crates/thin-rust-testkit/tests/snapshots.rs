// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A review changes only the selected, still current baseline.
#![forbid(unsafe_code)]
#![cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::process::Command;
use thin_rust_testkit::snapshot::{Settings, Storage};

#[test]
#[should_panic(expected = "JSON pointer \"/items/1\"")]
fn json_mismatch_identifies_the_changed_element() {
    thin_rust_testkit::assert_json_snapshot!(inline @r#"{"items":[1,2]}"#, r#"{"items":[1,3]}"#);
}

#[test]
fn candidate_producer() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os("THIN_SNAP_PROBE").is_some() {
        let root = std::env::current_dir()?;
        Settings::new("result", Storage::File(&root)).check(b"new\r\n\0")?;
    }
    Ok(())
}

#[test]
fn approval_rechecks_the_original_and_verify_is_read_only() -> Result<(), Box<dyn std::error::Error>>
{
    let temp = thin_rust_testkit::temp_dir!()?;
    let root = temp.path();
    fs::write(root.join("Cargo.toml"), "[package]\n")?;
    let path = root.join("tests/snapshots/result");
    let tool = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cargo-thin-snap"));
        cmd.current_dir(root).env("THIN_SNAP_PROBE", "1");
        cmd
    };
    let exe = std::env::current_exe()?;
    let run = |mode: &str| {
        tool()
            .args([mode, "--"])
            .arg(&exe)
            .args(["--exact", "candidate_producer"])
            .output()
    };
    assert!(!run("test")?.status.success());
    assert!(!path.exists());
    let pending = tool().arg("pending").output()?;
    assert!(str::from_utf8(&pending.stdout)?.contains("candidate_producer"));
    assert!(tool().args(["accept", "result"]).output()?.status.success());
    assert_eq!(fs::read(&path)?, b"new\r\n\0");
    assert!(run("verify")?.status.success());
    fs::write(&path, b"old\n")?;
    assert!(!run("test")?.status.success());
    fs::write(&path, b"unrelated")?;
    let stale = tool().args(["accept", "result"]).output()?;
    assert!(!stale.status.success());
    assert!(str::from_utf8(&stale.stderr)?.contains("stale snapshot"));
    assert_eq!(fs::read(&path)?, b"unrelated");
    assert!(tool().args(["reject", "result"]).output()?.status.success());
    assert!(!run("verify")?.status.success());
    assert_eq!(tool().arg("pending").output()?.stdout, b"");
    Ok(())
}

#[test]
fn review_import_preserves_the_payload_even_with_a_separator()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = thin_rust_testkit::temp_dir!()?;
    let root = temp.path();
    fs::write(root.join("Cargo.toml"), "[package]\n")?;
    fs::write(
        root.join("sample.snap"),
        b"---\nsource: demo.rs\n---\r\n---\r\nline \n",
    )?;
    let tool = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_cargo-thin-snap"))
            .current_dir(root)
            .args(args)
            .output()
    };
    assert!(!tool(&["import", "sample.snap", "../bad"])?.status.success());
    fs::write(
        root.join("invalid.snap"),
        "---\n---\nsource: payload\n---\n",
    )?;
    assert!(
        !tool(&["import", "invalid.snap", "sample"])?
            .status
            .success()
    );
    assert!(tool(&["import", "sample.snap", "sample"])?.status.success());
    assert!(tool(&["accept", "sample"])?.status.success());
    assert_eq!(
        fs::read(root.join("tests/snapshots/sample"))?,
        b"---\r\nline \n"
    );
    fs::write(root.join("tests/snapshots/unreferenced"), b"other")?;
    fs::write(root.join("suite"), "sample\n")?;
    assert!(!tool(&["inventory", "suite"])?.status.success());
    let report = tool(&["inventory", "--complete", "suite"])?;
    assert!(report.status.success());
    assert_eq!(report.stdout, b"unused unreferenced\n");
    Ok(())
}

#[test]
fn conflicts_and_incomplete_records_block_approval_until_discarded()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = thin_rust_testkit::temp_dir!()?;
    let root = temp.path();
    fs::write(root.join("Cargo.toml"), "[package]\n")?;
    let tool = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_cargo-thin-snap"))
            .current_dir(root)
            .args(args)
            .output()
    };
    assert!(tool(&["pending"])?.status.success());
    let store = root.join(".thin-snap/session");
    let exe = std::env::current_exe()?;
    let child = || {
        Command::new(&exe)
            .current_dir(root)
            .env("THIN_SNAP_CAPTURE", &store)
            .env("THIN_SNAP_PROBE", "1")
            .args(["--exact", "candidate_producer"])
            .stdout(std::process::Stdio::null())
            .spawn()
    };
    let mut first = child()?;
    let mut second = child()?;
    assert!(!first.wait()?.success() && !second.wait()?.success());
    assert!(!tool(&["accept", "result"])?.status.success());
    assert!(!root.join("tests/snapshots/result").exists());
    assert!(tool(&["discard"])?.status.success());
    fs::write(store.join("a".repeat(64)), b"partial")?;
    assert!(!tool(&["pending"])?.status.success());
    assert!(tool(&["discard"])?.status.success());
    assert!(tool(&["pending"])?.status.success());
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_replaced_directory_cannot_redirect_approval() -> Result<(), Box<dyn std::error::Error>> {
    let temp = thin_rust_testkit::temp_dir!()?;
    let root = temp.path();
    fs::write(root.join("Cargo.toml"), "[package]\n")?;
    fs::write(root.join("input"), "---\nsource: test\n---\nbody")?;
    let tool = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_cargo-thin-snap"))
            .current_dir(root)
            .args(args)
            .output()
    };
    assert!(tool(&["import", "input", "result"])?.status.success());
    std::os::unix::fs::symlink(root, root.join("tests"))?;
    assert!(!tool(&["accept", "result"])?.status.success());
    assert!(!root.join("snapshots").exists());
    Ok(())
}
