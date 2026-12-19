use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    error::Error,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::{Parser, Subcommand};
use tree_sitter::{Node, Tree};

#[derive(Parser)]
#[command(
    name = "cs",
    version,
    about = "chronosphere: a version control system for AI engineering"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Show a semantic diff between two files")]
    Diff { old: PathBuf, new: PathBuf },
}

type Res<T> = Result<T, Box<dyn Error>>;
type Ids = HashSet<usize>;

fn parse(src: &str, tsx: bool) -> Res<Tree> {
    let lang = if tsx {
        tree_sitter_typescript::LANGUAGE_TSX
    } else {
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT
    };
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&lang.into())?;
    let tree = parser.parse(src, None).ok_or("parser cancelled")?;
    if tree.root_node().has_error() {
        return Err("syntax error".into());
    }
    Ok(tree)
}

fn load(path: &Path) -> Res<(String, Tree)> {
    let with_path = |e: Box<dyn Error>| format!("{}: {e}", path.display());
    let src = fs::read_to_string(path).map_err(|e| with_path(e.into()))?;
    let tree = parse(&src, path.extension().is_some_and(|e| e == "tsx")).map_err(with_path)?;
    Ok((src, tree))
}

fn nodes(root: Node) -> Vec<Node> {
    let (mut out, mut stack) = (vec![], vec![root]);
    while let Some(n) = stack.pop() {
        out.push(n);
        let kids: Vec<_> = n.named_children(&mut n.walk()).collect();
        stack.extend(kids.into_iter().rev());
    }
    out
}

fn sigs(all: &[Node], src: &str) -> HashMap<usize, (u64, usize)> {
    let mut sig: HashMap<usize, (u64, usize)> = HashMap::new();
    for n in all.iter().rev() {
        let (mut h, mut height) = (DefaultHasher::new(), 1);
        n.kind().hash(&mut h);
        if n.named_child_count() == 0 {
            src[n.byte_range()].hash(&mut h);
        }
        for c in n.children(&mut n.walk()) {
            match sig.get(&c.id()) {
                Some(&(ch, ct)) => {
                    ch.hash(&mut h);
                    height = height.max(ct + 1);
                }
                None => c.kind().hash(&mut h),
            }
        }
        sig.insert(n.id(), (h.finish(), height));
    }
    sig
}

fn matches(old: Node, old_src: &str, new: Node, new_src: &str) -> (Ids, Ids) {
    let (old, new) = (nodes(old), nodes(new));
    let (so, sn) = (sigs(&old, old_src), sigs(&new, new_src));
    let mut pool: HashMap<u64, Vec<Node>> = HashMap::new();
    for n in &old {
        pool.entry(so[&n.id()].0).or_default().push(*n);
    }
    let mut order = new.clone();
    order.sort_by_key(|n| Reverse(sn[&n.id()].1));
    let (mut mo, mut mn) = (Ids::new(), Ids::new());
    for n in order {
        if mn.contains(&n.id()) {
            continue;
        }
        if let Some(&o) = pool
            .get(&sn[&n.id()].0)
            .and_then(|c| c.iter().find(|o| !mo.contains(&o.id())))
        {
            mo.extend(nodes(o).iter().map(|d| d.id()));
            mn.extend(nodes(n).iter().map(|d| d.id()));
        }
    }
    (mo, mn)
}

fn show(n: Node, src: &str, done: &Ids, sign: char, depth: usize) {
    let mark = if done.contains(&n.id()) {
        '='
    } else if nodes(n).iter().any(|d| done.contains(&d.id())) {
        '~'
    } else {
        sign
    };
    let text: String = if mark == '~' {
        String::new()
    } else {
        src[n.byte_range()]
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(60)
            .collect()
    };
    println!(
        "{}{}",
        "  ".repeat(depth),
        format!("{mark} {} {text}", n.kind()).trim_end()
    );
    if mark == '~' {
        for c in n.named_children(&mut n.walk()) {
            show(c, src, done, sign, depth + 1);
        }
    }
}

fn run(cli: Cli) -> Res<()> {
    match cli.command {
        Command::Diff { old, new } => {
            let ((os, ot), (ns, nt)) = (load(&old)?, load(&new)?);
            let (mo, mn) = matches(ot.root_node(), &os, nt.root_node(), &ns);
            println!("== {}", old.display());
            show(ot.root_node(), &os, &mo, '-', 0);
            println!("== {}", new.display());
            show(nt.root_node(), &ns, &mn, '+', 0);
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("cs: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unmatched(a: &str, b: &str) -> [Vec<String>; 2] {
        let (ta, tb) = (parse(a, false).unwrap(), parse(b, false).unwrap());
        let (ma, mb) = matches(ta.root_node(), a, tb.root_node(), b);
        let left = |t: &Tree, src: &str, m: &Ids| {
            nodes(t.root_node())
                .into_iter()
                .filter(|n| !m.contains(&n.id()))
                .map(|n| {
                    if n.named_child_count() == 0 {
                        src[n.byte_range()].to_string()
                    } else {
                        n.kind().to_string()
                    }
                })
                .collect()
        };
        [left(&ta, a, &ma), left(&tb, b, &mb)]
    }

    #[test]
    fn matching() {
        assert_eq!(
            unmatched("f(1); g(2);", "g(2); f(1);"),
            [["program"], ["program"]]
        );
        assert_eq!(
            unmatched("a + b;", "a - b;"),
            [["program", "expression_statement", "binary_expression"]; 2]
        );
        assert_eq!(
            unmatched(
                "function getUser(id: number) { return id }",
                "function fetchUser(id: number) { return id }"
            ),
            [
                ["program", "function_declaration", "getUser"],
                ["program", "function_declaration", "fetchUser"]
            ]
        );
        assert_eq!(
            unmatched("x(1);", "x(1); y(2);")[0],
            Vec::<String>::from(["program".to_string()])
        );
    }
}
