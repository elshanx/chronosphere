use std::{
    collections::HashMap,
    io::{BufWriter, Write},
    process::Stdio,
};

use crate::{
    Res,
    git::{git, output},
    store::{Files, Repo},
};

pub fn export(repo: &Repo) -> Res<String> {
    let branch = repo.branch()?;
    let ident = output(repo, &["var", "GIT_COMMITTER_IDENT"]).ok();
    let ident = ident.as_deref().and_then(|i| i.split_once('>')).map_or(
        "chronosphere <chronosphere@localhost>".into(),
        |(who, _)| format!("{who}>"),
    );
    let target = format!("refs/heads/cs-{branch}");
    let mut fi = git(repo, &["fast-import", "--quiet"])
        .stdin(Stdio::piped())
        .spawn()?;
    let mut w = BufWriter::new(fi.stdin.take().ok_or("git fast-import: no stdin")?);
    let mut history = repo.history()?;
    history.reverse();
    let all = || history.iter().flat_map(|(_, s)| s.files.iter());
    if let Some((p, _)) = all().find(|(p, _)| p.contains('\n') || p.starts_with('"')) {
        return Err(format!("path not supported by git: {p:?}").into());
    }
    let mut marks: HashMap<&str, usize> = HashMap::new();
    for (_, h) in all() {
        if marks.contains_key(h.as_str()) {
            continue;
        }
        let bytes = repo.blob(h)?;
        marks.insert(h, marks.len() + 1);
        write!(w, "blob\nmark :{}\ndata {}\n", marks.len(), bytes.len())?;
        w.write_all(&bytes)?;
        writeln!(w)?;
    }
    let mut prev = &Files::new();
    for (_, s) in &history {
        let extra: Vec<String> = [("Prompt", &s.prompt), ("Model", &s.model)]
            .iter()
            .filter_map(|(k, v)| v.as_ref().map(|v| format!("\n{k}: {v}")))
            .collect();
        let intent = s.intent.as_deref().unwrap_or("(no intent)");
        let msg = match extra.is_empty() {
            true => intent.to_string(),
            false => format!("{intent}\n{}", extra.concat()),
        };
        write!(
            w,
            "commit {target}\ncommitter {ident} {} +0000\ndata {}\n{msg}\n",
            s.time,
            msg.len()
        )?;
        let lines: Vec<String> = prev
            .keys()
            .filter(|p| !s.files.contains_key(*p))
            .map(|p| format!("D {p}"))
            .chain(
                s.files
                    .iter()
                    .filter(|(p, h)| prev.get(*p) != Some(*h))
                    .map(|(p, h)| format!("M 100644 :{} {p}", marks[h.as_str()])),
            )
            .collect();
        writeln!(
            w,
            "{}",
            lines.iter().map(|l| format!("{l}\n")).collect::<String>()
        )?;
        prev = &s.files;
    }
    drop(w);
    match fi.wait()?.success() {
        true => Ok(format!(
            "exported {} snapshots to git branch cs-{branch}",
            history.len()
        )),
        false => Err("git fast-import failed".into()),
    }
}
