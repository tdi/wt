//! Candidates for shell completion. Errors yield no candidates.
use crate::git::{self, Worktree};
use clap_complete::CompletionCandidate;

fn names<'a>(worktrees: impl IntoIterator<Item = &'a Worktree>) -> Vec<CompletionCandidate> {
    worktrees
        .into_iter()
        .filter(|wt| !wt.bare)
        .filter_map(|wt| wt.short_branch().or_else(|| wt.path.file_name()?.to_str()))
        .map(CompletionCandidate::new)
        .collect()
}

pub fn worktrees() -> Vec<CompletionCandidate> {
    names(&git::worktree_list(None).unwrap_or_default())
}

/// Every worktree but the main one.
pub fn linked_worktrees() -> Vec<CompletionCandidate> {
    names(git::worktree_list(None).unwrap_or_default().iter().skip(1))
}

fn local_branches() -> Vec<String> {
    git::run(&["for-each-ref", "--format=%(refname:lstrip=2)", "refs/heads"], None)
        .map(|out| out.lines().map(String::from).collect())
        .unwrap_or_default()
}

pub fn branches() -> Vec<CompletionCandidate> {
    local_branches().into_iter().map(CompletionCandidate::new).collect()
}

/// Local branches not checked out in any worktree.
pub fn free_branches() -> Vec<CompletionCandidate> {
    let worktrees = git::worktree_list(None).unwrap_or_default();
    local_branches()
        .into_iter()
        .filter(|b| !worktrees.iter().any(|wt| wt.short_branch() == Some(b)))
        .map(CompletionCandidate::new)
        .collect()
}
