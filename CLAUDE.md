# CLAUDE.md — working agreement for `vitae`

This file is the contract for how work happens in this repo. Follow it exactly.

## What `vitae` is

A Rust CLI that keeps the facts of one person's CV in a **data folder** outside
this repo — YAML files per section, publications and talks in a `.bib`
file — and:

- renders long and short academic CVs and a one-page résumé: minijinja
  templates → `.tex` → `latexmk -xelatex`, or the TeX, one HTML page or
  Markdown;
- builds a static website from the same public data (`vitae site`), with
  the user's own pages, published with GitHub Pages or anywhere;
- serves an MCP server (`vitae mcp`, rmcp over stdio) for adding and querying;
- and, as advanced options, exports a public JSON snapshot (never
  `private.yml`) and runs hooks from `vitae.toml` after every change,
  render, export and site build.

The user docs are the README (the reference), `docs/getting-started.md`
and `docs/website.md` (`docs/README.md` lists them, with `docs/code/`, the
generated code docs, committed). They put the website ahead of hooks and the JSON
export, which they treat as advanced; keep that order. `CONTRIBUTING.md`
is the same agreement for people: setup, the gate, the promises tests
guard, why it is built this way, and recipes for the usual changes (a
field, a section, a setting, a command or MCP tool, a template); keep the
two in step. **The user's CV data never goes
in this repo**; test fixtures use made-up people.

## Workflow — non-negotiable

1. **Run `/check-rs` between steps.** After each self-contained change (each
   step of a plan, when working from one), run `/check-rs`, then commit.
   Inside `/check-rs`, use the gate commands from rule 2 (the skill's bare
   `cargo test` is blocked by the memcap hook, and its clippy call is weaker),
   and run its three reviews as one agent (rule 2 under "Machine limits").
2. **The gate is green or the step isn't done.** `cargo fmt --all -- --check`,
   `cargo clippy --all-targets --all-features -- -D warnings` (CI also runs
   it with `--no-default-features`), `memcap cargo test --all-features`, and
   `scripts/code-docs.sh --check` (`RUSTDOCFLAGS="-D warnings" cargo doc
   --no-deps --all-features --document-private-items`, copied into the
   committed `docs/code/`, which must then match what is staged) must all
   pass. A code change is committed with its rebuilt `docs/code/`.
3. **Small, reviewable commits.** One logical change per commit. Never commit
   with a failing gate or a skipped hook (`--no-verify` is off-limits).
4. **Tests land with the code.** Unit tests sit next to the code, named
   `test_<fn>_<scenario>`. Integration tests in `tests/` run the binary on
   copies of `samples/` or on new folders; `tests/fixtures/` holds the old
   website's data (`init --from`'s input) and recorded HTTP. Shared setup
   lives in `src/testing.rs` (unit tests) and `tests/common/` (integration
   tests). No
   test touches the user's real data folder, and none touches the network
   except one `#[ignore]`d live-service test that CI never runs; HTTP goes
   through a trait with recorded responses.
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

- `src/main.rs` — the binary: parse, run, print the error once, exit 1 or 3.
- `src/lib.rs` — the module list and the crate's front page, which
  `scripts/code-docs.sh` opens on; keep it in step when a module is added or
  moved.
- `src/cli.rs` (+ `cli/args.rs`, the clap definitions) — dispatch, printing
  and firing hooks; **no logic**.
- `src/error.rs`, `src/problem.rs` — the error type; per-file problems and
  the `Checker` every section's check uses.
- `src/config.rs` — data-folder resolution and `vitae.toml`.
- `src/style.rs` — `[style]`: the look (`plain`, `fancy`), palettes and
  colours, and one render's `StyleOverride`, settled into `doc.style` for
  the templates.
- `src/date.rs` (+ `date/period.rs`), `src/id.rs` — the one `Date` type,
  and the `Period` (`--year`, `--from`, `--to`) that keeps entries by the
  `Span`s they cover (`Entry::spans`); entry ids and slugs.
- `src/model/` — one file per section; `custom.rs` (user-defined sections),
  `section.rs` (names and aliases), `private.rs`, `bib.rs` (reading
  `publications.bib`: papers, and the talks in `bib/talk.rs`, the entries
  whose `keywords` include `talk`; `bib/entry.rs` writes one entry as
  text).
- `src/store.rs` + `store/write.rs`, `src/fsutil.rs` — load and validate;
  locked writes; optional reads and atomic file writes (`fsutil`).
- `src/check.rs`, `src/query.rs`, `src/schema.rs` — check, list/query
  (and `within`, the part of a CV a period keeps) and schema, shared with
  the MCP tools.
- `src/init.rs`, `src/import.rs` — `init` and the one-time website import
  (`import/talks.rs`: its old `presentations.yml` into talk entries).
- `src/edit/` — changes: `mod.rs` (lock, load, change, validate, write one
  file), `fields.rs` (`--set`/`--unset`/`--push` applied through an entry's
  JSON form), `entries.rs` (add/update/end for every YAML section through one
  generic `dispatch`), `papers.rs` (the same for `.bib` entries, papers and
  talks, by BibTeX field name, read-back names such as `event` refused,
  spliced in as text through `model/bib/entry.rs`).
- `src/fetch/` — the web: the `Http` trait (`Web` in use, `recorded::Recorded`
  in tests, replaying `tests/fixtures/http/`), doi.org and `crossref.rs` for a
  DOI, `openalex.rs` for an author's works; both map to one `Work`.
- `src/pubs.rs` — `pubs import`/`sync`: match works to the `.bib`'s papers
  (and talks by OpenAlex id), import the new ones marked `cvreview`.
