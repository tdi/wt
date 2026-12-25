use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::{ArgValueCandidates, CompleteEnv};
use std::path::PathBuf;

mod paths;
mod config;
mod cd;
mod git;
mod base;
mod hooks;
mod mk;
mod list;
mod status;
mod complete;
mod prune;
mod go;
mod remove;
mod shell_init;

#[derive(Parser)]
#[command(name = "wt", version, about = "Worktree manager", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Make a worktree
    Mk {
        /// Branch / worktree name; an existing local or origin branch is checked out
        #[arg(required_unless_present = "pr", add = ArgValueCandidates::new(complete::free_branches))]
        name: Option<String>,
        /// Check out a GitHub pull request as branch pr-<N>
        #[arg(long, value_name = "N", conflicts_with_all = &["name", "remote_main", "local_main", "current", "branch"])]
        pr: Option<u32>,
        /// Base on origin/default branch (default)
        #[arg(short, long, conflicts_with_all = &["local_main", "current", "branch"])]
        remote_main: bool,
        /// Base on local default branch
        #[arg(short = 'm', short_alias = 'l', long, conflicts_with_all = &["remote_main", "current", "branch"])]
        local_main: bool,
        /// Base on current branch
        #[arg(short, long, conflicts_with_all = &["remote_main", "local_main", "branch"])]
        current: bool,
        /// Base on a specific local branch
        #[arg(short, long, conflicts_with_all = &["remote_main", "local_main", "current"], add = ArgValueCandidates::new(complete::branches))]
        branch: Option<String>,
        /// Force creation
        #[arg(short, long)]
        force: bool,
    },
    /// Remove a worktree
    Rm {
        /// Name or path substring to match
        #[arg(add = ArgValueCandidates::new(complete::linked_worktrees))]
        query: Option<String>,
        /// Also delete the branch (must be merged, unless --force)
        #[arg(short, long)]
        delete_branch: bool,
        /// Discard uncommitted changes, ignore failing hooks and, with -d, delete unmerged branches
        #[arg(short, long)]
        force: bool,
    },
    /// Remove all clean worktrees whose branch is merged, and their branches
    Prune {
        /// Only show what would be removed
        #[arg(short = 'n', long)]
        dry_run: bool,
        /// Do not ask for confirmation
        #[arg(short, long)]
        yes: bool,
    },
    /// List worktrees with changes, commits ahead/behind the default branch, age and merge state
    Ls,
    /// Cd into a worktree by name or fzf picker
    Go {
        /// Name or path substring to match
        #[arg(add = ArgValueCandidates::new(complete::worktrees))]
        query: Option<String>,
    },
    /// Cd into the main / top worktree
    Top,
    /// Install the wt() shell wrapper
    ShellInit {
        /// Shell to install for (zsh or bash)
        #[arg(long)]
        shell: Option<String>,
        /// RC file path to write to
        #[arg(long)]
        rc_file: Option<PathBuf>,
        /// Print wrapper to stdout instead of writing
        #[arg(long)]
        print: bool,
    },
}

fn main() -> anyhow::Result<()> {
    // Shell completion requests (COMPLETE=<shell>) are answered here and exit.
    let mut completion = CompleteEnv::with_factory(Cli::command);
    if let Some(exe) = std::env::current_exe().ok().and_then(|p| p.to_str().map(String::from)) {
        completion = completion.completer(exe);
    }
    completion.complete();

    let cli = Cli::parse();

    match cli.command {
        Commands::Mk { name, pr, remote_main, local_main, current, branch, force } => {
            let base = base::resolve_flag(remote_main, local_main, current, branch.as_deref())?;
            mk::run(name.as_deref(), pr, base, force)?;
        }
        Commands::Rm { query, delete_branch, force } => {
            remove::run(query.as_deref(), delete_branch, force)?
        }
        Commands::Prune { dry_run, yes } => prune::run(dry_run, yes)?,
        Commands::Ls => list::run()?,
        Commands::Go { query } => go::run(query.as_deref())?,
        Commands::Top => go::run_top()?,
        Commands::ShellInit { shell, rc_file, print } => {
            shell_init::run(shell.as_deref(), rc_file.as_deref(), print)?;
        }
    }

    Ok(())
}
