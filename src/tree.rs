use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

use tree_sitter::{Language, Node, Tree};

use crate::Res;

pub fn language(path: &str) -> Option<Language> {
    let ext = path.rsplit_once('.')?.1;
    Some(match ext {
        "ts" | "mts" | "cts" => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        "tsx" => tree_sitter_typescript::LANGUAGE_TSX.into(),
        "js" | "mjs" | "cjs" | "jsx" => tree_sitter_javascript::LANGUAGE.into(),
        "py" => tree_sitter_python::LANGUAGE.into(),
        "rs" => tree_sitter_rust::LANGUAGE.into(),
        "go" => tree_sitter_go::LANGUAGE.into(),
        _ => return None,
    })
}

pub fn parse(src: &str, path: &str) -> Res<Tree> {
    let lang = language(path).ok_or("no parser for this file type")?;
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&lang)?;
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

pub fn leaves<'s>(n: Node, src: &'s str) -> Vec<&'s str> {
    nodes(n)
        .into_iter()
        .filter(|d| d.named_child_count() == 0)
        .map(|d| &src[d.byte_range()])
        .collect()
}

pub fn sigs(all: &[Node], src: &str) -> HashMap<usize, (u64, usize)> {
    let mut sig: HashMap<usize, (u64, usize)> = HashMap::new();
    let mut kids: HashMap<usize, Vec<u64>> = HashMap::new();
    let mut height: HashMap<usize, usize> = HashMap::new();
    for n in all.iter().rev() {
        let mut h = DefaultHasher::new();
        n.kind().hash(&mut h);
        if n.named_child_count() == 0 {
            src[n.byte_range()].hash(&mut h);
        }
        kids.remove(&n.id()).unwrap_or_default().hash(&mut h);
        tokens(*n).hash(&mut h);
        let (h, tall) = (h.finish(), height.remove(&n.id()).unwrap_or(0) + 1);
        sig.insert(n.id(), (h, tall));
        if let Some(p) = n.parent() {
            kids.entry(p.id()).or_default().push(h);
            let up = height.entry(p.id()).or_default();
            *up = (*up).max(tall);
        }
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

pub fn rest(n: Node, src: &str) -> Vec<String> {
    let start = src[..n.start_byte()].rfind('\n').map_or(0, |i| i + 1);
    let indent: String = src[start..]
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    src[n.byte_range()]
        .lines()
        .skip(1)
        .map(|l| {
            l.strip_prefix(indent.as_str())
                .unwrap_or(l.trim_start())
                .to_string()
        })
        .collect()
}

pub fn tokens<'t>(n: Node<'t>) -> Vec<&'t str> {
    n.children(&mut n.walk())
        .filter(|c| !c.is_named() && !matches!(c.kind(), ";" | ","))
        .map(|c| c.kind())
        .collect()
}

pub fn at(n: Node) -> String {
    let p = n.start_position();
    format!("{}:{}", p.row + 1, p.column + 1)
}

fn word(n: Node) -> Option<&'static str> {
    match n.kind() {
        "function_declaration"
        | "generator_function_declaration"
        | "function_definition"
        | "function_item" => Some("function"),
        "class_declaration" | "abstract_class_declaration" | "class_definition" => Some("class"),
        "method_definition" | "method_declaration" => Some("method"),
        "interface_declaration" | "trait_item" => Some("interface"),
        "type_alias_declaration" | "type_spec" => Some("type"),
        "enum_declaration" | "enum_item" => Some("enum"),
        "struct_item" => Some("struct"),
        "impl_item" => Some("impl"),
        "mod_item" => Some("module"),
        "variable_declarator"
            if n.child_by_field_name("value")
                .is_some_and(|v| matches!(v.kind(), "arrow_function" | "function_expression")) =>
        {
            Some("function")
        }
        _ => None,
    }
}

pub fn is_owner(n: Node) -> bool {
    word(n).is_some()
}

pub fn owner(n: Node, src: &str) -> String {
    let (mut names, mut kind, mut cur) = (vec![], None, Some(n));
    while let Some(c) = cur {
        if let Some(w) = word(c) {
            kind.get_or_insert(w);
            names.push(
                c.child_by_field_name("name")
                    .or_else(|| c.child_by_field_name("type"))
                    .map_or("?", |x| &src[x.byte_range()]),
            );
        }
        cur = c.parent();
    }
    names.reverse();
    kind.map_or("top level".into(), |k| format!("{k} {}", names.join(".")))
}