- `src/prompt.rs` — questions for `vitae add`, generated from each entry
  type's JSON Schema, behind the `Ask` trait (`Terminal` is dialoguer).
- `src/rich.rs`, `src/cite.rs` — styled text; citations and talks for the
  CVs and the export.
- `src/latex.rs` — TeX's special characters, shared by templates and BibTeX.
- `src/render/` + `templates/` — `mod.rs` (render: options, file names, the
  flow, a period's or some sections' render), `format.rs` (the formats,
  `pdf`, `tex`, `html` and `md`, and their template languages), `pdf.rs`
  (latexmk),
  `view.rs` (what each form shows: every rule lives here, a period's and
  the named sections' too), `tex.rs`, `html.rs` and `md.rs` (each
  language's escaping, styled text and `url` filter),
  `markup.rs` (the minijinja environment, formatter and override loader
  they share), `catalog.rs` (every choice a render takes, for
  `render --list` and `render_options`); templates `macros`, `cv` (the
  layout the forms share: TeX's for long and short, HTML's and Markdown's
  for all three), `long`, `short`, `resume`, each as `.tex.j2`,
  `.html.j2` and `.md.j2` (plus `cv-sections.html.j2`, the HTML CV's body
  the site's CV page shares, and `cv.css.j2`, its style); the website's
  theme is in `templates/site/`.
- `src/tools.rs` — external programs on `PATH`.
- `src/link.rs` — what a link may be (web addresses, site paths, `mailto:`),
  for the checks, the TeX, HTML and Markdown writers and the `url` filters
  (and `percent_encode`), and what a
  Markdown page's links may be (`is_page_link`: relative ones too, never
  another scheme).
- `src/process.rs` — running a program (a hook, latexmk) in its own process
  group, output in unnamed temporary files, stopped with what it started
  after its time limit.
- `src/site/` — `vitae site build` and `serve`: `mod.rs` (`render_site`
  renders every file in memory and checks for private values; `build`
  writes it),
  `plan.rs` (which pages, built-in or the user's, and the menu), `init.rs`
  (`vitae site init`: start a site, replacing nothing),
  `settings.rs` (`[site]`, its folder names), `pages.rs` (the user's
  `site/pages/`: front matter, addresses), `markdown.rs` (pulldown-cmark,
  links made safe), `theme.rs` (the built-in pages, the theme's file names,
  and the site's template environment; the theme's files are HTML
  templates in `templates/site/`, listed in `render/html.rs`), `icons.rs`
  (the footer's built-in SVG icons), `workflow.rs` (`vitae site workflow`:
  the GitHub Pages workflow from `templates/github/vitae-site.yml`, CLI
  only), `write.rs`
  (static files, the private-value check, the manifest-kept output
  folder), `serve.rs` (`vitae site serve`: builds into
  `out/site-preview`, serves it on 127.0.0.1 with `tiny_http` to this
  machine's names only, rebuilds when a data file's time changes, reloads
  the page; `reply`, `resolve` and `allowed_host` decide what a request
  gets, without a socket; the CLI prints each build). Every page comes from
  `export::public`, never from `private.yml`.
- `src/export.rs` — the public JSON snapshot (`schema_version`, cited
  entries, what `site: false` and `cvreview` leave out); never reads
  `private.yml`. `tests/privacy.rs` guards that with sentinel values.
- `src/hooks.rs` — runs `vitae.toml`'s hooks for an `Event` (`fire`): the
  environment, a time limit (the process group is killed), output
  captured, nothing fired while `VITAE_HOOK` is set. The CLI fires them from
  `run_with`: commands that change or write something return the `Event`.
- `src/mcp/` — `vitae mcp` (feature `mcp`): `tools.rs` holds what each tool
  does over the library (tested with recorded HTTP), `server.rs` the rmcp
  wrappers, `mod.rs` the stdio runtime. `tests/mcp.rs` drives the binary
  over JSON-RPC and checks a noisy hook stays off stdout. `main.rs` must not
  lock stdout for the whole run: the transport writes to it.

In templates every printed value is escaped for the language, TeX, HTML or
Markdown, by one formatter (`render/markup.rs`) that ignores `{% autoescape
false %}`; only macro output, `| rich` and the site's `icon()` (built-in SVG
constants) print as the language, and `| url` lets only a safe link target
through (in TeX already escaped, in HTML escaped as it prints, in Markdown
percent-encoded). Keep it that way: a template must never mark CV data
`| safe` (every environment removes it, and `tojson`).

In `vitae mcp`, **stdout is the JSON-RPC stream**: nothing else may write to
it. Hook output comes back in the tool results (and goes to stderr in the
CLI), the programs vitae runs never inherit stdout, and nothing prompts.

## Commands

```bash
cargo build
cargo run -- --help
memcap cargo test --all-features
memcap cargo test --all-features --test latex -- --ignored   # real PDFs (biber, pdftotext), samples included
memcap cargo test --all-features --test pandoc -- --ignored  # Markdown read by seven Pandoc readers (needs pandoc)
memcap cargo test --all-features --test live -- --ignored    # the real doi.org/Crossref/OpenAlex; never in CI
cargo lint                                       # clippy, -D warnings
cargo fmt-check
RUSTDOCFLAGS="-D warnings" cargo doc-private     # rustdoc, private items included
scripts/code-docs.sh                             # the same, from scratch, into docs/code/ (committed; --check: fail if it changed)
cargo audit                                      # RustSec advisories against Cargo.lock (CI runs it too)
pre-commit run --all-files
```
