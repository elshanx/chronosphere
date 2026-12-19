use std::{
    collections::HashMap,
    time::{SystemTime, UNIX_EPOCH},
};

use anstream::println;
use anstyle::{AnsiColor, Style};

use crate::{
    Res,
    changes::{Change, Op},
    store::{Repo, Snapshot, short},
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
