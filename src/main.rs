use std::{error::Error, fs, path::Path, path::PathBuf, process::ExitCode};

use clap::{Parser, Subcommand};
use tree_sitter::{Node, Tree};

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

type Res<T> = Result<T, Box<dyn Error>>;

fn parse(path: &Path) -> Res<(String, Tree)> {
    let src = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let lang = match path.extension().and_then(|e| e.to_str()) {
        Some("tsx") => tree_sitter_typescript::LANGUAGE_TSX,
        _ => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
    };
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&lang.into())?;
    let tree = parser.parse(&src, None).ok_or("parser cancelled")?;
    if tree.root_node().has_error() {
        return Err(format!("{}: syntax error", path.display()).into());
    }
    Ok((src, tree))
}

fn print(node: Node, src: &str, depth: usize) {
    let leaf = if node.named_child_count() == 0 { &src[node.byte_range()] } else { "" };
    println!("{}{}", "  ".repeat(depth), format!("{} {leaf}", node.kind()).trim_end());
    for child in node.named_children(&mut node.walk()) {
        print(child, src, depth + 1);
    }
}

fn run(cli: Cli) -> Res<()> {
    match cli.command {
        Command::Diff { old, new } => {
            let files = [(parse(&old)?, old), (parse(&new)?, new)];
            for ((src, tree), path) in files {
                println!("== {}", path.display());
                print(tree.root_node(), &src, 0);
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
