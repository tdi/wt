//! Read-only queries about the state of a worktree and its branch.
use crate::{base, git};
use std::path::Path;
use std::process::Command;

/// Number of changed or untracked files.
pub fn change_count(worktree: &Path) -> anyhow::Result<usize> {
    Ok(git::run(&["status", "--porcelain"], Some(worktree))?.lines().count())
}

/// The default branch to compare against, preferring origin's. Never uses the network.
pub fn default_ref(cwd: &Path) -> Option<String> {
    let cwd = Some(cwd);
    let exists = |name: &str| {
        git::ref_exists(&format!("refs/remotes/{name}"), cwd)
            || git::ref_exists(&format!("refs/heads/{name}"), cwd)
    };
    git::run(&["symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"], cwd)
        .ok()
        .into_iter()
        .chain(["origin/main", "origin/master", "main", "master"].map(String::from))
        .find(|name| exists(name))
        .or_else(|| base::Base::LocalMain.resolve(cwd).ok())
}

/// Whether `branch` is the default branch that `target` refers to.
pub fn is_default(branch: &str, target: &str) -> bool {
    target.strip_prefix("origin/").unwrap_or(target) == branch
}

/// Commits (ahead, behind) of HEAD relative to `target`.
pub fn ahead_behind(worktree: &Path, target: &str) -> Option<(u32, u32)> {
    let range = format!("{target}...HEAD");
    let out = git::run(&["rev-list", "--left-right", "--count", &range], Some(worktree)).ok()?;
    let (behind, ahead) = out.split_once('\t')?;
    Some((ahead.parse().ok()?, behind.parse().ok()?))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeState {
    /// No commits of its own yet, e.g. just created.
    Fresh,
    Merged,
    Unmerged,
}

/// Whether the work on `branch` is already in `target`, including through squash
/// and rebase merges. Errs towards `Unmerged`: a squash merge whose diff differs
/// from the branch's (say, after conflict resolution) is not recognised.
pub fn merge_state(branch: &str, target: &str, cwd: &Path) -> MergeState {
    let tip = format!("refs/heads/{branch}");
    let git = |args: &[&str]| git::run(args, Some(cwd));

    if git(&["merge-base", "--is-ancestor", &tip, target]).is_ok() {
        // An untouched new branch is an ancestor too, and must not count as merged.
        return if has_commits(&tip, cwd) || !on_first_parent(&tip, target, cwd) {
            MergeState::Merged
        } else {
            MergeState::Fresh
        };
    }

    let squashed = || -> Option<bool> {
        let base = git(&["merge-base", target, &tip]).ok()?;
        let commit = squash_commit(&tip, &base, cwd)?;
        Some(git(&["cherry", target, &commit]).ok()?.starts_with('-'))
    };
    let rebased = || -> Option<bool> {
        let merges = git(&["rev-list", "--merges", "--count", &tip, "--not", target]).ok()?;
        let cherry = git(&["cherry", target, &tip]).ok()?;
        Some(merges == "0" && !cherry.is_empty() && cherry.lines().all(|l| l.starts_with('-')))
    };
    if squashed() == Some(true) || rebased() == Some(true) {
        MergeState::Merged
    } else {
        MergeState::Unmerged
    }
}

/// Whether the branch's reflog shows commits made on it.
fn has_commits(tip: &str, cwd: &Path) -> bool {
    git::run(&["reflog", "show", "--format=%gs", tip], Some(cwd))
        .is_ok_and(|log| log.lines().any(|l| l.starts_with("commit")))
}

/// Whether the tip is itself on the target's mainline, not merged in from the side.
fn on_first_parent(tip: &str, target: &str, cwd: &Path) -> bool {
    let Ok(sha) = git::run(&["rev-parse", tip], Some(cwd)) else {
        return true;
    };
    let parents = format!("{tip}^@");
    git::run(&["rev-list", "--first-parent", target, "--not", &parents], Some(cwd))
        .map_or(true, |out| out.lines().any(|l| l == sha))
}

/// Write an unreferenced commit holding the branch's whole diff, for `git cherry`.
/// Fixed identity and dates give the same object every time.
fn squash_commit(tip: &str, base: &str, cwd: &Path) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.args(["commit-tree", &format!("{tip}^{{tree}}"), "-p", base, "-m", "wt"])
        .current_dir(cwd);
    for who in ["AUTHOR", "COMMITTER"] {
        cmd.env(format!("GIT_{who}_NAME"), "wt")
            .env(format!("GIT_{who}_EMAIL"), "wt@localhost")
            .env(format!("GIT_{who}_DATE"), "2000-01-01T00:00:00Z");
    }
    let out = cmd.output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
