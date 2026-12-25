use crate::config::CreateConfig;
use std::fs;
use std::path::Path;
use std::process::Command;

/// Run on-create hooks: copy files, then run commands.
pub fn run(source_root: &Path, new_root: &Path, cfg: &CreateConfig) {
    copy_files(source_root, new_root, &cfg.copy);
    let env = [("WT_NEW_WORKTREE", new_root), ("WT_SOURCE_ROOT", source_root)];
    run_commands(new_root, &env, &cfg.run);
}

/// Run pre-remove hooks in the worktree. Returns false if any failed.
pub fn run_remove(worktree: &Path, main_root: &Path, commands: &[String]) -> bool {
    let env = [("WT_WORKTREE", worktree), ("WT_SOURCE_ROOT", main_root)];
    run_commands(worktree, &env, commands)
}

fn copy_files(source_root: &Path, new_root: &Path, patterns: &[String]) {
    for pattern in patterns {
        let full_pattern = source_root.join(pattern);
        let pattern_str = match full_pattern.to_str() {
            Some(s) => s,
            None => continue,
        };
        match glob::glob(pattern_str) {
            Ok(paths) => {
                for entry in paths {
                    match entry {
                        Ok(p) => {
                            if let Ok(rel) = p.strip_prefix(source_root) {
                                let dest = new_root.join(rel);
                                if let Some(parent) = dest.parent() {
                                    let _ = fs::create_dir_all(parent);
                                }
                                if let Err(e) = fs::copy(&p, &dest) {
                                    eprintln!("warning: failed to copy {}: {e}", p.display());
                                }
                            }
                        }
                        Err(e) => {
                            eprintln!("warning: glob error for pattern '{pattern}': {e}");
                        }
                    }
                }
            }
            Err(e) => {
                eprintln!("warning: invalid glob pattern '{pattern}': {e}");
            }
        }
    }
}

fn run_commands(dir: &Path, env: &[(&str, &Path)], commands: &[String]) -> bool {
    let mut ok = true;
    for cmd in commands {
        let status = Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .current_dir(dir)
            .envs(env.iter().copied())
            .status();

        match status {
            Ok(s) if !s.success() => {
                ok = false;
                eprintln!("warning: hook '{cmd}' exited with {s}");
            }
            Err(e) => {
                ok = false;
                eprintln!("warning: failed to run hook '{cmd}': {e}");
            }
            _ => {}
        }
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn copy_files_matches_and_copies() {
        let source = TempDir::new().unwrap();
        let dest = TempDir::new().unwrap();
        fs::write(source.path().join(".env"), "KEY=value").unwrap();
        fs::write(source.path().join(".env.local"), "LOCAL=1").unwrap();
        fs::write(source.path().join("README.md"), "skip").unwrap();

        let patterns = vec![".env".to_string(), ".env.local".to_string()];
        copy_files(source.path(), dest.path(), &patterns);

        assert_eq!(
            fs::read_to_string(dest.path().join(".env")).unwrap(),
            "KEY=value"
        );
        assert_eq!(
            fs::read_to_string(dest.path().join(".env.local")).unwrap(),
            "LOCAL=1"
        );
        assert!(!dest.path().join("README.md").exists());
    }

    #[test]
    fn copy_files_no_match_is_noop() {
        let source = TempDir::new().unwrap();
        let dest = TempDir::new().unwrap();
        fs::write(source.path().join("README.md"), "test").unwrap();

        let patterns = vec![".env".to_string()];
        copy_files(source.path(), dest.path(), &patterns);

        assert!(dest.path().read_dir().unwrap().next().is_none());
    }

    #[test]
    fn copy_files_preserves_relative_path() {
        let source = TempDir::new().unwrap();
        let dest = TempDir::new().unwrap();
        fs::create_dir_all(source.path().join("sub")).unwrap();
        fs::write(source.path().join("sub/.env"), "KEY=val").unwrap();

        let patterns = vec!["sub/.env".to_string()];
        copy_files(source.path(), dest.path(), &patterns);

        assert_eq!(
            fs::read_to_string(dest.path().join("sub/.env")).unwrap(),
            "KEY=val"
        );
    }
}
