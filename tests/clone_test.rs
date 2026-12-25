mod common;

use common::*;
use std::fs;

#[test]
fn mk_from_subdir_uses_absolute_target() {
    let (_dir, repo) = make_clone();
    fs::write(repo.join(".wt.toml"), "[create]\ncopy = [\".env\"]\nrun = [\"touch ran\"]").unwrap();
    fs::write(repo.join(".env"), "K=1").unwrap();
    let cdfile = tempfile::NamedTempFile::new().unwrap();

    wt(&["mk", "x"])
        .env("WT_CD_FILE", cdfile.path())
        .current_dir(repo.join("sub"))
        .assert()
        .success();

    let target = repo.with_file_name("portal-x");
    assert!(target.join(".env").exists());
    assert!(target.join("ran").exists());
    assert!(!repo.join("portal-x").exists());
    assert_eq!(fs::read_to_string(cdfile.path()).unwrap(), target.to_str().unwrap());
}

#[test]
fn mk_from_linked_worktree_keeps_repo_name() {
    let (_dir, repo) = make_clone();
    wt_ok(&repo, &["mk", "feat-auth"]);
    wt_ok(&repo.with_file_name("portal-feat-auth"), &["mk", "x"]);
    assert!(repo.with_file_name("portal-x").exists());
}

#[test]
fn mk_new_branch_has_no_upstream() {
    let (_dir, repo) = make_clone();
    wt_ok(&repo, &["mk", "x"]);
    assert_eq!(git(&repo, &["for-each-ref", "--format=%(upstream)", "refs/heads/x"]), "");
}

#[test]
fn mk_checks_out_existing_local_branch() {
    let (_dir, repo) = make_clone();
    git(&repo, &["branch", "old"]);
    assert!(wt_err(&repo, &["mk", "old", "-m"]).contains("already exists"));
    assert!(wt_ok(&repo, &["mk", "old"]).contains("existing branch"));
}

#[test]
fn mk_tracks_branch_that_only_exists_on_origin() {
    let (_dir, repo) = make_clone();
    // Pushed by someone else: no local or remote-tracking ref here yet
    let origin = repo.with_file_name("origin.git");
    git(&origin, &["branch", "theirs", "main"]);

    assert!(wt_ok(&repo, &["mk", "theirs"]).contains("tracking origin/theirs"));
    let upstream = git(&repo, &["for-each-ref", "--format=%(upstream:short)", "refs/heads/theirs"]);
    assert_eq!(upstream, "origin/theirs");
}

#[test]
fn mk_pr() {
    let (_dir, repo) = make_clone();
    let origin = repo.with_file_name("origin.git");
    git(&origin, &["update-ref", "refs/pull/7/head", "main"]);
    assert!(wt_ok(&repo, &["mk", "--pr", "7"]).contains("(PR #7)"));
    let target = repo.with_file_name("portal-pr-7");
    assert_eq!(git(&target, &["branch", "--show-current"]), "pr-7");
}

#[test]
fn rm_current_worktree_moves_to_main() {
    let (_dir, repo) = make_clone();
    wt_ok(&repo, &["mk", "x"]);
    let target = repo.with_file_name("portal-x");
    let cdfile = tempfile::NamedTempFile::new().unwrap();
    wt(&["rm", "x", "-d"])
        .env("WT_CD_FILE", cdfile.path())
        .current_dir(&target)
        .assert()
        .success();
    assert!(!target.exists());
    assert_eq!(git(&repo, &["branch", "--list", "x"]), "");
    assert_eq!(fs::read_to_string(cdfile.path()).unwrap(), repo.to_str().unwrap());
}

#[test]
fn rm_main_from_linked_worktree_is_refused() {
    let (_dir, repo) = make_clone();
    wt_ok(&repo, &["mk", "x"]);
    let err = wt_err(&repo.with_file_name("portal-x"), &["rm", "portal-api", "-f"]);
    assert!(err.contains("refusing to remove the main worktree"));
}

#[test]
fn rm_d_keeps_unmerged_work_unless_forced() {
    let (_dir, repo) = make_clone();
    wt_ok(&repo, &["mk", "x"]);
    let target = repo.with_file_name("portal-x");
    commit_file(&target, "work");

    assert!(wt_err(&repo, &["rm", "x", "-d"]).contains("not merged"));
    assert!(target.exists());
    wt_ok(&repo, &["rm", "x", "-d", "-f"]);
    assert_eq!(git(&repo, &["branch", "--list", "x"]), "");
}

