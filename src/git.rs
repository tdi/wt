use anyhow::{bail, Context};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Run a git command and return trimmed stdout.
pub fn run(args: &[&str], cwd: Option<&Path>) -> anyhow::Result<String> {
    let mut cmd = Command::new("git");
    cmd.args(args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let out = cmd.output().with_context(|| {
        let display: String = args.join(" ");
        format!("failed to run git {display}")
    })?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let cmd_str = args.join(" ");
        bail!("git {cmd_str} failed: {stderr}");
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Resolve the worktree root (git rev-parse --show-toplevel).
pub fn top_level(cwd: Option<&Path>) -> anyhow::Result<PathBuf> {
    let out = run(&["rev-parse", "--show-toplevel"], cwd)?;
    Ok(PathBuf::from(out))
}

/// Resolve the common dir (absolute).
pub fn common_dir(cwd: Option<&Path>) -> anyhow::Result<PathBuf> {
    let out = run(&["rev-parse", "--path-format=absolute", "--git-common-dir"], cwd)?;
    Ok(PathBuf::from(out))
}

/// Root of the main worktree, or None if the repo has none (bare repo).
pub fn main_root(cwd: Option<&Path>) -> anyhow::Result<Option<PathBuf>> {
    let common = common_dir(cwd)?;
    let git_dir = run(&["rev-parse", "--path-format=absolute", "--git-dir"], cwd)?;
    if Path::new(&git_dir) == common
        && let Ok(top) = top_level(cwd)
    {
        return Ok(Some(top));
    }
    // Git always lists the main worktree first. For submodules it reports the
    // git dir itself, which is not a usable worktree root.
    Ok(worktree_list(cwd)?
        .into_iter()
        .next()
        .filter(|wt| !wt.bare && wt.path != common)
        .map(|wt| wt.path))
}

/// Get the current branch name.
pub fn current_branch(cwd: Option<&Path>) -> anyhow::Result<String> {
    run(&["rev-parse", "--abbrev-ref", "HEAD"], cwd)
}

/// Detect the remote default branch.
pub fn remote_default(cwd: Option<&Path>) -> anyhow::Result<String> {
    let result = run(&["symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"], cwd);
    if let Ok(ref_name) = result {
        let def = ref_name.strip_prefix("origin/").unwrap_or(&ref_name);
        if !def.is_empty() && def != "(unknown)" {
            return Ok(def.to_string());
        }
    }
    let out = run(&["remote", "show", "origin"], cwd)?;
    for line in out.lines() {
        if let Some(branch) = line.strip_prefix("  HEAD branch: ") {
            let branch = branch.trim();
            if !branch.is_empty() && branch != "(unknown)" {
                return Ok(branch.to_string());
            }
        }
    }
    bail!("cannot detect remote default branch; try -m or -c")
}

/// Fetch the remote default branch.
pub fn fetch_remote(remote: &str, default: &str, cwd: Option<&Path>) -> anyhow::Result<()> {
    run(&["fetch", remote, default, "--quiet"], cwd)?;
    let ref_path = format!("refs/remotes/{remote}/{default}");
    if !ref_exists(&ref_path, cwd) {
        bail!("{remote}/{default} not found after fetch");
    }
    Ok(())
}

/// Check if a ref exists.
pub fn ref_exists(ref_path: &str, cwd: Option<&Path>) -> bool {
    run(&["show-ref", "--verify", "--quiet", ref_path], cwd).is_ok()
}

/// Ask origin whether it has a branch. False if origin is missing or unreachable.
pub fn origin_has_branch(branch: &str, cwd: Option<&Path>) -> bool {
    let ref_path = format!("refs/heads/{branch}");
    run(&["ls-remote", "--exit-code", "origin", &ref_path], cwd).is_ok()
}

/// Fetch a branch from origin into its remote-tracking ref.
pub fn fetch_branch(branch: &str, cwd: Option<&Path>) -> anyhow::Result<()> {
    let spec = format!("+refs/heads/{branch}:refs/remotes/origin/{branch}");
    run(&["fetch", "--quiet", "origin", &spec], cwd)?;
    Ok(())
}

/// Force-delete a local branch. Callers check that this is safe first.
pub fn branch_delete(branch: &str, cwd: Option<&Path>) -> anyhow::Result<()> {
    run(&["branch", "-D", branch], cwd)?;
    Ok(())
}

/// A parsed worktree entry.
#[derive(Debug, Clone)]
pub struct Worktree {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub bare: bool,
    pub locked: bool,
}

impl Worktree {
    /// Branch name without `refs/heads/`, or None if detached.
    pub fn short_branch(&self) -> Option<&str> {
        self.branch
            .as_deref()
            .map(|b| b.strip_prefix("refs/heads/").unwrap_or(b))
    }
}

/// Parse `git worktree list --porcelain` output.
pub fn worktree_list(cwd: Option<&Path>) -> anyhow::Result<Vec<Worktree>> {
    let out = run(&["worktree", "list", "--porcelain"], cwd)?;
    let mut worktrees = Vec::new();
    let mut current: Option<Worktree> = None;

    for line in out.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            if let Some(wt) = current.take() {
                worktrees.push(wt);
            }
            current = Some(Worktree {
                path: PathBuf::from(path),
                branch: None,
                bare: false,
                locked: false,
            });
        } else if let Some(branch) = line.strip_prefix("branch ") {
            if let Some(ref mut wt) = current {
                wt.branch = Some(branch.to_string());
            }
        } else if line == "bare" {
            if let Some(ref mut wt) = current {
                wt.bare = true;
            }
        } else if (line == "locked" || line.starts_with("locked "))
            && let Some(ref mut wt) = current
        {
            wt.locked = true;
        }
    }
    if let Some(wt) = current.take() {
        worktrees.push(wt);
    }
    Ok(worktrees)
}

