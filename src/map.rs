use std::{cmp::Reverse, collections::HashMap};

use tree_sitter::Node;

use crate::tree::{nodes, sigs};

fn leaves<'s>(n: Node, src: &'s str) -> Vec<&'s str> {
    nodes(n)
        .into_iter()
        .filter(|d| d.named_child_count() == 0)
        .map(|d| &src[d.byte_range()])
        .collect()
}

fn similar(a: Node, sa: &str, b: Node, sb: &str) -> bool {
    if nodes(a)
        .iter()
        .map(|n| n.kind())
        .eq(nodes(b).iter().map(|n| n.kind()))
    {
        return true;
    }
    let (la, mut lb) = (leaves(a, sa), leaves(b, sb));
    let total = la.len() + lb.len();
    let mut common = 0;
    for x in la {
        if let Some(i) = lb.iter().position(|y| *y == x) {
            lb.swap_remove(i);
            common += 1;
        }
    }
    4 * common >= total
}

#[derive(Default)]
pub struct Map<'a, 'b> {
    pub o2n: HashMap<usize, Node<'b>>,
    pub n2o: HashMap<usize, Node<'a>>,
}

impl<'a, 'b> Map<'a, 'b> {
    fn link(&mut self, o: Node<'a>, n: Node<'b>) {
        self.o2n.insert(o.id(), n);
        self.n2o.insert(n.id(), o);
    }

    pub fn new(old: &[Node<'a>], os: &str, new: &[Node<'b>], ns: &str) -> Self {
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
                .max_by_key(|(n, c)| (*c, Reverse(n.byte_range().len())))
                && similar(*o, os, n, ns)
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
                                    && ((c.named_child_count() == 0 && k.named_child_count() == 0)
                                        || similar(c, os, **k, ns))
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
