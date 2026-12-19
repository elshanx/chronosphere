mod diff;

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::{Parser, Subcommand};
use tree_sitter::Tree;

#[derive(Parser)]
#[command(
    name = "cs",
    version,
    about = "chronosphere: a version control system for AI engineering"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Show a semantic diff between two files")]
    Diff { old: PathBuf, new: PathBuf },
}

type Res<T> = Result<T, Box<dyn Error>>;

fn load(path: &Path) -> Res<(String, Tree)> {
    let with_path = |e: Box<dyn Error>| format!("{}: {e}", path.display());
    let src = fs::read_to_string(path).map_err(|e| with_path(e.into()))?;
    let tree =
        diff::parse(&src, path.extension().is_some_and(|e| e == "tsx")).map_err(with_path)?;
    Ok((src, tree))
}

fn run(cli: Cli) -> Res<()> {
    match cli.command {
        Command::Diff { old, new } => {
            let ((os, ot), (ns, nt)) = (load(&old)?, load(&new)?);
            let (mo, mn) = diff::matches(ot.root_node(), &os, nt.root_node(), &ns);
            println!("== {}", old.display());
            diff::show(ot.root_node(), &os, &mo, '-', 0);
            println!("== {}", new.display());
            diff::show(nt.root_node(), &ns, &mn, '+', 0);
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("cs: {e}");
            ExitCode::FAILURE
        }
    }
}
