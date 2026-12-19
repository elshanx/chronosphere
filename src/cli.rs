use clap::{Args, Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "cs",
    version,
    about = "chronosphere: a version control system for AI engineering"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Args, Clone)]
pub struct Meta {
    #[arg(short = 'm', long, help = "Why this change was made")]
    pub intent: Option<String>,
    #[arg(long, help = "The prompt that produced this change")]
    pub prompt: Option<String>,
    #[arg(long, help = "The model or agent that made this change")]
    pub model: Option<String>,
}

#[derive(Subcommand)]
pub enum Command {
    #[command(about = "Create a repository in the current folder")]
    Init,
    #[command(about = "Save a snapshot of every file")]
    Commit(Meta),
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
    #[command(about = "List branches")]
    Branch,
    #[command(about = "Switch branch")]
    Switch {
        name: String,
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
