mod diff;
mod map;
mod tree;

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
        tree::parse(&src, path.extension().is_some_and(|e| e == "tsx")).map_err(with_path)?;
    Ok((src, tree))
}

fn run(cli: Cli) -> Res<()> {
    match cli.command {
        Command::Diff { old, new } => {
            let ((os, ot), (ns, nt)) = (load(&old)?, load(&new)?);
            let mut groups: Vec<(String, Vec<String>)> = vec![];
            for (group, line) in diff::diff(ot.root_node(), &os, nt.root_node(), &ns) {
                match groups.iter_mut().find(|g| g.0 == group) {
                    Some(g) => g.1.push(line),
                    None => groups.push((group, vec![line])),
                }
            }
            println!("{}", new.display());
            if groups.is_empty() {
                println!("  no semantic changes");
            }
            for (group, lines) in groups {
                println!("  {group}");
                for line in lines {
                    println!("    {line}");
                }
            }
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
