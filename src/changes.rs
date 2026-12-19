use std::collections::{BTreeSet, HashMap};

use serde::Serialize;

use crate::{
    Res,
    store::{Files, Repo},
};

#[derive(Serialize)]
pub struct Op {
    pub group: String,
    pub at: String,
    pub verb: &'static str,
    pub text: String,
    pub body: Vec<String>,
}

#[derive(Serialize)]
pub struct Change {
    pub path: String,
    pub status: &'static str,
    pub note: String,
    pub old: Option<String>,
    pub new: Option<String>,
    pub ops: Option<Vec<Op>>,
}

fn parse_file(path: &str, bytes: &[u8]) -> Res<(String, tree_sitter::Tree)> {
    let src = String::from_utf8(bytes.to_vec())?;
    let tree = crate::tree::parse(&src, path)?;
    Ok((src, tree))
}

fn file_diff(path: &str, old: &[u8], new: &[u8]) -> Res<Vec<Op>> {
    let ((os, ot), (ns, nt)) = (parse_file(path, old)?, parse_file(path, new)?);
    Ok(crate::diff::diff(ot.root_node(), &os, nt.root_node(), &ns))
}

fn line_diff(old: &str, new: &str) -> Vec<Op> {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let mut seen: HashMap<&str, (usize, usize, usize)> = HashMap::new();
    a.iter().for_each(|l| seen.entry(l).or_default().0 += 1);
    for (j, l) in b.iter().enumerate() {
        let e = seen.entry(l).or_default();
        (e.1, e.2) = (e.1 + 1, j);
    }
    let pairs: Vec<(usize, usize)> = (a.iter().enumerate())
        .filter_map(|(i, l)| match seen[l] {
            (1, 1, j) => Some((i, j)),
            _ => None,
        })
        .collect();
    let keep = crate::diff::stable(&pairs.iter().map(|p| p.1).collect::<Vec<_>>());
    let anchors = pairs.into_iter().zip(keep).filter(|p| p.1).map(|p| p.0);
    let (mut i, mut j, mut ops) = (0, 0, vec![]);
    let mut run = |verb, at: usize, lines: &[&str]| {
        if let Some((first, rest)) = lines.split_first() {
            ops.push(Op {
                group: "lines".into(),
                at: format!("{}:1", at + 1),
                verb,
                text: first.to_string(),
                body: rest.iter().map(|l| l.to_string()).collect(),
            });
        }
    };
    for (ai, bj) in anchors.chain([(a.len(), b.len())]) {
        let same = |x: &[&str], y: &[&str], back: bool| match back {
            false => x.iter().zip(y).take_while(|p| p.0 == p.1).count(),
            true => x.iter().rev().zip(y.iter().rev()).take_while(|p| p.0 == p.1).count(),
        };
        let pre = same(&a[i..ai], &b[j..bj], false);
        let post = same(&a[i + pre..ai], &b[j + pre..bj], true);
        run("delete", i + pre, &a[i + pre..ai - post]);
        run("insert", j + pre, &b[j + pre..bj - post]);
        (i, j) = (ai + 1, bj + 1);
    }
    ops
}

pub fn file_change(path: &str, old: &[u8], new: &[u8]) -> (String, Option<Vec<Op>>) {
    let mut note = String::new();
    if crate::tree::language(path).is_some() {
        match file_diff(path, old, new) {
            Ok(ops) => return (note, Some(ops)),
            Err(e) => note = format!("({e})"),
        }
    }
    match (std::str::from_utf8(old), std::str::from_utf8(new)) {
        (Ok(o), Ok(n)) => (note, Some(line_diff(o, n))),
        _ => (note, None),
    }
}

pub fn changes(repo: &Repo, old: &Files, new: &Files) -> Res<Vec<Change>> {
    let paths: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    let mut out = vec![];
    for path in paths {
        let (a, b) = (old.get(path), new.get(path));
        let (status, mut note, mut ops) = match (a, b) {
            (Some(a), Some(b)) if a == b => continue,
            (None, _) => ("added", String::new(), None),
            (_, None) => ("deleted", String::new(), None),
            _ => ("changed", String::new(), None),
        };
        if let (Some(a), Some(b)) = (a, b) {
            (note, ops) = file_change(path, &repo.blob(a)?, &repo.blob(b)?);
        }
        out.push(Change {
            path: path.clone(),
            status,
            note,
            old: a.cloned(),
            new: b.cloned(),
            ops,
        });
    }
    Ok(out)
}
