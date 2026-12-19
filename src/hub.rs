use std::{collections::HashSet, fs};

use crate::{
    Res,
    http::request,
    merge,
    refs::is_id,
    store::{Repo, Snapshot, hash, short, write_atomic},
};

pub fn check(id: &str, body: &[u8]) -> Res<()> {
    match is_id(id) && hash(body) == id {
        true => Ok(()),
        false => Err(format!("content does not match {}", short(id)).into()),
    }
}

pub fn has(repo: &Repo, kind: &str, id: &str) -> bool {
    is_id(id) && repo.path(&format!("{kind}/{id}")).exists()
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
    let tip = repo.head()?.ok_or("no snapshots yet (run `cs commit`)")?;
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
