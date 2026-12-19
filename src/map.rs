use std::{
    cmp::Reverse,
    collections::{HashMap, VecDeque},
    hash::Hash,
};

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
    let (la, lb) = (leaves(a, sa), leaves(b, sb));
    let total = la.len() + lb.len();
    let mut left: HashMap<&str, usize> = HashMap::new();
    for x in lb {
        *left.entry(x).or_default() += 1;
    }
    let common = la
        .into_iter()
        .filter(|x| {
            left.get_mut(x)
                .is_some_and(|c| c.checked_sub(1).map(|r| *c = r).is_some())
        })
        .count();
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

    fn link_all(&mut self, o: Node<'a>, n: Node<'b>) {
        for (a, b) in nodes(o).into_iter().zip(nodes(n)) {
            self.link(a, b);
        }
    }

    fn recover<K: Hash + Eq>(
        &mut self,
        old: &[Node<'a>],
        new: &[Node<'b>],
        old_key: impl Fn(Node<'a>) -> K,
        new_key: impl Fn(Node<'b>) -> K,
        accept: impl Fn(Node<'a>, Node<'b>) -> bool,
        deep: bool,
    ) {
        let mut free: HashMap<(usize, K), VecDeque<Node<'b>>> = HashMap::new();
        for k in new.iter().filter(|k| !self.n2o.contains_key(&k.id())) {
            if let Some(p) = k.parent() {
                free.entry((p.id(), new_key(*k))).or_default().push_back(*k);
            }
        }
        for c in old {
            if self.o2n.contains_key(&c.id()) {
                continue;
            }
            let Some(&np) = c.parent().and_then(|p| self.o2n.get(&p.id())) else {
                continue;
            };
            let Some(q) = free.get_mut(&(np.id(), old_key(*c))) else {
                continue;
            };
            let Some(k) = q.front().copied().filter(|k| accept(*c, *k)) else {
                continue;
            };
            q.pop_front();
            match deep {
                true => self.link_all(*c, k),
                false => self.link(*c, k),
            }
        }
    }

    pub fn new(old: &[Node<'a>], os: &str, new: &[Node<'b>], ns: &str) -> Self {
        let (so, sn) = (sigs(old, os), sigs(new, ns));
        let mut pool: HashMap<u64, VecDeque<Node<'a>>> = HashMap::new();
        for o in old {
            pool.entry(so[&o.id()].0).or_default().push_back(*o);
        }
        let mut order = new.to_vec();
        order.sort_by_key(|n| Reverse(sn[&n.id()].1));
        let mut m = Self::default();
        for n in order.into_iter().take_while(|n| sn[&n.id()].1 > 1) {
            if m.n2o.contains_key(&n.id()) {
                continue;
            }
            let Some(q) = pool.get_mut(&sn[&n.id()].0) else {
                continue;
            };
            let taken = q.iter().take_while(|o| m.o2n.contains_key(&o.id())).count();
            q.drain(..taken);
            if let Some(o) = q.pop_front() {
                m.link_all(o, n);
            }
        }
        for o in old.iter().rev().filter(|o| o.named_child_count() > 0) {
            if m.o2n.contains_key(&o.id()) {
                continue;
            }
            let mut votes: HashMap<usize, (Node<'b>, usize)> = HashMap::new();
            let mut walk = o.walk();
            let parents: Vec<Node<'b>> = o
                .named_children(&mut walk)
                .filter_map(|c| m.o2n.get(&c.id()).and_then(|k| k.parent()))
                .filter(|p| p.kind() == o.kind() && !m.n2o.contains_key(&p.id()))
                .collect();
            for p in parents {
                votes.entry(p.id()).or_insert((p, 0)).1 += 1;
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
        m.recover(
            old,
            new,
            |c| so[&c.id()].0,
            |k| sn[&k.id()].0,
            |_, _| true,
            true,
        );
        m.recover(
            old,
            new,
            |c| c.kind(),
            |k| k.kind(),
            |c, k| c.named_child_count() + k.named_child_count() == 0 || similar(c, os, k, ns),
            false,
        );
        m
    }
}
