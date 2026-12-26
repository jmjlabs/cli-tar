use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::tempdir;

#[test]
fn creates_lists_and_extracts_via_cli() {
    let dir = tempdir().unwrap();
    let sample = dir.path().join("note.txt");
    let archive = dir.path().join("bundle.tar");
    let out_dir = dir.path().join("extracted");
    std::fs::write(&sample, "archive test content").unwrap();

    Command::cargo_bin("cli-tar")
        .unwrap()
        .current_dir(dir.path())
        .args(["create", "-f", archive.to_str().unwrap(), "note.txt"])
        .assert()
        .success();

    Command::cargo_bin("cli-tar")
        .unwrap()
        .args(["list", "-f", archive.to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains("note.txt"));

    Command::cargo_bin("cli-tar")
        .unwrap()
        .args([
            "extract",
            "-f",
            archive.to_str().unwrap(),
            "-C",
            out_dir.to_str().unwrap(),
        ])
        .assert()
        .success();

    assert_eq!(
        std::fs::read_to_string(out_dir.join("note.txt")).unwrap(),
        "archive test content"
    );
}