#[test]
fn rm_hook_runs_only_when_removable_and_can_veto() {
    let (_dir, repo) = make_clone();
    wt_ok(&repo, &["mk", "x"]);
    let target = repo.with_file_name("portal-x");
    let hook = |cmd: &str| {
        fs::write(repo.join(".wt.toml"), format!("[remove]\nrun = ['{cmd}']")).unwrap()
    };

    hook("touch \"$WT_SOURCE_ROOT/hook-ran\"");
    fs::write(target.join("dirty"), "").unwrap();
    assert!(wt_err(&repo, &["rm", "x"]).contains("uncommitted"));
    assert!(!repo.join("hook-ran").exists());
    fs::remove_file(target.join("dirty")).unwrap();

    hook("exit 1");
    assert!(wt_err(&repo, &["rm", "x"]).contains("hook failed"));
    assert!(target.exists());

    hook("touch \"$WT_SOURCE_ROOT/hook-ran\"");
    wt_ok(&repo, &["rm", "x"]);
    assert!(repo.join("hook-ran").exists());
    assert!(!target.exists());
}

/// Worktrees covering each merge style, plus ones that must survive a prune.
fn make_mixed(repo: &std::path::Path) {
    for name in ["ff", "merge", "squash", "rebase", "dirty", "fresh", "open", "reused"] {
        wt_ok(repo, &["mk", name]);
        let wt = repo.with_file_name(format!("portal-{name}"));
        if name != "fresh" {
            commit_file(&wt, &format!("{name}-1"));
            commit_file(&wt, &format!("{name}-2"));
        }
    }
    git(repo, &["merge", "-q", "--ff-only", "ff"]);
    git(repo, &["merge", "-q", "--no-ff", "--no-edit", "merge"]);
    git(repo, &["merge", "-q", "--no-ff", "--no-edit", "dirty"]);
    for name in ["squash", "reused"] {
        git(repo, &["merge", "-q", "--squash", name]);
        commit(repo, "squashed");
    }
    git(repo, &["cherry-pick", "rebase~1", "rebase"]);
    git(repo, &["push", "-q", "origin", "main"]);
    fs::write(repo.with_file_name("portal-dirty").join("wip"), "").unwrap();
    // More work after its squash merge
    commit_file(&repo.with_file_name("portal-reused"), "reused-3");
}

#[test]
fn prune_removes_only_clean_merged_worktrees() {
    let (_dir, repo) = make_clone();
    make_mixed(&repo);
    let all = 9;
    let count = || git(&repo, &["worktree", "list"]).lines().count();

    wt_ok(&repo, &["prune", "--dry-run"]);
    assert_eq!(count(), all);
    // No answer on stdin means no
    wt_ok(&repo, &["prune"]);
    assert_eq!(count(), all);

    let out = wt_ok(&repo, &["prune", "--yes"]);
    assert!(out.contains("skipping dirty"), "{out}");
    for gone in ["ff", "merge", "squash", "rebase"] {
        assert!(!repo.with_file_name(format!("portal-{gone}")).exists(), "{gone} kept\n{out}");
        assert_eq!(git(&repo, &["branch", "--list", gone]), "");
    }
    for kept in ["dirty", "fresh", "open", "reused"] {
        assert!(repo.with_file_name(format!("portal-{kept}")).exists(), "{kept} removed\n{out}");
    }
}

#[test]
fn ls_shows_status() {
    let (_dir, repo) = make_clone();
    make_mixed(&repo);
    let out = wt_ok(&repo, &["ls"]);
    let line = |name: &str| {
        let end = format!("portal-{name} ");
        out.lines().find(|l| l.contains(&end)).unwrap().to_string()
    };
    assert!(line("squash").ends_with("merged"));
    assert!(line("dirty").contains("1 changed"));
    assert!(line("open").contains("↑2 ↓"));
    assert!(!line("open").contains("merged"));
    assert!(!line("fresh").contains("merged"));
    assert!(line("api").starts_with('*') && !line("api").contains("merged"));
}

#[test]
fn malformed_global_config_is_an_error() {
    let (dir, repo) = make_clone();
    let cfg = dir.path().join(".config/wt");
    fs::create_dir_all(&cfg).unwrap();
    fs::write(cfg.join("config.toml"), "[create\n").unwrap();
    wt(&["mk", "x"])
        .env("HOME", dir.path())
        .current_dir(&repo)
        .assert()
        .failure()
        .stderr(predicates::str::contains("config.toml"));
}