/// What a new worktree should check out.
pub enum Checkout {
    /// Create a new branch from a base ref.
    New { base: String },
    /// Check out a local branch that already exists.
    Existing,
    /// Create a local branch tracking the same branch on origin.
    Remote,
}

/// Add a worktree.
pub fn worktree_add(
    target: &Path,
    branch: &str,
    checkout: &Checkout,
    force: bool,
    cwd: Option<&Path>,
) -> anyhow::Result<()> {
    let target = target.to_str().context("target path is not valid UTF-8")?;
    let remote_ref = format!("origin/{branch}");
    let mut args = vec!["worktree", "add"];
    if force {
        args.push("--force");
    }
    match checkout {
        // --no-track: otherwise a branch based on origin/main has main as its upstream
        Checkout::New { base } => args.extend(["--no-track", "-b", branch, target, base]),
        Checkout::Existing => args.extend([target, branch]),
        Checkout::Remote => args.extend(["--track", "-b", branch, target, &remote_ref]),
    }
    run(&args, cwd)?;
    Ok(())
}

/// Remove a worktree.
pub fn worktree_remove(path: &Path, force: bool, cwd: Option<&Path>) -> anyhow::Result<()> {
    let path_str = path.to_str().context("path is not valid UTF-8")?;
    let mut args = vec!["worktree", "remove", path_str];
    if force {
        args.push("--force");
    }
    run(&args, cwd)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    /// Helper: create a temp git repo with an initial commit.
    fn make_repo() -> TempDir {
        let dir = TempDir::new().unwrap();
        let p = dir.path();
        run(&["init"], Some(p)).unwrap();
        run(&["config", "user.email", "test@test.com"], Some(p)).unwrap();
        run(&["config", "user.name", "Test"], Some(p)).unwrap();
        fs::write(p.join("README.md"), "# test").unwrap();
        run(&["add", "."], Some(p)).unwrap();
        run(&["commit", "-m", "init", "--allow-empty"], Some(p)).unwrap();
        dir
    }

    #[test]
    fn top_level_returns_repo_root() {
        let repo = make_repo();
        let root = top_level(Some(repo.path())).unwrap();
        assert_eq!(root, fs::canonicalize(repo.path()).unwrap());
    }

    #[test]
    fn common_dir_returns_git_dir() {
        let repo = make_repo();
        let cd = common_dir(Some(repo.path())).unwrap();
        assert_eq!(cd, fs::canonicalize(repo.path()).unwrap().join(".git"));
    }

    #[test]
    fn current_branch_returns_main_or_master() {
        let repo = make_repo();
        let branch = current_branch(Some(repo.path())).unwrap();
        assert!(branch == "main" || branch == "master");
    }

    #[test]
    fn main_root_is_same_from_linked_worktree() {
        let repo = make_repo();
        let main = fs::canonicalize(repo.path()).unwrap();
        let linked = main.join("linked");
        worktree_add(&linked, "x", &head(), false, Some(&main)).unwrap();
        assert_eq!(main_root(Some(&main)).unwrap(), Some(main.clone()));
        assert_eq!(main_root(Some(&linked)).unwrap(), Some(main));
    }

    fn head() -> Checkout {
        Checkout::New { base: "HEAD".to_string() }
    }

    #[test]
    fn worktree_list_shows_main() {
        let repo = make_repo();
        let wts = worktree_list(Some(repo.path())).unwrap();
        assert_eq!(wts.len(), 1);
        assert_eq!(
            fs::canonicalize(&wts[0].path).unwrap(),
            fs::canonicalize(repo.path()).unwrap()
        );
    }

    #[test]
    fn worktree_add_and_list() {
        let repo = make_repo();
        let wt_dir = repo.path().join("wt-add-list");
        worktree_add(&wt_dir, "feature", &head(), false, Some(repo.path())).unwrap();
        let wts = worktree_list(Some(repo.path())).unwrap();
        assert_eq!(wts.len(), 2);
        let branches: Vec<_> = wts.iter().filter_map(|w| w.branch.clone()).collect();
        assert!(branches.contains(&"refs/heads/feature".to_string()));
    }

    #[test]
    fn worktree_remove_removes_it() {
        let repo = make_repo();
        let wt_dir = repo.path().join("wt-remove");
        worktree_add(&wt_dir, "feature", &head(), false, Some(repo.path())).unwrap();
        worktree_remove(&wt_dir, false, Some(repo.path())).unwrap();
        let wts = worktree_list(Some(repo.path())).unwrap();
        assert_eq!(wts.len(), 1);
    }

    #[test]
    fn ref_exists_for_existing_ref() {
        let repo = make_repo();
        assert!(ref_exists("refs/heads/main", Some(repo.path()))
            || ref_exists("refs/heads/master", Some(repo.path())));
    }

    #[test]
    fn ref_exists_false_for_nonexistent() {
        let repo = make_repo();
        assert!(!ref_exists("refs/heads/nonexistent", Some(repo.path())));
    }
}
