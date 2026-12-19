use std::{
    io::{Read, stdin},
    path::Path,
};

use serde_json::Value;

use crate::{
    Res,
    store::{Repo, Snapshot, write_atomic},
};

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
