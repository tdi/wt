# wt

A fast, opinionated git worktree manager CLI.

> AI-generated and highly opinionated. 

## Install

```bash
cargo install wt-worktree    # installs the `wt` command
wt shell-init    # adds the wt() wrapper and tab completion to your shell
```

Restart your shell afterwards. Run both commands again to upgrade.

Requirements:

- Rust 1.88 or newer, to build
- git 2.31 or newer
- zsh or bash, for automatic `cd` and tab completion
- [fzf](https://github.com/junegunn/fzf), only for `wt go` and `wt rm` without an argument

## Usage

```bash
wt mk feat-auth         # new branch from remote main (default), in its own worktree
wt mk feat-auth -c      # ... from current branch
wt mk feat-auth -m      # ... from local main
wt mk feat-auth -b dev  # ... from another branch
wt mk old-branch        # check out a branch that already exists locally or on origin
wt mk --pr 123          # check out a GitHub pull request as pr-123
wt rm feat-auth         # remove worktree (or fzf picker with no arg)
wt rm feat-auth -d      # ... and its branch, if merged (-f to force)
wt prune                # remove all clean worktrees with merged branches (-n to preview)
wt ls                   # list worktrees (current marked with *)
wt go feat              # cd into worktree by name (or fzf picker with no arg)
wt top                  # cd into main worktree
```

`wt ls` shows uncommitted changes, commits ahead/behind the default branch, the age
of the last commit, and whether the branch is merged:

```
* /code/portal-api        main       clean             2 hours ago
  /code/portal-feat-auth  feat-auth  3 changed  ↑2     5 minutes ago
  /code/portal-old        old        clean      ↑4 ↓9  3 weeks ago    merged
```

Squash and rebase merges count as merged when the resulting diff matches the branch.
If conflicts were resolved during the merge, the branch may show as unmerged; remove
it with `wt rm -d -f`.

## How it works

Worktrees are placed in `../` (sibling to your repo) with the naming convention:

```
portal-api + feat-auth  →  ../portal-feat-auth
```

The last `-segment` of the main worktree's directory name is stripped, then your
branch name is appended.

### Config (`.wt.toml` in repo root)

```toml
[worktree]
prefix = "wt-"              # prepend to worktree name
dir = "../"                 # placement directory (relative to the main worktree)

[create]
copy = [".env", ".envrc"]   # files to copy into new worktree
run = ["mise trust"]        # commands to run after creation

[remove]
run = ["docker compose down"]  # commands to run in the worktree before removal
```

If a `[remove]` command fails, the worktree is kept unless you pass `-f`. `[create]`
also applies to `wt mk --pr`, so it copies those files next to the PR's code and runs
your commands there. Take care with PRs from people you don't trust.

Commands can use these environment variables:

| Variable | Available in | Value |
|---|---|---|
| `WT_NEW_WORKTREE` | `[create]` | the new worktree |
| `WT_WORKTREE` | `[remove]` | the worktree being removed |
| `WT_SOURCE_ROOT` | both | the worktree you ran `wt mk` from, or the main worktree for `[remove]` |

### Global config (`~/.config/wt/config.toml`)

Same format. Repo config overrides global; `[create]` and `[remove]` are each replaced as a whole.

## Shell wrapper

The `wt()` shell function wraps the binary to enable automatic `cd` into worktrees, and sets up tab completion for zsh and bash. In zsh, the block must come after `compinit` for completion to work. Remove your old `wt`/`wtm`/`wtp`/`wtr`/`wtl`/`cdtw` shell functions — `wt` replaces them all.

## License

MIT
