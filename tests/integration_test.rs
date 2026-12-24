//! AAA integration tests for dep3changelog — byte-level contracts vs
//! the reference devscripts behavior, with a stub `dch` on PATH.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "dep3cl-{}-{}-{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&d).unwrap();
    d
}

/// Install a stub `dch` that echoes its arguments, return its dir.
fn stub_dch(dir: &Path) -> PathBuf {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let script = bin.join("dch");
    fs::write(
        &script,
        "#!/bin/sh\necho \"DCH-ARGS:\"\nfor a in \"$@\"; do echo \"ARG:[$a]\"; done\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    }
    bin
}

fn run(dep3: &Path, bin: &Path, cwd: &Path, args: &[&str]) -> (String, String, i32) {
    let out = Command::new(dep3)
        .args(args)
        .current_dir(cwd)
        .env("PATH", bin)
        .env_remove("DEBFULLNAME")
        .env_remove("NAME")
        .env_remove("DEBEMAIL")
        .env_remove("EMAIL")
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.code().unwrap_or(-1),
    )
}

fn fixture(cwd: &Path, name: &str, content: &str) {
    fs::write(cwd.join(name), content).unwrap();
}

#[test]
fn test_basic_fields_and_closes() {
    // Arrange
    let dir = tmpdir("basic");
    let bin = stub_dch(&dir);
    fixture(
        &dir,
        "p.patch",
        "Description: fix the thing\nAuthor: Jane Doe <jane@example.com>\nOrigin: upstream\nbug-debian: https://bugs.debian.org/12345\nbug-ubuntu: https://bugs.launchpad.net/bugs/999/1\n---\n",
    );
    let dep3 = env!("CARGO_BIN_EXE_dep3changelog");

    // Act
    let (out, err, rc) = run(Path::new(dep3), &bin, &dir, &["p.patch"]);

    // Assert
    assert_eq!(rc, 0);
    assert!(err.is_empty());
    assert!(out.contains("ARG:[p.patch: fix the thing.  Thanks to Jane Doe <jane@example.com>.  Closes: #12345, LP: #1.]"));
}

#[test]
fn test_dpatch_shebang_and_comment_strip() {
    // Arrange
    let dir = tmpdir("dpatch");
    let bin = stub_dch(&dir);
    fixture(
        &dir,
        "p.patch",
        "#! /usr/bin/dpatch-edit-patch\n# Description: dpatch fix\n# Author: Bob <bob@x.org>\n---\n",
    );
    let dep3 = env!("CARGO_BIN_EXE_dep3changelog");

    // Act
    let (out, _, rc) = run(Path::new(dep3), &bin, &dir, &["p.patch"]);

    // Assert
    assert_eq!(rc, 0);
    assert!(out.contains("ARG:[p.patch: dpatch fix.  Thanks to Bob <bob@x.org>.]"));
}

#[test]
fn test_invalid_dep3_header() {
    // Arrange
    let dir = tmpdir("invalid");
    let bin = stub_dch(&dir);
    fixture(&dir, "bad.patch", "no fields here\n---\n");
    let dep3 = env!("CARGO_BIN_EXE_dep3changelog");

    // Act
    let (out, err, rc) = run(Path::new(dep3), &bin, &dir, &["bad.patch"]);

    // Assert
    assert_eq!(rc, 0);
    assert!(out.is_empty());
    assert_eq!(err, "bad.patch: Invalid DEP3 header\n");
}

#[test]
fn test_perl_zero_is_falsy() {
    // Arrange: description "0" must be treated as false
    let dir = tmpdir("zero");
    let bin = stub_dch(&dir);
    fixture(&dir, "z.patch", "Description: 0\nAuthor: A <a@b>\n---\n");
    let dep3 = env!("CARGO_BIN_EXE_dep3changelog");

    // Act
    let (_, err, _) = run(Path::new(dep3), &bin, &dir, &["z.patch"]);

    // Assert
    assert_eq!(err, "z.patch: Invalid DEP3 header\n");
}

#[test]
fn test_unknown_option_usage_error() {
    // Arrange
    let dir = tmpdir("opt");
    let bin = stub_dch(&dir);
    let dep3 = env!("CARGO_BIN_EXE_dep3changelog");

    // Act
    let (_, err, rc) = run(Path::new(dep3), &bin, &dir, &["--bogus"]);

    // Assert
    assert_eq!(rc, 255);
    assert!(err.contains("Unknown option: bogus"));
    assert!(err.contains("Run dep3changelog --help for more details"));
}

#[test]
fn test_double_dash_passes_to_dch() {
    // Arrange
    let dir = tmpdir("dd");
    let bin = stub_dch(&dir);
    fixture(&dir, "p.patch", "Description: x\nAuthor: A <a@b>\n---\n");
    let dep3 = env!("CARGO_BIN_EXE_dep3changelog");

    // Act
    let (out, _, rc) = run(Path::new(dep3), &bin, &dir, &["p.patch", "--", "-d"]);

    // Assert
    assert_eq!(rc, 0);
    assert!(out.contains("ARG:[p.patch: x.  Thanks to A <a@b>.]"));
    assert!(out.contains("ARG:[-d]"));
}

#[test]
fn test_missing_patch_is_skipped() {
    // Arrange
    let dir = tmpdir("missing");
    let bin = stub_dch(&dir);
    let dep3 = env!("CARGO_BIN_EXE_dep3changelog");

    // Act
    let (out, err, rc) = run(Path::new(dep3), &bin, &dir, &["missing.patch"]);

    // Assert
    assert_eq!(rc, 0);
    assert!(out.is_empty());
    assert!(err.is_empty());
}

#[test]
fn test_invalid_utf8_passthrough_and_truncation() {
    // Arrange: description ending in malformed UTF-8 truncates the
    // changelog at the end of the raw description bytes.
    let dir = tmpdir("utf8");
    let bin = stub_dch(&dir);
    fs::write(
        dir.join("bad.patch"),
        b"Description: x\xe9\xe9\nAuthor: A <a@b>\nOrigin: o\n---\n",
    )
    .unwrap();
    let dep3 = env!("CARGO_BIN_EXE_dep3changelog");

    // Act
    let (out, err, rc) = run(Path::new(dep3), &bin, &dir, &["bad.patch"]);

    // Assert
    assert_eq!(rc, 0);
    assert!(err.contains("utf8 \"\\xE9\" does not map to Unicode"));
    assert!(out.contains("ARG:[bad.patch: x"));
    assert!(!out.contains("Thanks to"));
}

#[test]
fn test_subject_from_origin_aliases() {
    // Arrange
    let dir = tmpdir("alias");
    let bin = stub_dch(&dir);
    fixture(
        &dir,
        "s.patch",
        "Subject: subj\nFrom: F Person <f@x>\nbug-debian: http://bugs.debian.org/42 junk\n---\n",
    );
    let dep3 = env!("CARGO_BIN_EXE_dep3changelog");

    // Act
    let (out, _, rc) = run(Path::new(dep3), &bin, &dir, &["s.patch"]);

    // Assert
    assert_eq!(rc, 0);
    assert!(out.contains("ARG:[s.patch: subj.  Thanks to F Person <f@x>.  Closes: #42.]"));
}
