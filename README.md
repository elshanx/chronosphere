# chronosphere

A version control system for AI engineering, written in Rust. The command is `cs`.

Git compares files line by line. When an agent renames a function used in 14 places, Git shows 14 changed lines plus every reformatted line around them. chronosphere parses both versions into syntax trees and reports the change itself:

```
src/user.ts
  moved    fn validateEmail   line 12 → line 88
  renamed  getUser → fetchUser (3 call sites)
  changed  fn saveUser: added param `force: boolean`
  ignored  formatting only (22 lines)
```

That output is the goal. The project is at a very early stage, and today `cs` only has a CLI skeleton.

## Plans

Semantic diff comes first. It uses [tree-sitter](https://tree-sitter.github.io/) to parse files and a GumTree style algorithm to match nodes between versions, then prints inserts, deletes, updates, moves and renames. TypeScript is the first supported language.

After that:

- Automatic snapshots of every edit, so agents and humans do not have to decide when to commit.
- The prompt, model, plan and test results stored with each change, so history records why code changed.
- An operation log that can undo any step, merges and rebases included.
- Separate lanes for agents that work in parallel, with conflicts stored as data.

## Prior art

chronosphere borrows ideas from [Jujutsu](https://github.com/jj-vcs/jj), [Pijul](https://pijul.org/), [Difftastic](https://github.com/Wilfred/difftastic) and [GitButler](https://github.com/gitbutlerapp/gitbutler).

## Build

You need a [Rust toolchain](https://rustup.rs/).

```bash
cargo build --release
./target/release/cs --help
```

During development:

```bash
cargo run -- diff old.ts new.ts
```

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.
