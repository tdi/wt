use std::path::{Component, Path, PathBuf};

/// Strip the final "-<segment>" from a repo basename.
pub fn strip_suffix(repo: &str) -> &str {
    match repo.rsplit_once('-') {
        Some((head, _)) => head,
        None => repo,
    }
}

/// Resolve `.` and `..` without touching the filesystem.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// Compose the absolute worktree target path. `dir` is relative to `root`.
pub fn worktree_target(root: &Path, name: &str, prefix: &str, dir: &str) -> PathBuf {
    let repo = root
        .file_name()
        .and_then(|s| s.to_str())
        .expect("repo root has no filename");
    let stripped = strip_suffix(repo);
    let worktree_name = format!("{}{}-{}", prefix, stripped, name);
    normalize(&root.join(dir).join(worktree_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_suffix_strips_last_segment() {
        assert_eq!(strip_suffix("portal-api"), "portal");
    }

    #[test]
    fn strip_suffix_no_hyphen() {
        assert_eq!(strip_suffix("infra"), "infra");
    }

    #[test]
    fn strip_suffix_multiple_hyphens() {
        assert_eq!(strip_suffix("a-b-c"), "a-b");
    }

    #[test]
    fn strip_suffix_single_segment_after_hyphen() {
        assert_eq!(strip_suffix("my-repo"), "my");
    }

    #[test]
    fn worktree_target_basic() {
        let root = Path::new("/Users/darek/Projects/portal-api");
        let target = worktree_target(root, "feat-auth", "", "../");
        assert_eq!(target, PathBuf::from("/Users/darek/Projects/portal-feat-auth"));
    }

    #[test]
    fn worktree_target_no_suffix_strip() {
        let root = Path::new("/Users/darek/Projects/infra");
        let target = worktree_target(root, "tweak", "", "../");
        assert_eq!(target, PathBuf::from("/Users/darek/Projects/infra-tweak"));
    }

    #[test]
    fn worktree_target_multiple_hyphens() {
        let root = Path::new("/Users/darek/Projects/a-b-c");
        let target = worktree_target(root, "feat", "", "../");
        assert_eq!(target, PathBuf::from("/Users/darek/Projects/a-b-feat"));
    }

    #[test]
    fn worktree_target_with_prefix() {
        let root = Path::new("/Users/darek/Projects/portal-api");
        let target = worktree_target(root, "feat-auth", "wt-", "../");
        assert_eq!(target, PathBuf::from("/Users/darek/Projects/wt-portal-feat-auth"));
    }

    #[test]
    fn worktree_target_custom_dir() {
        let root = Path::new("/Users/darek/Projects/portal-api");
        let target = worktree_target(root, "feat-auth", "", "../worktrees/");
        assert_eq!(target, PathBuf::from("/Users/darek/Projects/worktrees/portal-feat-auth"));
    }

    #[test]
    fn worktree_target_prefix_and_dir() {
        let root = Path::new("/Users/darek/Projects/portal-api");
        let target = worktree_target(root, "feat-auth", "wt-", "../worktrees/");
        assert_eq!(target, PathBuf::from("/Users/darek/Projects/worktrees/wt-portal-feat-auth"));
    }

    #[test]
    fn strip_suffix_empty() {
        assert_eq!(strip_suffix(""), "");
    }

    #[test]
    fn strip_suffix_trailing_hyphen() {
        assert_eq!(strip_suffix("a-"), "a");
    }

    #[test]
    fn strip_suffix_leading_hyphen() {
        assert_eq!(strip_suffix("-a"), "");
    }
}
