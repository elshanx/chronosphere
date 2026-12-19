use std::{
    collections::HashMap,
    io::{BufRead, BufReader, BufWriter, Read, Write},
    process::{Command, Stdio},
};

use crate::{
    Res,
    store::{Files, Repo, Snapshot},
};

fn git(repo: &Repo, args: &[&str]) -> Command {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(&repo.root);
    cmd
}

fn output(repo: &Repo, args: &[&str]) -> Res<String> {
    let out = git(repo, args).output()?;
    match out.status.success() {
        true => Ok(String::from_utf8(out.stdout)?),
        false => Err(format!(
            "git {}: {}",
            args[0],
            String::from_utf8_lossy(&out.stderr).trim()
        )
        .into()),
    }
}

pub fn import(repo: &Repo) -> Res<usize> {
    let log = output(
        repo,
        &[
            "-c",
            "core.quotePath=false",
            "log",
            "--reverse",
            "--first-parent",
            "--diff-merges=first-parent",
            "--no-renames",
            "--raw",
            "--no-abbrev",
            "--format=%x01%H %ct %s",
            "HEAD",
        ],
    )?;
    let mut cat = git(repo, &["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let (mut ask, mut answer) = (
        cat.stdin.take().ok_or("git cat-file: no stdin")?,
        BufReader::new(cat.stdout.take().ok_or("git cat-file: no stdout")?),
    );
    let (mut files, mut known, mut parent, mut count) = (Files::new(), HashMap::new(), None, 0);
    let mut pending: Option<Snapshot> = None;
    for line in log.lines().chain(["\x01"]) {
        if let Some(head) = line.strip_prefix('\x01') {
            if let Some(s) = pending.take() {
                let id = repo.save(&Snapshot {
                    parent,
                    files: files.clone(),
                    ..s
                })?;
                (parent, count) = (Some(id), count + 1);
            }
            let mut parts = head.splitn(3, ' ').skip(1);
            let time = parts.next().unwrap_or("0").parse()?;
            let intent = parts.next().map(str::to_string);
            pending = (!head.is_empty()).then(|| Snapshot {
                time,
                intent,
                ..Snapshot::default()
            });
            continue;
        }
        let Some((meta, path)) = line.strip_prefix(':').and_then(|l| l.split_once('\t')) else {
            continue;
        };
        let [_, mode, _, sha, status] = meta.split(' ').collect::<Vec<_>>()[..] else {
            continue;
        };
        if path.starts_with('"') {
            return Err(format!("unsupported path in git history: {path}").into());
        }
        if status == "D" || !mode.starts_with("100") {
            files.remove(path);
            continue;
        }
        let hash = match known.get(sha) {
            Some(h) => String::clone(h),
            None => {
                writeln!(ask, "{sha}")?;
                ask.flush()?;
                let mut header = String::new();
                answer.read_line(&mut header)?;
                let size: usize = header
                    .split(' ')
                    .nth(2)
                    .ok_or("git cat-file: bad header")?
                    .trim()
                    .parse()?;
                let mut bytes = vec![0; size + 1];
                answer.read_exact(&mut bytes)?;
                bytes.pop();
                let h = repo.put_blob(&bytes)?;
                known.insert(sha.to_string(), h.clone());
                h
            }
        };
        files.insert(path.to_string(), hash);
    }
    drop(ask);
    cat.wait()?;
    repo.set_tip("git", parent.as_deref().ok_or("git history is empty")?)?;
    Ok(count)
}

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
        writeln!(w, "{}\n", lines.join("\n"))?;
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
