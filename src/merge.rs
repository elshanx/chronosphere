use std::collections::{BTreeSet, HashMap, HashSet};

use crate::{
    Res,
    store::{Files, Repo, short},
    tree::{is_owner, nodes, owner, parse},
};

type Chunks<'s> = Vec<(String, &'s str)>;

fn chunks<'s>(src: &'s str, path: &str) -> Res<Chunks<'s>> {
    let tree = parse(src, path)?;
    let root = tree.root_node();
    let (mut out, mut seen, mut prev): (Chunks, HashMap<String, usize>, usize) =
        (vec![], HashMap::new(), 0);
    for c in root.named_children(&mut root.walk()) {
        let all = nodes(c);
        let key = match all.iter().find(|n| is_owner(**n)) {
            Some(n) => owner(*n, src),
            None => {
                let leaf = all.iter().find(|n| n.named_child_count() == 0);
                format!("{} {}", c.kind(), leaf.map_or("", |l| &src[l.byte_range()]))
            }
        };
        let n = seen.entry(key.clone()).or_default();
        *n += 1;
        out.push((format!("{key}#{n}"), &src[prev..c.end_byte()]));
        prev = c.end_byte();
    }
    out.push(("end".into(), &src[prev..]));
    Ok(out)
}

fn conflict(o: &str, t: &str) -> String {
    let body = |s: &str| s.trim_matches('\n').to_string();
    let lead = match o.is_empty() {
        true => t,
        false => o,
    };
    let lead = &lead[..lead.len() - lead.trim_start_matches('\n').len()];
    format!(
        "{lead}<<<<<<< ours\n{}\n=======\n{}\n>>>>>>> theirs",
        body(o),
        body(t)
    )
}

fn pick<'s>(b: Option<&'s str>, o: Option<&'s str>, t: Option<&'s str>) -> Option<Option<&'s str>> {
    match () {
        _ if o == t || t == b => Some(o),
        _ if o == b => Some(t),
        _ => None,
    }
}

pub fn merge_text(path: &str, base: &str, ours: &str, theirs: &str) -> (String, bool) {
    let (Ok(b), Ok(o), Ok(t)) = (chunks(base, path), chunks(ours, path), chunks(theirs, path))
    else {
        return (conflict(ours, theirs) + "\n", false);
    };
    let (bm, om, tm): (HashMap<_, _>, HashMap<_, _>, HashMap<_, _>) = (
        b.iter().cloned().collect(),
        o.iter().cloned().collect(),
        t.iter().cloned().collect(),
    );
    let mut inserts: HashMap<Option<&str>, Vec<&str>> = HashMap::new();
    let mut anchor = None;
    for (k, _) in &t {
        match om.contains_key(k) {
            true => anchor = Some(k.as_str()),
            false => inserts.entry(anchor).or_default().push(k),
        }
    }
    let mut order: Vec<&str> = inserts.remove(&None).unwrap_or_default();
    for (k, _) in &o {
        order.push(k);
        order.extend(inserts.remove(&Some(k.as_str())).unwrap_or_default());
    }
    let (mut out, mut clean) = (String::new(), true);
    for k in order {
        let (bs, os, ts) = (bm.get(k).copied(), om.get(k).copied(), tm.get(k).copied());
        match pick(bs, os, ts) {
            Some(text) => out.push_str(text.unwrap_or("")),
            None => {
                clean = false;
                out.push_str(&conflict(os.unwrap_or(""), ts.unwrap_or("")));
            }
        }
    }
    (out, clean)
}

fn base(repo: &Repo, ours: &str, theirs: &str) -> Res<Option<String>> {
    let seen: HashSet<String> = repo.ancestors(theirs)?.into_iter().collect();
    Ok(repo.ancestors(ours)?.into_iter().find(|a| seen.contains(a)))
}

pub fn merge(repo: &Repo, name: &str) -> Res<String> {
    let theirs = repo.resolve(name)?;
    repo.autosave(&format!("merge {name}"))?;
    let Some(ours) = repo.head()? else {
        repo.checkout(&repo.load(&theirs)?.files)?;
        repo.set_head(&theirs)?;
        return Ok(format!("fast-forward to {}", short(name)));
    };
    let base = base(repo, &ours, &theirs)?;
    if base.as_deref() == Some(&theirs) {
        return Ok("already up to date".into());
    }
    if base.as_deref() == Some(&ours) {
        repo.checkout(&repo.load(&theirs)?.files)?;
        repo.set_head(&theirs)?;
        return Ok(format!("fast-forward to {}", short(name)));
    }
    let bf = base.map_or(Ok(Files::new()), |b| repo.load(&b).map(|s| s.files))?;
    let (of, tf) = (repo.load(&ours)?.files, repo.load(&theirs)?.files);
    let paths: BTreeSet<&String> = bf.keys().chain(of.keys()).chain(tf.keys()).collect();
    let (mut files, mut conflicts) = (Files::new(), vec![]);
    for path in paths {
        let (b, o, t) = (bf.get(path), of.get(path), tf.get(path));
        let chosen = match (
            pick(
                b.map(|s| s.as_str()),
                o.map(|s| s.as_str()),
                t.map(|s| s.as_str()),
            ),
            o,
            t,
        ) {
            (Some(h), _, _) => h.map(str::to_string),
            (None, Some(o), Some(t)) => {
                let text = |h: Option<&String>| -> Res<String> {
                    h.map_or(Ok(String::new()), |h| Ok(String::from_utf8(repo.blob(h)?)?))
                };
                let (merged, clean) = merge_text(path, &text(b)?, &text(Some(o))?, &text(Some(t))?);
                if !clean {
                    conflicts.push(path.clone());
                }
                Some(repo.put_blob(merged.as_bytes())?)
            }
            (None, kept, other) => {
                conflicts.push(format!(
                    "{path} (deleted on one side, kept the changed side)"
                ));
                kept.or(other).cloned()
            }
        };
        if let Some(h) = chosen {
            files.insert(path.clone(), h);
        }
    }
    repo.checkout(&files)?;
    std::fs::write(repo.path("MERGE"), &theirs)?;
    if conflicts.is_empty() {
        repo.snap(crate::store::Snapshot {
            intent: Some(format!("merge {name}")),
            ..Default::default()
        })?;
        return Ok(format!("merged {}", short(name)));
    }
    Ok(format!(
        "conflicts in:\n  {}\nfix the <<<<<<< markers, then run `cs snap`",
        conflicts.join("\n  ")
    ))
}

#[cfg(test)]
mod tests {
    use super::merge_text;

    #[test]
    fn merging() {
        let base = "function f() { return 1 }\n\nfunction g() { return 1 }\n";
        let ours = "function f() { return 2 }\n\nfunction g() { return 1 }\n";
        let theirs = "function f() { return 1 }\n\nfunction g() { return 3 }\n\nfunction h() {}\n";
        assert_eq!(
            merge_text("a.ts", base, ours, theirs),
            (
                "function f() { return 2 }\n\nfunction g() { return 3 }\n\nfunction h() {}\n"
                    .into(),
                true
            )
        );
        let (text, clean) = merge_text("a.ts", base, ours, "function f() { return 9 }\n");
        assert!(
            !clean
                && text.contains(
                    "<<<<<<< ours\nfunction f() { return 2 }\n=======\nfunction f() { return 9 }"
                )
        );
    }
}
