mod diff;
mod map;
mod tree;

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use anstream::println;
use anstyle::{AnsiColor, Style};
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
            let mut groups: Vec<(String, Vec<diff::Op>)> = vec![];
            for op in diff::diff(ot.root_node(), &os, nt.root_node(), &ns) {
                match groups.iter_mut().find(|g| g.0 == op.0) {
                    Some(g) => g.1.push(op),
                    None => groups.push((op.0.clone(), vec![op])),
                }
            }
            let bold = Style::new().bold();
            let dim = Style::new().dimmed();
            let file = Style::new()
                .fg_color(Some(AnsiColor::BrightWhite.into()))
                .bold()
                .underline();
            println!("{file}{}{file:#}", new.display());
            if groups.is_empty() {
                println!("  {dim}no semantic changes{dim:#}");
            }
            for (group, ops) in groups {
                println!("  {bold}{group}{bold:#}");
                for (_, at, verb, text, body) in ops {
                    let color = match verb {
                        "insert" => AnsiColor::Green,
                        "delete" => AnsiColor::Red,
                        "move" => AnsiColor::Blue,
                        "rename" => AnsiColor::Cyan,
                        _ => AnsiColor::Yellow,
                    };
                    let paint = Style::new().fg_color(Some(color.into())).bold();
                    println!("    {dim}{at:>6}{dim:#} {paint}{verb:<6}{paint:#} {text}");
                    let tint = Style::new().fg_color(Some(color.into()));
                    for line in body.iter().take(20) {
                        println!("{:18}{tint}{line}{tint:#}", "");
                    }
                    if body.len() > 20 {
                        println!("{:18}{dim}… {} more lines{dim:#}", "", body.len() - 20);
                    }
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
