use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use crate::{
    map::Map,
    tree::{Op, at, is_owner, nodes, owner, rest, snip, tokens},
};

fn changed(o: Node, os: &str, n: Node, ns: &str) -> bool {
    match (o.named_child_count(), n.named_child_count()) {
        (0, 0) => os[o.byte_range()] != ns[n.byte_range()],
        (x, y) => x == y && tokens(o) != tokens(n),
    }
}

fn stable(pos: &[usize]) -> Vec<bool> {
    let (mut tails, mut prev): (Vec<usize>, Vec<Option<usize>>) = (vec![], vec![None; pos.len()]);
    for (i, &p) in pos.iter().enumerate() {
        let at = tails.partition_point(|&t| pos[t] < p);
        prev[i] = at.checked_sub(1).map(|a| tails[a]);
        match tails.get_mut(at) {
            Some(t) => *t = i,
            None => tails.push(i),
        }
    }
    let mut keep = vec![false; pos.len()];
    let mut i = tails.last().copied();
    while let Some(k) = i {
        keep[k] = true;
        i = prev[k];
    }
    keep
}

fn moves(old: &[Node], m: &Map) -> HashSet<usize> {
    let mut moved = HashSet::new();
    for o in old {
        let Some(&n) = m.o2n.get(&o.id()) else {
            continue;
        };
        if let (Some(op), Some(np)) = (o.parent(), n.parent())
            && m.o2n.get(&op.id()).map(|p| p.id()) != Some(np.id())
            && (m.o2n.contains_key(&op.id()) || m.n2o.contains_key(&np.id()))
        {
            moved.insert(n.id());
        }
        let slot: HashMap<usize, usize> = n
            .named_children(&mut n.walk())
            .enumerate()
            .map(|(i, k)| (k.id(), i))
            .collect();
        let kids: Vec<(usize, usize)> = o
            .named_children(&mut o.walk())
            .filter_map(|c| {
                m.o2n
                    .get(&c.id())
                    .and_then(|k| slot.get(&k.id()).map(|&i| (k.id(), i)))
            })
            .collect();
        let pos: Vec<usize> = kids.iter().map(|k| k.1).collect();
        moved.extend(
            kids.iter()
                .zip(stable(&pos))
                .filter(|(_, keep)| !keep)
                .map(|(k, _)| k.0),
        );
    }
    moved
}

