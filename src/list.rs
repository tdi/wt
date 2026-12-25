use crate::{
    git::{self, Worktree},
    status::{self, MergeState},
};
use std::thread;

pub fn run() -> anyhow::Result<()> {
    let worktrees = git::worktree_list(None)?;
    let current = git::top_level(None).ok();
    let target = worktrees.first().and_then(|wt| status::default_ref(&wt.path));

    // Each row needs several git calls, so compute rows in parallel
    let target = target.as_deref();
    let rows: Vec<[String; 6]> = thread::scope(|s| {
        let handles: Vec<_> = worktrees.iter().map(|wt| s.spawn(move || row(wt, target))).collect();
        handles.into_iter().map(|h| h.join().expect("status thread panicked")).collect()
    });

    let widths: [usize; 6] =
        std::array::from_fn(|i| rows.iter().map(|r| r[i].chars().count()).max().unwrap_or(0));
    for (wt, row) in worktrees.iter().zip(&rows) {
        let mark = if Some(&wt.path) == current.as_ref() { "*" } else { " " };
        let cells: Vec<String> = row
            .iter()
            .zip(widths)
            .filter(|(_, w)| *w > 0)
            .map(|(cell, w)| format!("{cell:<w$}"))
            .collect();
        println!("{}", format!("{mark} {}", cells.join("  ")).trim_end());
    }
    Ok(())
}

/// Path, branch, changes, ahead/behind, age, merge state.
fn row(wt: &Worktree, target: Option<&str>) -> [String; 6] {
    let path = wt.path.display().to_string();
    let empty = String::new;
    if wt.bare {
        return [path, "(bare)".into(), empty(), empty(), empty(), empty()];
    }
    let branch = wt.short_branch().unwrap_or("(detached)").to_string();
    if !wt.path.exists() {
        return [path, branch, "missing".into(), empty(), empty(), empty()];
    }

    let changes = match status::change_count(&wt.path) {
        Ok(0) => "clean".to_string(),
        Ok(n) => format!("{n} changed"),
        Err(_) => "?".to_string(),
    };
    let divergence = match target.and_then(|t| status::ahead_behind(&wt.path, t)) {
        None | Some((0, 0)) => empty(),
        Some((ahead, 0)) => format!("↑{ahead}"),
        Some((0, behind)) => format!("↓{behind}"),
        Some((ahead, behind)) => format!("↑{ahead} ↓{behind}"),
    };
    let age = git::run(&["log", "-1", "--format=%cr"], Some(&wt.path)).unwrap_or_default();
    let merged = match (wt.short_branch(), target) {
        (Some(b), Some(t))
            if !status::is_default(b, t)
                && status::merge_state(b, t, &wt.path) == MergeState::Merged =>
        {
            "merged".to_string()
        }
        _ => empty(),
    };
    [path, branch, changes, divergence, age, merged]
}
