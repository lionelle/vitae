# CLAUDE.md — working agreement for `vitae`

This file is the contract for how work happens in this repo. Follow it exactly.

## What `vitae` is

A Rust CLI that keeps the facts of one person's CV in a **data folder** outside
this repo — YAML files per section, publications in a `.bib` file — and:

- renders long and short CVs: minijinja templates → `.tex` → `latexmk -xelatex`;
- exports a public JSON snapshot (never `private.yml`) for a website;
- runs hooks from `vitae.toml` after every change;
- serves an MCP server (`vitae mcp`, rmcp over stdio) for adding and querying.

The design and build order are in `docs/PLAN.md`. **The user's CV data never
goes in this repo**; test fixtures use made-up people.

## Workflow — non-negotiable

1. **Run `/check-rs` between steps.** After each build step in `docs/PLAN.md`
   (and each self-contained change inside one), run `/check-rs`, then commit.
   Inside `/check-rs`, use the gate commands from rule 2 (the skill's bare
   `cargo test` is blocked by the memcap hook, and its clippy call is weaker),
   and run its three reviews as one agent (rule 2 under "Machine limits").
2. **The gate is green or the step isn't done.** `cargo fmt --all -- --check`,
   `cargo clippy --all-targets --all-features -- -D warnings`,
   `memcap cargo test --all-features`, and
   `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features --document-private-items`
   must all pass.
3. **Small, reviewable commits.** One logical change per commit. Never commit
   with a failing gate or a skipped hook (`--no-verify` is off-limits).
4. **Tests land with the code.** Unit tests sit next to the code, named
   `test_<fn>_<scenario>`. Integration tests in `tests/` run against
   `tests/fixtures/`. No test touches the user's real data folder, and none
   touches the network except one `#[ignore]`d live-service test that CI never
   runs; HTTP goes through a trait with recorded responses.
5. **New dependencies are curated only**, added with `cargo add` (never
   hand-edited versions), and only in the step that first uses them.

## Machine limits

**Everything that runs this crate's code goes through `memcap`**
(`~/.local/bin`, its own cgroup at MemoryMax=6G):

```
memcap cargo test --all-features
memcap cargo mutants --jobs 1 --file src/store.rs
```

A PreToolUse hook (`.claude/hooks/require-memcap.py`) refuses `cargo test`,
`cargo mutants` and `cargo nextest` without it — it also matches that text
inside heredocs, so write files containing it with the Write tool. Background
on why: an uncapped mutation-testing run took the desktop down three times,
and swap here is zram-only.

The desktop idles around 23 of 31 GB, so:

1. **Never run two cargo commands at once.** `.cargo/config.toml` caps rustc at
   4 jobs; leave it.
2. **At most one subagent at a time.**
3. **One shared `target/`**, never one under `/tmp` (tmpfs, i.e. RAM).
4. **`cargo mutants`**: always under `memcap`, always `--jobs 1`.

## Lint & style policy (enforced, not aspirational)

Declared in `Cargo.toml` `[lints]` and `clippy.toml`; `-D warnings` makes
every warning an error.

- **Functions ≤ 30 lines**, **cognitive complexity ≤ 15**.
- **Docs on every item**, public and private. Public fallible fns document
  `# Errors`. Rustdoc: broken intra-doc links and invalid HTML are denied.
- **No uncaught panics**: `panic!`, `unwrap`, `expect`, `todo!`,
  `unimplemented!`, `unreachable!` and unchecked indexing are denied outside
  tests. Return a `Result`.
- **No `unsafe`** (forbidden).

If a lint genuinely must be suppressed, use a narrowly scoped
`#[expect(..., reason = "...")]` on the specific item — never a crate-wide
relaxation.

## Architecture

The CLI and the MCP server are thin shells over one library, so every write
goes through the same validation and fires the same hooks.

- `src/main.rs` — the binary: parse, run, print errors.
- `src/cli.rs` — clap definitions and dispatch; **no logic**.
- `src/config.rs` — data-folder resolution and `vitae.toml`.
- `src/model/` — one file per section, plus `bib.rs` for publications.
- `src/store.rs` — load, validate, write (atomic, locked), ids.
- `src/edit.rs`, `src/prompt.rs`, `src/fetch.rs` — changes, interactive
  prompts, doi.org/Crossref/OpenAlex.
- `src/render.rs` + `templates/` — LaTeX CVs.
- `src/export.rs`, `src/hooks.rs`, `src/mcp/`.

(Modules are added as their build step lands; this list is the target.)

In `vitae mcp`, **stdout is the JSON-RPC stream**: nothing else may write to
it. Hook output, logs and prompts go to stderr.

## Commands

```bash
cargo build
cargo run -- --help
memcap cargo test --all-features
memcap cargo test --all-features --test latex -- --ignored   # LaTeX builds (step 3+)
cargo lint                                       # clippy, -D warnings
cargo fmt-check
RUSTDOCFLAGS="-D warnings" cargo doc-private     # rustdoc, private items included
pre-commit run --all-files
```
