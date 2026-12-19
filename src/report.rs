use std::{
    collections::BTreeSet,
    time::{SystemTime, UNIX_EPOCH},
};

use anstream::println;
use anstyle::{AnsiColor, Style};

use crate::{
    Res,
    diff::Op,
    store::{Files, Repo, Snapshot},
};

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

pub fn note(path: &str, verb: &str, text: &str) {
    let s = paint(color(verb)).bold();
    header(path);
    let sep = if text.is_empty() { "" } else { " " };
    println!("  {s}{verb}{s:#}{sep}{text}");
}

pub fn ops(path: &str, ops: Vec<Op>) {
    let (bold, dim) = (Style::new().bold(), Style::new().dimmed());
    let mut groups: Vec<(String, Vec<Op>)> = vec![];
    for op in ops {
        match groups.iter_mut().find(|g| g.0 == op.0) {
            Some(g) => g.1.push(op),
            None => groups.push((op.0.clone(), vec![op])),
        }
    }
    header(path);
    if groups.is_empty() {
        println!("  {dim}no semantic changes{dim:#}");
    }
    for (group, ops) in groups {
        println!("  {bold}{group}{bold:#}");
        for (_, at, verb, text, body) in ops {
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

pub fn snapshot(id: &str, s: &Snapshot, summary: &str) {
    let (id_style, dim) = (paint(AnsiColor::Yellow), Style::new().dimmed());
    let intent = s.intent.as_deref().unwrap_or("(no intent)");
    println!(
        "{id_style}{}{id_style:#} {dim}{:>7}{dim:#} {intent}{dim}{summary}{dim:#}",
        id.get(..12).unwrap_or(id),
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
    let tree = crate::tree::parse(&src, path.ends_with(".tsx"))?;
    Ok((src, tree))
}

pub fn file_diff(path: &str, old: &[u8], new: &[u8]) -> Res<Vec<Op>> {
    let ((os, ot), (ns, nt)) = (parse_file(path, old)?, parse_file(path, new)?);
    Ok(crate::diff::diff(ot.root_node(), &os, nt.root_node(), &ns))
}

pub fn tree_diff(repo: &Repo, old: &Files, new: &Files) -> Res<()> {
    let paths: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    if old == new {
        println!("no changes");
    }
    for path in paths {
        match (old.get(path), new.get(path)) {
            (Some(a), Some(b)) if a == b => {}
            (None, _) => note(path, "added", ""),
            (_, None) => note(path, "deleted", ""),
            (Some(a), Some(b)) => match [".ts", ".tsx"].iter().any(|e| path.ends_with(e)) {
                true => match file_diff(path, &repo.blob(a)?, &repo.blob(b)?) {
                    Ok(found) => ops(path, found),
                    Err(e) => note(path, "changed", &format!("({e})")),
                },
                false => note(path, "changed", ""),
            },
        }
    }
    Ok(())
}
