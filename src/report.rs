use std::{
    collections::{BTreeSet, HashMap},
    time::{SystemTime, UNIX_EPOCH},
};

use anstream::println;
use anstyle::{AnsiColor, Style};

use serde::Serialize;

use crate::{
    Res,
    store::{Files, Repo, Snapshot, short},
    tree::Op,
};

#[derive(Serialize)]
pub struct Change {
    pub path: String,
    pub status: &'static str,
    pub note: String,
    pub old: Option<String>,
    pub new: Option<String>,
    pub ops: Option<Vec<Op>>,
}

fn paint(c: AnsiColor) -> Style {
    Style::new().fg_color(Some(c.into()))
}

fn color(verb: &str) -> AnsiColor {
    match verb {
        "insert" | "added" => AnsiColor::Green,
        "delete" | "deleted" => AnsiColor::Red,
        "move" => AnsiColor::Blue,
        "rename" => AnsiColor::Cyan,
        _ => AnsiColor::Yellow,
    }
}

fn header(path: &str) {
    let s = paint(AnsiColor::BrightWhite).bold().underline();
    println!("{s}{path}{s:#}");
}

fn note(path: &str, verb: &str, text: &str) {
    let s = paint(color(verb)).bold();
    header(path);
    let sep = if text.is_empty() { "" } else { " " };
    println!("  {s}{verb}{s:#}{sep}{text}");
}

fn ops(path: &str, ops: &[Op]) {
    let (bold, dim) = (Style::new().bold(), Style::new().dimmed());
    let mut groups: Vec<(&str, Vec<&Op>)> = vec![];
    let mut index: HashMap<&str, usize> = HashMap::new();
    for op in ops {
        let i = *index.entry(&op.group).or_insert_with(|| {
            groups.push((&op.group, vec![]));
            groups.len() - 1
        });
        groups[i].1.push(op);
    }
    header(path);
    if groups.is_empty() {
        println!("  {dim}no semantic changes{dim:#}");
    }
    for (group, ops) in groups {
        println!("  {bold}{group}{bold:#}");
        for Op {
            at,
            verb,
            text,
            body,
            ..
        } in ops
        {
            let (strong, tint) = (paint(color(verb)).bold(), paint(color(verb)));
            println!("    {dim}{at:>6}{dim:#} {strong}{verb:<6}{strong:#} {text}");
            for line in body.iter().take(20) {
                println!("{:18}{tint}{line}{tint:#}", "");
            }
            if body.len() > 20 {
                println!("{:18}{dim}… {} more lines{dim:#}", "", body.len() - 20);
            }
        }
    }
}

fn age(time: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(time, |d| d.as_secs());
    let s = now.saturating_sub(time);
    match s {
        0..60 => format!("{s}s ago"),
        60..3600 => format!("{}m ago", s / 60),
        3600..86400 => format!("{}h ago", s / 3600),
        _ => format!("{}d ago", s / 86400),
    }
}

pub fn log(repo: &Repo) -> Res<()> {
    for (id, s) in repo.history()? {
        let old = repo.parent_files(&s)?;
        let added = s.files.keys().filter(|p| !old.contains_key(*p)).count();
        let deleted = old.keys().filter(|p| !s.files.contains_key(*p)).count();
        let changed = s
            .files
            .iter()
            .filter(|(p, h)| old.get(*p).is_some_and(|o| o != *h))
            .count();
        snapshot(&id, &s, &format!("  +{added} ~{changed} -{deleted}"));
    }
    Ok(())
}

pub fn snapshot(id: &str, s: &Snapshot, summary: &str) {
    let (id_style, dim) = (paint(AnsiColor::Yellow), Style::new().dimmed());
    let intent = s.intent.as_deref().unwrap_or("(no intent)");
    println!(
        "{id_style}{}{id_style:#} {dim}{:>7}{dim:#} {intent}{dim}{summary}{dim:#}",
        short(id),
        age(s.time)
    );
    for (label, value) in [("model", &s.model), ("prompt", &s.prompt)] {
        if let Some(v) = value {
            println!("{:21}{dim}{label}: {v}{dim:#}", "");
        }
    }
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

pub fn show(json: bool, changes: &[Change]) -> Res<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(changes)?);
    } else if changes.is_empty() {
        println!("no changes");
    }
    for c in changes.iter().filter(|_| !json) {
        match &c.ops {
            Some(found) => ops(&c.path, found),
            None => note(&c.path, c.status, &c.note),
        }
    }
    Ok(())
}
