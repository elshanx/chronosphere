use crate::{changes::file_change, diff::diff, merge::merge_text, tree::parse};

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

#[test]
fn merging() {
    let base = "function f() { return 1 }\n\nfunction g() { return 1 }\n";
    let ours = "function f() { return 2 }\n\nfunction g() { return 1 }\n";
    let theirs = "function f() { return 1 }\n\nfunction g() { return 3 }\n\nfunction h() {}\n";
    assert_eq!(
        merge_text("a.ts", base, ours, theirs),
        (
            "function f() { return 2 }\n\nfunction g() { return 3 }\n\nfunction h() {}\n".into(),
            true
        )
    );
    let (text, clean) = merge_text("a.ts", base, ours, "function f() { return 9 }\n");
    assert!(
        !clean
            && text.contains(
                "<<<<<<< ours\nfunction f() { return 2 }\n=======\nfunction f() { return 9 }"
            )
    );
}

#[test]
fn lines() {
    let old = "# a\n\nx\ny\n\nz\n";
    let new = "# a\n\nx\nY\nw\n\nz\nend\n";
    let (_, ops) = file_change("r.md", old.as_bytes(), new.as_bytes());
    let got: Vec<String> = (ops.unwrap_or_default().iter())
        .map(|o| format!("{} {} {} {}", o.verb, o.at, o.text, o.body.join("|")))
        .collect();
    assert_eq!(got, ["delete 4:1 y ", "insert 4:1 Y w", "insert 8:1 end "]);
}
