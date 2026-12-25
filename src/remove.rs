use crate::{
    cd,
    config::Config,
    git::{self, Worktree},
    go, hooks,
    status::{self, MergeState},
};
use anyhow::{Context, bail};
use std::path::Path;

pub fn run(query: Option<&str>, delete_branch: bool, force: bool) -> anyhow::Result<()> {
    let worktrees = git::worktree_list(None)?;
    let (main, linked) = worktrees.split_first().context("no worktrees found")?;

    let selected = match query {
        Some(q) => go::select_by_query(&worktrees, q)?,
        None if linked.is_empty() => bail!("no worktrees to remove"),
        None => go::select_by_fzf(linked)?,
    };
    if selected.path == main.path {
        bail!("refusing to remove the main worktree");
    }

    // Removing the worktree we are in: move the shell to the main one afterwards
    let top = if git::top_level(None).ok().as_ref() == Some(&selected.path) {
        Some(go::top_path()?)
    } else {
        None
    };

    if delete_branch && !force {
        check_branch_deletable(selected, &main.path)?;
    }
    remove_worktree(selected, &main.path, force)?;
    // Before the branch goes, so a failure there can't strand the shell
    if let Some(top) = top {
        cd::emit(&top)?;
    }
    if delete_branch {
        delete_branch_of(selected, &main.path)?;
    }
    Ok(())
}

fn check_branch_deletable(wt: &Worktree, main: &Path) -> anyhow::Result<()> {
    let Some(branch) = wt.short_branch() else {
        return Ok(());
    };
    let target = status::default_ref(main).context("cannot determine the default branch")?;
    if status::is_default(branch, &target) {
        bail!("refusing to delete the default branch '{branch}'; drop -d");
    }
    if status::merge_state(branch, &target, main) == MergeState::Unmerged {
        bail!("branch '{branch}' is not merged into {target}; drop -d to keep it, or add -f to delete it anyway");
    }
    Ok(())
}

/// Run the pre-remove hooks and remove a worktree.
pub fn remove_worktree(wt: &Worktree, main: &Path, force: bool) -> anyhow::Result<()> {
    let path = wt.path.display();
    if wt.locked {
        bail!("{path} is locked; run `git worktree unlock` first");
    }
    if wt.path.exists() {
        // Check before the hooks, which may tear things down
        if !force {
            let changes = status::change_count(&wt.path)?;
            if changes > 0 {
                bail!("{path} has {changes} uncommitted change(s); use -f to discard them");
            }
        }
        // Hooks come from the main worktree: this one may hold someone else's PR
        let cfg = Config::load(main)?;
        if !hooks::run_remove(&wt.path, main, &cfg.remove.run) && !force {
            bail!("pre-remove hook failed, keeping {path}; use -f to remove it anyway");
        }
    }
    git::worktree_remove(&wt.path, force, Some(main))?;
    println!("removed {path}");
    Ok(())
}

pub fn delete_branch_of(wt: &Worktree, main: &Path) -> anyhow::Result<()> {
    if let Some(branch) = wt.short_branch() {
        git::branch_delete(branch, Some(main))?;
        println!("deleted branch {branch}");
    }
    Ok(())
}
