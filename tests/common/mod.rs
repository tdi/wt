// Each test binary uses only some of these helpers
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn make_repo() -> tempfile::TempDir {
    let dir = tempfile::TempDir::new().unwrap();
    let p = dir.path();
    git(p, &["init"]);
    git(p, &["config", "user.email", "test@test.com"]);
    git(p, &["config", "user.name", "Test"]);
    fs::write(p.join("README.md"), "# test").unwrap();
    git(p, &["add", "."]);
    git(p, &["commit", "-m", "init"]);
    dir
}

/// Canonicalized repo path — matches what git rev-parse --show-toplevel returns.
/// On macOS, tempfile::TempDir gives /var/folders/... but git gives /private/var/folders/...
pub fn repo_path(dir: &tempfile::TempDir) -> PathBuf {
    fs::canonicalize(dir.path()).unwrap_or_else(|_| dir.path().to_path_buf())
}

pub fn git(cwd: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {} failed", args.join(" "));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

pub fn wt(args: &[&str]) -> assert_cmd::Command {
    let mut cmd = assert_cmd::Command::cargo_bin("wt").unwrap();
    // Keep the developer's own config and shell wrapper out of the tests
    cmd.env("HOME", "/nonexistent").env_remove("WT_CD_FILE");
    cmd.args(args);
    cmd
}

pub fn wt_fail(args: &[&str]) -> assert_cmd::Command {
    let mut cmd = assert_cmd::Command::cargo_bin("wt").unwrap();
    // Keep the developer's own config and shell wrapper out of the tests
    cmd.env("HOME", "/nonexistent").env_remove("WT_CD_FILE");
    cmd.args(args);
    cmd
}

pub fn expected_wt_path(repo: &Path, name: &str) -> PathBuf {
    let repo_name = repo.file_name().unwrap().to_str().unwrap();
    let stripped = match repo_name.rsplit_once('-') {
        Some((head, _)) => head,
        None => repo_name,
    };
    // Compute absolute path: repo parent + stripped-name
    let parent = repo.parent().unwrap();
    parent.join(format!("{}-{}", stripped, name))
}

/// A repo named `portal-api` cloned from a local "origin", inside a temp dir.
pub fn make_clone() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::TempDir::new().unwrap();
    let root = repo_path(&dir);
    git(&root, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
    git(&root, &["clone", "-q", "origin.git", "portal-api"]);
    let repo = root.join("portal-api");
    git(&repo, &["config", "user.email", "test@test.com"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["checkout", "-q", "-B", "main"]);
    fs::create_dir(repo.join("sub")).unwrap();
    fs::write(repo.join("sub/file"), "x").unwrap();
    commit(&repo, "init");
    git(&repo, &["push", "-q", "-u", "origin", "main"]);
    git(&repo, &["remote", "set-head", "origin", "main"]);
    (dir, repo)
}

pub fn commit(cwd: &Path, msg: &str) {
    git(cwd, &["add", "."]);
    git(cwd, &["commit", "-q", "--allow-empty", "-m", msg]);
}

pub fn commit_file(cwd: &Path, name: &str) {
    fs::write(cwd.join(name), name).unwrap();
    commit(cwd, name);
}

/// Run wt, assert success, and return stdout.
pub fn wt_ok(cwd: &Path, args: &[&str]) -> String {
    let out = wt(args).current_dir(cwd).assert().success();
    String::from_utf8_lossy(&out.get_output().stdout).to_string()
}

/// Run wt, assert failure, and return stderr.
pub fn wt_err(cwd: &Path, args: &[&str]) -> String {
    let out = wt(args).current_dir(cwd).assert().failure();
    String::from_utf8_lossy(&out.get_output().stderr).to_string()
}
