use serde_json::{Value, json};

use crate::{
    Res,
    http::{Reply, Req, serve},
    hub, refs,
    report::changes,
    store::Repo,
};

const PAGE: &str = include_str!("ui.html");

fn data(v: Value) -> Res<Reply> {
    Ok((200, "application/json", v.to_string().into_bytes()))
}

fn page(repo: &Repo, path: &str) -> Res<Reply> {
    if path == "/" {
        return Ok((200, "text/html; charset=utf-8", PAGE.into()));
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
        Some(rest) => hub::raw(repo, req, rest, hub),
        None => page(repo, &req.path),
    }
}

pub fn run(repo: &Repo, port: u16) -> Res<()> {
    serve(repo, &format!("127.0.0.1:{port}"), Some(port), handle)
}

pub fn hub(repo: &Repo, addr: &str) -> Res<()> {
    serve(repo, addr, None, handle)
}
