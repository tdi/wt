use crate::git;
use anyhow::{bail, Context};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Base {
    RemoteMain,
    LocalMain,
    Current,
    Branch(String),
}

/// Resolve the flags into a Base, or None if no flag was given.
pub fn resolve_flag(
    remote_main: bool,
    local_main: bool,
    current: bool,
    branch: Option<&str>,
) -> anyhow::Result<Option<Base>> {
    let count = [remote_main, local_main, current, branch.is_some()]
        .iter()
        .filter(|&&b| b)
        .count();
    if count > 1 {
        bail!("only one base flag may be specified (-r, -m, -c, -b)");
    }
    Ok(if let Some(name) = branch {
        Some(Base::Branch(name.to_string()))
    } else if local_main {
        Some(Base::LocalMain)
    } else if current {
        Some(Base::Current)
    } else if remote_main {
        Some(Base::RemoteMain)
    } else {
        None
    })
}

impl Base {
    /// Resolve to a git ref string suitable for `git worktree add`.
    pub fn resolve(&self, cwd: Option<&Path>) -> anyhow::Result<String> {
        match self {
            Base::RemoteMain => resolve_remote_main(cwd),
            Base::LocalMain => resolve_local_main(cwd),
            Base::Current => git::current_branch(cwd),
            Base::Branch(name) => Ok(name.clone()),
        }
    }
}

fn resolve_remote_main(cwd: Option<&Path>) -> anyhow::Result<String> {
    let default = git::remote_default(cwd)?;
    git::fetch_remote("origin", &default, cwd)?;
    Ok(format!("origin/{default}"))
}

fn resolve_local_main(cwd: Option<&Path>) -> anyhow::Result<String> {
    let root = match git::main_root(cwd)? {
        Some(root) => root,
        None => git::common_dir(cwd)?,
    };
    let out = std::process::Command::new("git")
        .args(["symbolic-ref", "--short", "HEAD"])
        .current_dir(root)
        .output()
        .context("failed to run git symbolic-ref")?;

    if out.status.success() {
        let branch = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !branch.is_empty() {
            return Ok(branch);
        }
    }

    // Detached HEAD — try common branch names
    for candidate in &["main", "master"] {
        let ref_path = format!("refs/heads/{candidate}");
        if git::ref_exists(&ref_path, cwd) {
            return Ok(candidate.to_string());
        }
    }

    bail!("cannot determine local default branch; try -r or -c")
}
