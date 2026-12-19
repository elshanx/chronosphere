use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "cs", version, about = "chronosphere: a version control system for AI engineering")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Show a semantic diff between two files")]
    Diff { old: PathBuf, new: PathBuf },
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Command::Diff { old, new } => {
            println!("diff {} -> {}", old.display(), new.display());
        }
    }
}
