use std::{fs, sync::LazyLock, time::SystemTime};

use serde_json::{Value, json};

use crate::{
    Res,
    changes::changes,
    http::{Reply, Req, serve},
    hub::{check, has},
    refs,
    refs::valid,
    store::Repo,
    store::{Snapshot, short, write_atomic},
};

const PAGE: &str = include_str!("ui.html");
static BOOT: LazyLock<String> = LazyLock::new(|| format!("{:?}", SystemTime::now()));

fn data(v: Value) -> Res<Reply> {
    Ok((200, "application/json", v.to_string().into_bytes()))
}

fn page(repo: &Repo, path: &str) -> Res<Reply> {
    if path == "/" {
        return Ok((200, "text/html; charset=utf-8", PAGE.into()));
    }
    if path == "/boot" {
        return Ok((200, "text/plain", BOOT.as_bytes().to_vec()));
    }
    if path == "/log" {
        let log: Vec<Value> = repo
            .history()?
            .into_iter()
            .map(|(id, s)| json!({"id": id, "time": s.time, "intent": s.intent, "prompt": s.prompt, "model": s.model}))
            .collect();
        return data(json!(log));
    }
    if path == "/diff/working" {
        let (old, new) = repo.working()?;
        return data(json!(changes(repo, &old, &new)?));
    }
    if let Some(id) = path.strip_prefix("/diff/") {
        let s = repo.load(&repo.resolve(id)?)?;
        return data(json!(changes(repo, &repo.parent_files(&s)?, &s.files)?));
    }
    match path.strip_prefix("/blob/") {
        Some(h) if refs::is_id(h) => Ok((200, "text/plain; charset=utf-8", repo.blob(h)?)),
        _ => Ok((404, "text/plain", format!("not found: {path}").into_bytes())),
    }
}

fn handle(repo: &Repo, req: &Req, hub: bool) -> Res<Reply> {
    match req.path.strip_prefix("/raw/") {
        Some(rest) => raw(repo, req, rest, hub),
        None => page(repo, &req.path),
    }
}

pub fn run(repo: &Repo, port: u16) -> Res<()> {
    serve(repo, &format!("127.0.0.1:{port}"), false, handle)
}

pub fn hub(repo: &Repo, addr: &str) -> Res<()> {
    serve(repo, addr, true, handle)
}

fn missing(what: &str) -> Res<Reply> {
    Ok((404, "text/plain", format!("no {what}").into_bytes()))
}

fn store_snapshot(repo: &Repo, id: &str, body: &[u8]) -> Res<()> {
    check(id, body)?;
    let s: Snapshot = serde_json::from_slice(body)?;
    if let Some(p) = s
        .parent
        .iter()
        .chain(&s.merged)
        .find(|p| !has(repo, "snapshots", p))
    {
        return Err(format!("parent {} is missing", short(p)).into());
    }
    if let Some(h) = s.files.values().find(|h| !has(repo, "objects", h)) {
        return Err(format!("object {} is missing", short(h)).into());
    }
    write_atomic(&repo.path(&format!("snapshots/{id}")), body)
}

pub fn raw(repo: &Repo, req: &Req, rest: &str, writable: bool) -> Res<Reply> {
    let (kind, name) = rest.split_once('/').ok_or("bad path")?;
    let body = &req.body;
    match (req.method.as_str(), kind) {
        ("GET" | "HEAD", "refs") => match repo.tip(valid(name)?)? {
            Some(id) => Ok((200, "text/plain", id.into_bytes())),
            None => missing("branch"),
        },
        ("GET" | "HEAD", "objects" | "snapshots") if !has(repo, kind, name) => missing(kind),
        ("HEAD", _) => Ok((200, "text/plain", vec![])),
        ("GET", "objects") => Ok((200, "application/octet-stream", repo.blob(name)?)),
        ("GET", "snapshots") => Ok((
            200,
            "application/json",
            fs::read(repo.path(&format!("snapshots/{name}")))?,
        )),
        ("PUT", _) if !writable => Err("read only (run `cs hub` to accept pushes)".into()),
        ("PUT", "objects") => {
            check(name, body)?;
            repo.put_blob(body)?;
            Ok((200, "text/plain", vec![]))
        }
        ("PUT", "snapshots") => {
            store_snapshot(repo, name, body)?;
            Ok((200, "text/plain", vec![]))
        }
        ("PUT", "refs") => {
            let new = String::from_utf8(body.clone())?;
            let old = repo.tip(valid(name)?)?;
            if !has(repo, "snapshots", &new) {
                return Err("unknown snapshot".into());
            }
            if let Some(old) = old
                && !repo.ancestors(&new)?.contains(&old)
            {
                return Ok((
                    409,
                    "text/plain",
                    b"not a fast-forward (run `cs pull` first)".to_vec(),
                ));
            }
            repo.set_tip(name, &new)?;
            Ok((200, "text/plain", vec![]))
        }
        _ => missing("route"),
    }
}
