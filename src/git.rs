use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
};

use crate::{
    Res,
    store::{Files, Repo, Snapshot},
};

pub fn git(repo: &Repo, args: &[&str]) -> Command {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(&repo.root);
    cmd
}

pub fn output(repo: &Repo, args: &[&str]) -> Res<String> {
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
