mod auto;
mod changes;
mod cli;
mod diff;
mod export;
mod git;
mod http;
mod hub;
mod map;
mod merge;
mod refs;
mod report;
mod store;
#[cfg(test)]
mod tests;
mod travel;
mod tree;
mod ui;

use std::{error::Error, fs, path::Path, process::ExitCode};

use changes::Change;
use clap::Parser;
use cli::{Cli, Command, Meta};
use store::{Repo, Snapshot, short};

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
            _ => println!("{}", export::export(&find()?)?),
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
                changes::file_diff(&b, &read(&a)?, &read(&b)?).map_err(|e| format!("{b}: {e}"))?;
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
            report::show(json, &changes::changes(&repo, &old, &new)?)?;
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
