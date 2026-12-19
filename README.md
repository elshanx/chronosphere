# chronosphere

A version control system for AI engineering, written in Rust. The command is `cs`.

Git compares files line by line. When an agent renames a function and moves another one, Git shows every touched line and leaves you to work out what happened. `cs` parses both versions into syntax trees and reports the change itself, grouped by the function or class that holds it:

```
$ cs diff examples/before.ts examples/after.ts
examples/after.ts
  function fetchUser
      3:17 rename getUser → fetchUser (2 places)
  function saveUser
      7:38 insert required_parameter force: boolean
       8:7 insert binary_expression !force && !validateEmail(user.email)
      8:17 move   unary_expression !validateEmail(user.email) (from 12:7)
  function validateEmail
      14:1 move   function_declaration function validateEmail(email: string) { (from 3:1)
```

Changes to whitespace, `;` and trailing `,` are ignored. If a file only changed its formatting, `cs` says `no semantic changes`. TypeScript and TSX are supported so far. Other files show as `added`, `deleted` or `changed`.

## Usage

```bash
cs diff old.ts new.ts      # semantic diff of two files
cs init                    # create .chronosphere/ in the current folder
cs snap -m "add force flag" --model claude-opus-5-5 --prompt "add a force flag to saveUser"
cs watch                   # snapshot automatically every time a file changes
cs log                     # snapshots, newest first, with intent, model and prompt
cs diff                    # last snapshot vs. your files
cs diff 6e9c               # one snapshot vs. its parent (any unique id prefix)
cs diff d57f 2860          # two snapshots
cs diff --json             # any diff above as JSON, for scripts and agents
cs ui                      # browse snapshots and diffs at http://localhost:7700
```

A snapshot stores every file that `.gitignore`, `.git/info/exclude` and your global gitignore do not exclude. Each file is stored once by its BLAKE3 hash in `.chronosphere/objects/`. A snapshot is a JSON file with its parent, time, file hashes, and the optional intent, prompt and model. `cs snap` and `cs watch` skip the snapshot when nothing changed.

## How the diff works

1. tree-sitter parses both versions.
2. Identical subtrees match by hash, the tallest first.
3. A changed node pairs with the node that holds most of its matched children, if at least half of their tokens are the same or the two have the same shape.
4. Unpaired children of paired nodes pair by kind.
5. What is left becomes `update`, `insert`, `delete`, `move` and `rename`.

This follows the GumTree algorithm by Falleri et al.

## Not built yet

- Restore a snapshot into the working folder.
- Branches and merges.
- Languages other than TypeScript.
- Git import and export.
- Compression of stored files.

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
cargo run -- diff examples/before.ts examples/after.ts
cargo test
```

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.