pub fn diff(old: Node, os: &str, new: Node, ns: &str) -> Vec<Op> {
    let (on, nn) = (nodes(old), nodes(new));
    let m = Map::new(&on, os, &nn, ns);
    let moved = moves(&on, &m);
    let renamed = |o: Node, n: Node| n.kind().ends_with("identifier") && changed(o, os, n, ns);
    let mut uses: HashMap<(&str, &str), usize> = HashMap::new();
    for n in &nn {
        if let Some(&o) = m.n2o.get(&n.id())
            && renamed(o, *n)
        {
            *uses
                .entry((&os[o.byte_range()], &ns[n.byte_range()]))
                .or_default() += 1;
        }
    }
    let mut out = vec![];
    for n in &nn {
        let Some(&o) = m.n2o.get(&n.id()) else {
            if n.parent().is_none_or(|p| m.n2o.contains_key(&p.id())) {
                out.push(Op {
                    group: owner(*n, ns),
                    at: at(*n),
                    verb: "insert",
                    text: format!("{} {}", n.kind(), snip(*n, ns)),
                    body: rest(*n, ns),
                });
            }
            continue;
        };
        if moved.contains(&n.id()) {
            out.push(Op {
                group: owner(*n, ns),
                at: at(*n),
                verb: "move",
                text: format!("{} {} (from {})", n.kind(), snip(*n, ns), at(o)),
                body: vec![],
            });
        }
        if renamed(o, *n) {
            let key = (&os[o.byte_range()], &ns[n.byte_range()]);
            if let Some(c) = uses.remove(&key) {
                let places = if c > 1 {
                    format!(" ({c} places)")
                } else {
                    String::new()
                };
                out.push(Op {
                    group: owner(*n, ns),
                    at: at(*n),
                    verb: "rename",
                    text: format!("{} → {}{places}", key.0, key.1),
                    body: vec![],
                });
            }
        } else if changed(o, os, *n, ns) {
            out.push(Op {
                group: owner(*n, ns),
                at: at(*n),
                verb: "update",
                text: format!("{} {} → {}", n.kind(), snip(o, os), snip(*n, ns)),
                body: vec![],
            });
        }
    }
    for o in &on {
        if !m.o2n.contains_key(&o.id()) && o.parent().is_none_or(|p| m.o2n.contains_key(&p.id())) {
            let group = match o.parent().and_then(|p| m.o2n.get(&p.id())) {
                Some(&p) if !is_owner(*o) => owner(p, ns),
                _ => owner(*o, os),
            };
            out.push(Op {
                group,
                at: at(*o),
                verb: "delete",
                text: format!("{} {}", o.kind(), snip(*o, os)),
                body: rest(*o, os),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::parse;

    fn ops(a: &str, b: &str) -> Vec<String> {
        let (ta, tb) = (parse(a, "a.ts").unwrap(), parse(b, "a.ts").unwrap());
        diff(ta.root_node(), a, tb.root_node(), b)
            .into_iter()
            .map(|op| format!("{} {} {}", op.at, op.verb, op.text))
            .collect()
    }

    #[test]
    fn grouping() {
        let (a, b) = (
            "class A { m() { return 1 } } const f = () => 1; let x = 1;",
            "class A { m() { return 2 } } const f = () => 2; let x = 2;",
        );
        let (ta, tb) = (parse(a, "a.ts").unwrap(), parse(b, "a.ts").unwrap());
        let groups: Vec<String> = diff(ta.root_node(), a, tb.root_node(), b)
            .into_iter()
            .map(|op| op.group)
            .collect();
        assert_eq!(groups, ["method A.m", "function f", "top level"]);
        let groups = |a: &str, b: &str, path: &str| -> Vec<String> {
            let (ta, tb) = (parse(a, path).unwrap(), parse(b, path).unwrap());
            diff(ta.root_node(), a, tb.root_node(), b)
                .into_iter()
                .map(|op| op.group)
                .collect()
        };
        assert_eq!(
            groups(
                "class A:\n    def m(self):\n        return 1\n",
                "class A:\n    def m(self):\n        return 2\n",
                "a.py"
            ),
            ["function A.m"]
        );
        assert_eq!(
            groups(
                "impl A { fn m() -> u8 { 1 } }",
                "impl A { fn m() -> u8 { 2 } }",
                "a.rs"
            ),
            ["function A.m"]
        );
        assert_eq!(
            groups(
                "package a\nfunc (s S) M() int { return 1 }\n",
                "package a\nfunc (s S) M() int { return 2 }\n",
                "a.go"
            ),
            ["method M"]
        );
        assert_eq!(
            groups("const f = () => 1;", "const f = () => 2;", "a.js"),
            ["function f"]
        );
    }

    #[test]
    fn diffing() {
        assert_eq!(
            ops(
                "function getUser(id: number) { return db.find(id) }",
                "function fetchUser(id: number, force: boolean) { return db.find(id) }"
            ),
            [
                "1:10 rename getUser → fetchUser",
                "1:32 insert required_parameter force: boolean"
            ]
        );
        assert_eq!(
            ops("a + b;", "a - b;"),
            ["1:1 update binary_expression a + b → a - b"]
        );
        assert_eq!(
            ops("x(1); y(2);", "x(1);"),
            ["1:7 delete expression_statement y(2);"]
        );
        assert_eq!(ops("x(1);", "x(1);"), Vec::<String>::new());
        assert_eq!(
            ops("x(1);", "z(1); x(1);"),
            ["1:1 insert expression_statement z(1);"]
        );
    }
}
