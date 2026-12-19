use std::{
    io::{Read, stdin},
    path::Path,
    sync::mpsc::{RecvTimeoutError, channel},
    time::Duration,
};

use notify::{Event, RecursiveMode, Watcher};

use serde_json::Value;

use crate::{
    Res, report,
    store::{DIR, Repo, Snapshot, write_atomic},
};

pub fn on_change(
    dir: &Path,
    mode: RecursiveMode,
    mut dirty: bool,
    relevant: impl Fn(&Path) -> bool,
    mut act: impl FnMut() -> Res<()>,
) -> Res<()> {
    let (tx, rx) = channel::<notify::Result<Event>>();
    let mut watcher = notify::recommended_watcher(tx)?;
    watcher.watch(dir, mode)?;
    loop {
        match rx.recv_timeout(Duration::from_millis(300)) {
            Ok(event) => dirty |= event.is_ok_and(|e| e.paths.iter().any(|p| relevant(p))),
            Err(RecvTimeoutError::Timeout) if dirty => {
                dirty = false;
                act()?;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(e) => return Err(e.into()),
        }
    }
}

pub fn watch(repo: &Repo, meta: impl Fn() -> Snapshot) -> Res<()> {
    let ours = |p: &Path| {
        p.strip_prefix(&repo.root)
            .is_ok_and(|r| !r.starts_with(DIR) && !r.starts_with(".git"))
    };
    on_change(&repo.root, RecursiveMode::Recursive, true, ours, || {
        match repo.snap(meta()) {
            Ok(Some(id)) => report::snapshot(&id, &repo.load(&id)?, ""),
            Ok(None) => {}
            Err(e) => eprintln!("cs: {e}"),
        }
        Ok(())
    })
}

#[cfg(unix)]
pub fn restart_on_rebuild() -> Res<()> {
    use std::os::unix::process::CommandExt;
    let exe = std::env::current_exe()?.canonicalize()?;
    let dir = exe.parent().ok_or("no folder for the cs binary")?.to_path_buf();
    std::thread::spawn(move || {
        let restart = || {
            println!("cs was rebuilt, restarting");
            let args = std::env::args_os().skip(1);
            Err(std::process::Command::new(&exe).args(args).exec().into())
        };
        if let Err(e) = on_change(&dir, RecursiveMode::NonRecursive, false, |p| p == exe, restart) {
            eprintln!("cs: restart failed: {e}");
        }
    });
    Ok(())
}

pub fn hook(model: Option<String>) -> Res<()> {
    let mut input = String::new();
    stdin().read_to_string(&mut input)?;
    let v: Value = serde_json::from_str(&input)?;
    let repo = Repo::find(Path::new(v["cwd"].as_str().ok_or("no cwd")?))?;
    let text = |key: &str| v["tool_input"][key].as_str();
    match v["hook_event_name"].as_str() {
        Some("UserPromptSubmit") => write_atomic(
            &repo.path("PROMPT"),
            v["prompt"].as_str().unwrap_or("").as_bytes(),
        ),
        Some("PostToolUse") => {
            let what = text("file_path")
                .map(|f| {
                    Path::new(f)
                        .strip_prefix(&repo.root)
                        .map_or(f.into(), |p| p.display().to_string())
                })
                .or(text("description").map(str::to_string))
                .or(text("command").map(str::to_string))
                .unwrap_or_default();
            let tool = v["tool_name"].as_str().unwrap_or("tool");
            repo.snap(Snapshot {
                intent: Some(format!(
                    "{tool} {}",
                    what.chars().take(80).collect::<String>()
                )),
                prompt: repo.read("PROMPT")?,
                model,
                ..Snapshot::default()
            })?;
            Ok(())
        }
        _ => Ok(()),
    }
}
