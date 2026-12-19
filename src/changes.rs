use std::collections::BTreeSet;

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

pub fn file_diff(path: &str, old: &[u8], new: &[u8]) -> Res<Vec<Op>> {
    let ((os, ot), (ns, nt)) = (parse_file(path, old)?, parse_file(path, new)?);
    Ok(crate::diff::diff(ot.root_node(), &os, nt.root_node(), &ns))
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
        if let (Some(a), Some(b)) = (a, b)
            && crate::tree::language(path).is_some()
        {
            match file_diff(path, &repo.blob(a)?, &repo.blob(b)?) {
                Ok(found) => ops = Some(found),
                Err(e) => note = format!("({e})"),
            }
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
