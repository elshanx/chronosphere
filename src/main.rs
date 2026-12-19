mod auto;
mod diff;
mod git;
mod http;
mod hub;
mod map;
mod merge;
mod refs;
mod report;
mod store;
mod tree;
mod ui;

use std::{error::Error, fs, path::Path, process::ExitCode};

use clap::{Args, Parser, Subcommand};
use report::Change;
use store::{Repo, Snapshot, short};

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

#[derive(Args, Clone)]
struct Meta {
    #[arg(short = 'm', long, help = "Why this change was made")]
    intent: Option<String>,
    #[arg(long, help = "The prompt that produced this change")]
    prompt: Option<String>,
    #[arg(long, help = "The model or agent that made this change")]
    model: Option<String>,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Create a repository in the current folder")]
    Init,
    #[command(about = "Save a snapshot of every file")]
    Snap(Meta),
    #[command(about = "Save a snapshot each time a file changes")]
    Watch(Meta),
    #[command(about = "List snapshots, newest first")]
    Log,
    #[command(
        about = "Semantic diff: two files, one snapshot, two snapshots, or the last snapshot and your files"
    )]
    Diff {
        from: Option<String>,
        to: Option<String>,
        #[arg(long, help = "Print changes as JSON")]
        json: bool,
    },
    #[command(about = "Restore your files to a snapshot or branch, as a new snapshot")]
    Timewalk { to: String },
    #[command(about = "Switch branch, or list branches with no name")]
    Shukuchi {
        name: Option<String>,
        #[arg(short, long, help = "Create the branch here first")]
        create: bool,
    },
    #[command(about = "Merge a branch or snapshot into this branch, declaration by declaration")]
    Merge { name: String },
    #[command(about = "Snapshot each Claude Code edit (reads hook JSON on stdin, never fails)")]
    Hook {
        #[arg(long, help = "The model to record")]
        model: Option<String>,
    },
    #[command(
        about = "Import git history into branch `git`, or export this branch to git branch cs-<name>"
    )]
    Git {
        #[arg(value_parser = ["import", "export"])]
        action: String,
    },
    #[command(about = "Serve this repo as a hub that accepts pushes")]
    Hub {
        #[arg(long, default_value = "127.0.0.1:7800")]
        addr: String,
    },
    #[command(about = "Send this branch to a hub, e.g. http://127.0.0.1:7800")]
    Push { url: String },
    #[command(about = "Fetch this branch from a hub and merge it")]
    Pull { url: String },
    #[command(about = "Browse snapshots and diffs in your browser")]
    Ui {
        #[arg(long, default_value_t = 7700)]
        port: u16,
    },
}

type Res<T> = Result<T, Box<dyn Error>>;

fn snapshot(meta: Meta) -> Snapshot {
    let Meta {
        intent,
        prompt,
        model,
    } = meta;
    Snapshot {
        intent,
        prompt,
        model,
        ..Snapshot::default()
    }
}

fn find() -> Res<Repo> {
    Repo::find(&std::env::current_dir()?)
}

fn run(cli: Cli) -> Res<()> {
    match cli.command {
        Command::Init => {
            let repo = Repo::init(&std::env::current_dir()?)?;
            println!("created {}", repo.root.join(".chronosphere").display());
        }
        Command::Snap(meta) => match find()?.snap(snapshot(meta))? {
            Some(id) => println!("snapshot {}", short(&id)),
            None => println!("nothing changed"),
        },
        Command::Watch(meta) => {
            let repo = find()?;
            println!("watching {} (Ctrl-C to stop)", repo.root.display());
            auto::watch(&repo, || snapshot(meta.clone()))?;
        }
        Command::Merge { name } => println!("{}", merge::merge(&find()?, &name)?),
        Command::Hook { model } => {
            let _ = auto::hook(model);
        }
        Command::Git { action } => match action.as_str() {
            "import" => println!(
                "imported {} commits into branch git",
                git::import(&find()?)?
            ),
            _ => println!("{}", git::export(&find()?)?),
        },
        Command::Hub { addr } => ui::hub(&find()?, &addr)?,
        Command::Push { url } => println!("{}", hub::push(&find()?, &url)?),
        Command::Pull { url } => println!("{}", hub::pull(&find()?, &url)?),
        Command::Log => report::log(&find()?)?,
        Command::Timewalk { to } => match find()?.timewalk(&to)? {
            Some(id) => println!("snapshot {}", short(&id)),
            None => println!("already there"),
        },
        Command::Shukuchi { name: None, .. } => {
            let repo = find()?;
            let current = repo.branch()?;
            for b in repo.branches()? {
                println!("{} {b}", if b == current { "*" } else { " " });
            }
        }
        Command::Shukuchi {
            name: Some(name),
            create,
        } => {
            find()?.shukuchi(&name, create)?;
            println!("on {name}");
        }
        Command::Diff {
            from: Some(a),
            to: Some(b),
            json,
        } if Path::new(&a).is_file() => {
            let read = |p: &str| fs::read(p).map_err(|e| format!("{p}: {e}"));
            let ops =
                report::file_diff(&b, &read(&a)?, &read(&b)?).map_err(|e| format!("{b}: {e}"))?;
            let change = Change {
                path: b,
                status: "changed",
                note: String::new(),
                old: None,
                new: None,
                ops: Some(ops),
            };
            report::show(json, &[change])?;
        }
        Command::Diff { from, to, json } => {
            let repo = find()?;
            let (old, new) = match (from, to) {
                (Some(a), Some(b)) => (
                    repo.load(&repo.resolve(&a)?)?.files,
                    repo.load(&repo.resolve(&b)?)?.files,
                ),
                (Some(a), None) => {
                    let id = repo.resolve(&a)?;
                    let s = repo.load(&id)?;
                    if !json {
                        report::snapshot(&id, &s, "");
                    }
                    (repo.parent_files(&s)?, s.files)
                }
                _ => repo.working()?,
            };
            report::show(json, &report::changes(&repo, &old, &new)?)?;
        }
        Command::Ui { port } => ui::run(&find()?, port)?,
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
