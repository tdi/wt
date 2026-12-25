use crate::{
    base::Base,
    cd, config,
    git::{self, Checkout},
    hooks, paths,
};
use anyhow::{Context, bail};
use std::path::Path;

pub fn run(
    name: Option<&str>,
    pr: Option<u32>,
    base: Option<Base>,
    force: bool,
) -> anyhow::Result<()> {
    let source = git::top_level(None).context("not in a git repo")?;
    let cfg = config::Config::load(&source)?;

    let (branch, checkout) = match (pr, name) {
        (Some(n), _) => (fetch_pr(n, &source)?, Checkout::Existing),
        (None, Some(name)) => (name.to_string(), plan(name, base, &source)?),
        (None, None) => bail!("a name or --pr is required"),
    };

    // Name and place it after the main worktree, wherever we are run from
    let root = git::main_root(Some(&source))?.unwrap_or_else(|| source.clone());
    let target = paths::worktree_target(&root, &branch, &cfg.worktree.prefix, &cfg.worktree.dir);

    git::worktree_add(&target, &branch, &checkout, force, Some(&source))
        .context("failed to create worktree")?;

    hooks::run(&source, &target, &cfg.create);
    cd::emit(&target)?;

    let how = match (pr, &checkout) {
        (Some(n), _) => format!("PR #{n}"),
        (None, Checkout::New { base }) => format!("new branch from {base}"),
        (None, Checkout::Existing) => "existing branch".to_string(),
        (None, Checkout::Remote) => format!("tracking origin/{branch}"),
    };
    println!("created worktree '{branch}' at {} ({how})", target.display());
    Ok(())
}

/// Decide whether `name` is an existing branch or a new one.
fn plan(name: &str, base: Option<Base>, source: &Path) -> anyhow::Result<Checkout> {
    if git::ref_exists(&format!("refs/heads/{name}"), Some(source)) {
        if base.is_some() {
            bail!("branch '{name}' already exists; drop the base flag to check it out");
        }
        return Ok(Checkout::Existing);
    }
    if base.is_none() && git::origin_has_branch(name, Some(source)) {
        git::fetch_branch(name, Some(source))?;
        return Ok(Checkout::Remote);
    }
    let base = base.unwrap_or(Base::RemoteMain).resolve(Some(source))?;
    Ok(Checkout::New { base })
}

/// Fetch a GitHub PR head into the local branch `pr-<n>`.
fn fetch_pr(n: u32, source: &Path) -> anyhow::Result<String> {
    let branch = format!("pr-{n}");
    let spec = format!("refs/pull/{n}/head:refs/heads/{branch}");
    git::run(&["fetch", "--quiet", "origin", &spec], Some(source)).with_context(|| {
        format!(
            "failed to fetch PR #{n} from origin into '{branch}' \
             (if the PR was force-pushed, delete the old '{branch}' branch first)"
        )
    })?;
    Ok(branch)
}
