use std::{collections::HashSet, fs};

use crate::{
    Res,
    http::{Reply, Req, request},
    merge,
    refs::{is_id, valid},
    store::{Repo, Snapshot, hash, short, write_atomic},
};

fn missing(what: &str) -> Res<Reply> {
    Ok((404, "text/plain", format!("no {what}").into_bytes()))
}

fn check(id: &str, body: &[u8]) -> Res<()> {
    match is_id(id) && hash(body) == id {
        true => Ok(()),
        false => Err(format!("content does not match {}", short(id)).into()),
    }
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

fn has(repo: &Repo, kind: &str, id: &str) -> bool {
    is_id(id) && repo.path(&format!("{kind}/{id}")).exists()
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

fn call(method: &str, url: &str, path: &str, body: &[u8]) -> Res<(u16, Vec<u8>)> {
    let (status, reply) = request(
        method,
        &format!("{}/raw/{path}", url.trim_end_matches('/')),
        body,
    )?;
    match status {
        200 | 404 => Ok((status, reply)),
        _ => Err(format!("hub: {}", String::from_utf8_lossy(&reply)).into()),
    }
}

type Found = Vec<(String, Vec<u8>, Snapshot)>;

fn walk(
    tip: &str,
    known: impl Fn(&str) -> Res<bool>,
    load: impl Fn(&str) -> Res<Vec<u8>>,
) -> Res<Found> {
    let (mut order, mut seen, mut stack) = (vec![], HashSet::new(), vec![(tip.to_string(), None)]);
    while let Some((id, done)) = stack.pop() {
        if let Some((body, s)) = done {
            order.push((id, body, s));
            continue;
        }
        if !seen.insert(id.clone()) || known(&id)? {
            continue;
        }
        let body = load(&id)?;
        check(&id, &body)?;
        let s: Snapshot = serde_json::from_slice(&body)?;
        let parents: Vec<String> = s.parent.iter().chain(&s.merged).cloned().collect();
        stack.push((id, Some((body, s))));
        stack.extend(parents.into_iter().map(|p| (p, None)));
    }
    Ok(order)
}

pub fn push(repo: &Repo, url: &str) -> Res<String> {
    let branch = repo.branch()?;
    let tip = repo.head()?.ok_or("no snapshots yet (run `cs snap`)")?;
    let order = walk(
        &tip,
        |id| Ok(call("HEAD", url, &format!("snapshots/{id}"), &[])?.0 == 200),
        |id| Ok(fs::read(repo.path(&format!("snapshots/{id}")))?),
    )?;
    let blobs: HashSet<&String> = order
        .iter()
        .flat_map(|(_, _, s)| s.files.values())
        .collect();
    for h in blobs {
        if call("HEAD", url, &format!("objects/{h}"), &[])?.0 == 404 {
            call("PUT", url, &format!("objects/{h}"), &repo.blob(h)?)?;
        }
    }
    for (id, body, _) in &order {
        call("PUT", url, &format!("snapshots/{id}"), body)?;
    }
    call("PUT", url, &format!("refs/{branch}"), tip.as_bytes())?;
    Ok(format!("pushed {} snapshots to {branch}", order.len()))
}

pub fn pull(repo: &Repo, url: &str) -> Res<String> {
    let branch = repo.branch()?;
    let (status, tip) = call("GET", url, &format!("refs/{branch}"), &[])?;
    if status == 404 {
        return Err(format!("the hub has no branch {branch}").into());
    }
    let tip = String::from_utf8(tip)?;
    let order = walk(
        &tip,
        |id| Ok(has(repo, "snapshots", id)),
        |id| Ok(call("GET", url, &format!("snapshots/{id}"), &[])?.1),
    )?;
    let blobs: HashSet<&String> = order
        .iter()
        .flat_map(|(_, _, s)| s.files.values())
        .collect();
    for h in blobs.into_iter().filter(|h| !has(repo, "objects", h)) {
        let (_, body) = call("GET", url, &format!("objects/{h}"), &[])?;
        check(h, &body)?;
        repo.put_blob(&body)?;
    }
    for (id, body, _) in &order {
        write_atomic(&repo.path(&format!("snapshots/{id}")), body)?;
    }
    merge::merge(repo, &tip)
}
