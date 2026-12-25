use crate::{
    git::{self, Worktree},
    remove,
    status::{self, MergeState},
};
use anyhow::{Context, bail};
use std::io::Write;

/// `wt prune` — remove clean worktrees whose branch is merged, and their branches.
pub fn run(dry_run: bool, yes: bool) -> anyhow::Result<()> {
    let worktrees = git::worktree_list(None)?;
    let (main, linked) = worktrees.split_first().context("no worktrees found")?;
    let current = git::top_level(None).ok();
    let target = status::default_ref(&main.path).context("cannot determine the default branch")?;

    if let Some(branch) = target.strip_prefix("origin/")
        && let Err(e) = git::fetch_remote("origin", branch, Some(&main.path))
    {
        eprintln!("warning: could not update {target}, using the last fetched state: {e}");
    }

    let mut candidates: Vec<&Worktree> = Vec::new();
    for wt in linked {
        let Some(branch) = wt.short_branch() else { continue };
        if status::is_default(branch, &target)
            || status::merge_state(branch, &target, &main.path) != MergeState::Merged
        {
            continue;
        }
        let skip = if Some(&wt.path) == current.as_ref() {
            Some("you are in it")
        } else if wt.locked {
            Some("locked")
        } else if wt.path.exists() && status::change_count(&wt.path)? > 0 {
            Some("uncommitted changes")
        } else {
            None
        };
        match skip {
            Some(why) => println!("skipping {branch}: merged, but {why}"),
            None => candidates.push(wt),
        }
    }

    if candidates.is_empty() {
        println!("nothing to prune");
        return Ok(());
    }
    println!("merged into {target}:");
    for wt in &candidates {
        println!("  {}  {}", wt.path.display(), wt.short_branch().unwrap_or_default());
    }
    if dry_run || !(yes || confirm(candidates.len())?) {
        println!("nothing removed");
        return Ok(());
    }

    let mut failed = 0;
    for wt in candidates {
        let result = remove::remove_worktree(wt, &main.path, false)
            .and_then(|()| remove::delete_branch_of(wt, &main.path));
        if let Err(e) = result {
            eprintln!("error: {e:#}");
            failed += 1;
        }
    }
    if failed > 0 {
        bail!("{failed} worktree(s) could not be fully removed");
    }
    Ok(())
}

/// Ask on the terminal. End of input counts as no.
fn confirm(count: usize) -> anyhow::Result<bool> {
    print!("remove {count} worktree(s) and their branches? [y/N] ");
    std::io::stdout().flush()?;
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    Ok(matches!(answer.trim().to_lowercase().as_str(), "y" | "yes"))
}
