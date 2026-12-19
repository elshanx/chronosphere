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

Changes to whitespace, `;` and trailing `,` are ignored. If a file only changed its formatting, `cs` says `no semantic changes`. Semantic diff and merge work for TypeScript, TSX, JavaScript, Python, Rust and Go. Other files show as `added`, `deleted` or `changed`.

## Usage

```bash
cs diff old.ts new.ts      # semantic diff of two files
cs init                    # create .chronosphere/ in the current folder
cs commit -m "add force flag" --model claude-opus-5-5 --prompt "add a force flag to saveUser"
cs watch                   # snapshot automatically every time a file changes
cs log                     # snapshots, newest first, with intent, model and prompt
cs diff                    # last snapshot vs. your files
cs diff 6e9c               # one snapshot vs. its parent (any unique id prefix)
cs diff d57f 2860          # two snapshots
cs diff --json             # any diff above as JSON, for scripts and agents
cs ui                      # browse snapshots and diffs at http://localhost:7700
cs timewalk 6e9c           # restore your files to a snapshot or branch
cs branch                  # list branches
cs switch -c experiment    # create a branch here and switch to it
cs switch main             # switch branch
cs merge experiment        # merge a branch, function by function
cs git import              # copy git history into the branch `git`
cs git export              # write this branch to the git branch cs-<branch>
cs hub                     # serve this repo at http://127.0.0.1:7800
cs push http://host:7800   # send this branch to a hub
cs pull http://host:7800   # fetch this branch from a hub and merge it
```

`timewalk`, `switch` and `merge` first save your unsaved work as an autosave snapshot, so they never lose changes. `timewalk` adds a new snapshot instead of rewriting history. A restore never overwrites an untracked or ignored file.

## Merge

`cs merge` splits each file into its top-level declarations and merges them one by one. If you change `f` and an agent changes `g` in the same file, both changes land with no conflict. Only when both sides change the same declaration does `cs` write `<<<<<<<` markers around that declaration. Fix them and run `cs commit` to finish the merge.

## Claude Code

`cs hook` turns every Claude Code edit into a snapshot with the prompt that caused it. Add this to `.claude/settings.json` in a folder where you ran `cs init`:

```json
{
  "hooks": {
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "cs hook" }] }],
    "PostToolUse": [
      {
        "matcher": "Edit|Write|MultiEdit|NotebookEdit|Bash",
        "hooks": [{ "type": "command", "command": "cs hook --model claude-opus-5-5" }]
      }
    ]
  }
}
```

The hook never fails and prints nothing. Outside a chronosphere repo it does nothing.

## Hub

`cs hub` serves the web UI and accepts pushes. It checks that every object and snapshot matches its hash, and it rejects a push that is not a fast-forward. It has no authentication and speaks plain HTTP, so it binds to `127.0.0.1` by default. Put it behind a reverse proxy with TLS and auth before you expose it.

A snapshot stores every file that `.gitignore`, `.git/info/exclude` and your global gitignore do not exclude. Each file is stored once, zstd-compressed, by its BLAKE3 hash in `.chronosphere/objects/`. A snapshot is a JSON file with its parent, time, file hashes, and the optional intent, prompt and model. `cs commit` and `cs watch` skip the snapshot when nothing changed. `cs watch` uses file system events and waits for 300 ms of quiet, so a burst of edits becomes one snapshot.

## How the diff works

1. tree-sitter parses both versions.
2. Identical subtrees match by hash, the tallest first.
3. A changed node pairs with the node that holds most of its matched children, if at least half of their tokens are the same or the two have the same shape.
4. Unpaired children of paired nodes pair by kind.
5. What is left becomes `update`, `insert`, `delete`, `move` and `rename`.

This follows the GumTree algorithm by Falleri et al.

## Not built yet

- Authentication and TLS for the hub.
- Line-level merge for files that have no parser.
- Git export keeps only the first parent of a merge, and file modes are always 100644.
- Delta compression between versions of a file.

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
