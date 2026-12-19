use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

use tree_sitter::{Node, Tree};

use crate::Res;

pub fn parse(src: &str, tsx: bool) -> Res<Tree> {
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

pub fn nodes(root: Node) -> Vec<Node> {
    let (mut out, mut stack) = (vec![], vec![root]);
    while let Some(n) = stack.pop() {
        out.push(n);
        let kids: Vec<_> = n.named_children(&mut n.walk()).collect();
        stack.extend(kids.into_iter().rev());
    }
    out
}

pub fn sigs(all: &[Node], src: &str) -> HashMap<usize, (u64, usize)> {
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

pub fn snip(n: Node, src: &str) -> String {
    src[n.byte_range()]
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .chars()
        .take(60)
        .collect()
}

pub fn tokens<'t>(n: Node<'t>) -> Vec<&'t str> {
    n.children(&mut n.walk())
        .filter(|c| !c.is_named())
        .map(|c| c.kind())
        .collect()
}

pub fn at(n: Node) -> String {
    let p = n.start_position();
    format!("{}:{}", p.row + 1, p.column + 1)
}
