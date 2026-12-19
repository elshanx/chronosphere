use std::{cmp::Reverse, collections::HashMap};

use tree_sitter::Node;

use crate::tree::{at, nodes, sigs, snip, tokens};

#[derive(Default)]
struct Map<'a, 'b> {
    o2n: HashMap<usize, Node<'b>>,
    n2o: HashMap<usize, Node<'a>>,
}

impl<'a, 'b> Map<'a, 'b> {
    fn link(&mut self, o: Node<'a>, n: Node<'b>) {
        self.o2n.insert(o.id(), n);
        self.n2o.insert(n.id(), o);
    }

    fn new(old: &[Node<'a>], os: &str, new: &[Node<'b>], ns: &str) -> Self {
        let (so, sn) = (sigs(old, os), sigs(new, ns));
        let mut pool: HashMap<u64, Vec<Node<'a>>> = HashMap::new();
        for o in old {
            pool.entry(so[&o.id()].0).or_default().push(*o);
        }
        let mut order = new.to_vec();
        order.sort_by_key(|n| Reverse(sn[&n.id()].1));
        let mut m = Self::default();
        for n in order.into_iter().take_while(|n| sn[&n.id()].1 > 1) {
            if m.n2o.contains_key(&n.id()) {
                continue;
            }
            let hit = pool
                .get(&sn[&n.id()].0)
                .and_then(|c| c.iter().find(|o| !m.o2n.contains_key(&o.id())));
            if let Some(&o) = hit {
                for (a, b) in nodes(o).into_iter().zip(nodes(n)) {
                    m.link(a, b);
                }
            }
        }
        for o in old.iter().rev().filter(|o| o.named_child_count() > 0) {
            if m.o2n.contains_key(&o.id()) {
                continue;
            }
            let mut votes: HashMap<usize, (Node<'b>, usize)> = HashMap::new();
            for d in nodes(*o).into_iter().skip(1) {
                let mut up = m.o2n.get(&d.id()).and_then(|p| p.parent());
                while let Some(p) = up {
                    if p.kind() == o.kind() && !m.n2o.contains_key(&p.id()) {
                        votes.entry(p.id()).or_insert((p, 0)).1 += 1;
                    }
                    up = p.parent();
                }
            }
            if let Some((n, _)) = votes
                .into_values()
                .max_by_key(|(n, c)| (*c, Reverse(n.start_byte())))
            {
                m.link(*o, n);
            }
        }
        if let (Some(&o), Some(&n)) = (old.first(), new.first())
            && o.kind() == n.kind()
            && !m.o2n.contains_key(&o.id())
            && !m.n2o.contains_key(&n.id())
        {
            m.link(o, n);
        }
        for o in old {
            let Some(&n) = m.o2n.get(&o.id()) else {
                continue;
            };
            let kids: Vec<_> = n.named_children(&mut n.walk()).collect();
            for same in [true, false] {
                for c in o.named_children(&mut o.walk()) {
                    let free = kids.iter().find(|k| {
                        !m.n2o.contains_key(&k.id())
                            && if same {
                                so[&c.id()].0 == sn[&k.id()].0
                            } else {
                                k.kind() == c.kind()
                            }
                    });
                    if let (false, Some(&k)) = (m.o2n.contains_key(&c.id()), free) {
                        if same {
                            for (a, b) in nodes(c).into_iter().zip(nodes(k)) {
                                m.link(a, b);
                            }
                        } else {
                            m.link(c, k);
                        }
                    }
                }
            }
        }
        m
    }
}

fn changed(o: Node, os: &str, n: Node, ns: &str) -> bool {
    match (o.named_child_count(), n.named_child_count()) {
        (0, 0) => os[o.byte_range()] != ns[n.byte_range()],
        (x, y) => x == y && tokens(o) != tokens(n),
    }
}

pub fn diff(old: Node, os: &str, new: Node, ns: &str) -> Vec<String> {
    let (on, nn) = (nodes(old), nodes(new));
    let m = Map::new(&on, os, &nn, ns);
    let mut out = vec![];
    for n in &nn {
        match m.n2o.get(&n.id()) {
            Some(&o) if changed(o, os, *n, ns) => out.push(format!(
                "{} update {} {} → {}",
                at(*n),
                n.kind(),
                snip(o, os),
                snip(*n, ns)
            )),
            None if n.parent().is_none_or(|p| m.n2o.contains_key(&p.id())) => {
                out.push(format!("{} insert {} {}", at(*n), n.kind(), snip(*n, ns)))
            }
            _ => {}
        }
    }
    for o in &on {
        if !m.o2n.contains_key(&o.id()) && o.parent().is_none_or(|p| m.o2n.contains_key(&p.id())) {
            out.push(format!("{} delete {} {}", at(*o), o.kind(), snip(*o, os)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::parse;

    fn ops(a: &str, b: &str) -> Vec<String> {
        let (ta, tb) = (parse(a, false).unwrap(), parse(b, false).unwrap());
        diff(ta.root_node(), a, tb.root_node(), b)
    }

    #[test]
    fn diffing() {
        assert_eq!(
            ops(
                "function getUser(id: number) { return db.find(id) }",
                "function fetchUser(id: number, force: boolean) { return db.find(id) }"
            ),
            [
                "1:10 update identifier getUser → fetchUser",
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
