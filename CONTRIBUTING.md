# Working on vitae

This is the guide for changing vitae's code. To *use* vitae, start with
[docs/getting-started.md](docs/getting-started.md); the README is the
reference. `CLAUDE.md` holds the same rules written for coding assistants,
plus the author's own review step (`/check-rs`, a personal skill that is not
in this repo) and the limits of the author's machine.

## Start here

1. Try it on a sample folder (no TeX needed for Markdown):

   ```bash
   cargo run -- --data samples/academic check
   cargo run -- --data samples/academic list talks
   cargo run -- --data samples/academic render long --format md   # samples/academic/out/maya-okafor-long.md
   ```

   `check` warns that the sample's `private.yml` can be read by others:
   git doesn't keep a file's mode. `chmod 600 samples/*/private.yml`
   quiets it.

2. Open the code docs, `docs/code/vitae/index.html`, in a browser: they
   are committed, so there is nothing to build. Their front page
   (`src/lib.rs`) walks from a data folder to a rendered file. Every item
   is documented, private ones too.
3. Read the code in this order:
   - `src/model/mod.rs`: the `Cv` (one field per section) and the `Entry`
     trait every entry type implements.
   - `src/store.rs`: loading a folder and collecting its problems.
   - `src/render/view.rs`: what each CV form shows. Every rule about that
     lives here, not in the templates.
   - `src/edit/mod.rs`: how a change is locked, made, checked and written.
   - `src/cli.rs` and `src/mcp/tools.rs`: the two thin shells over all of
     the above.
4. Look things up here:
   - `CLAUDE.md`'s "Architecture" maps every module.
   - `docs/website.md` explains the website.
   - "Why it is built this way", below, gives the reasons behind the
     decisions you are most likely to question.

## Setting up

- **Rust**: install it with rustup. `rust-toolchain.toml` pins the
  toolchain, and rustup installs that version on first use.
- **pre-commit** (recommended): run `pre-commit install`. Each commit then
  runs fmt, clippy, the tests and rustdoc.
- **Optional tools**, each needed only for what it is listed against:

  | Tool | Needed for |
  |---|---|
  | TeX Live with `xelatex` and `latexmk` (`.github/workflows/ci.yml` lists the Ubuntu packages) | Rendering PDFs; `tests/latex.rs` |
  | `biber` | `tests/latex.rs`, which runs it on the BibTeX vitae writes |
  | Libertinus fonts | The templates' first choice; without them they fall back to Latin Modern |
  | `pdftotext` (poppler-utils) | `tests/latex.rs`, which reads back where pages end |
  | `pandoc` | `tests/pandoc.rs` |
  | `cargo-audit`, `cargo-llvm-cov`, `cargo-mutants` | Advisories, coverage and mutation testing |

- **Memory limits**: the author's desktop runs anything that executes the
  crate's code under `memcap`, a small local wrapper that puts the command
  in a memory-capped cgroup. It is not part of this repo.
  - The pre-commit test hook uses `memcap` when it is on `PATH`, and plain
    `cargo test` otherwise.
  - `.claude/settings.json` adds a Claude Code hook that refuses `cargo
    test`, `cargo mutants` and `cargo nextest` without `memcap` (or
    `systemd-run`). If you use Claude Code here without `memcap`, prefix
    those commands with `systemd-run --user --scope -p MemoryMax=6G`, or
    put a `memcap` script on your `PATH` that runs its arguments.
  - `.cargo/config.toml` caps rustc at 4 jobs for the same reason. Raise
    the cap on a machine with memory to spare, but don't commit the
    change.

## The gate

**Every commit** passes these, and pre-commit runs them:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
scripts/code-docs.sh --check   # rustdoc, -D warnings, private items too; docs/code/ current
```

`docs/code/` holds rustdoc's pages, committed. `scripts/code-docs.sh`
rebuilds them from scratch, and with `--check` (pre-commit and CI) fails
when they differ from what is committed, so a change to the code is
committed with its pages: after the hook fails, `git add docs/code` and
commit again. Never edit the pages by hand.

**CI** runs them on every push, and also:

```bash
cargo clippy --all-targets --no-default-features -- -D warnings   # the build without the MCP server
cargo test --all-features --test latex -- --ignored               # real PDFs: TeX, biber, pdftotext
cargo audit                                                       # advisories against Cargo.lock
```

**Run these by hand** when a change touches what they cover:

- **Markdown output** (`src/render/md.rs`, a `*.md.j2` template): run
  `cargo test --all-features --test pandoc -- --ignored`, which needs
  pandoc.
- **Web code** (`src/fetch/`): run
  `cargo test --all-features --test live -- --ignored`. It calls the real
  doi.org, Crossref and OpenAlex, so CI never runs it.
- **Templates and anything printed into TeX**: run the latex tests before
  you push, if you have TeX installed.
- **Coverage**: run `cargo llvm-cov --all-features --summary-only --
  --include-ignored --skip test_live` (with TeX and pandoc installed). It
  stays at about 98% of lines, so a change brings its own tests.

`cargo lint`, `cargo fmt-check` and `cargo doc-private` are aliases, defined
in `.cargo/config.toml`.

## Rules the code keeps

- **Lints** are enforced by `[lints]` in `Cargo.toml` and by
  `clippy.toml`, and `-D warnings` makes each one an error:
  - functions are at most 30 lines, with cognitive complexity at most 15;
  - every item has docs, private ones too, and public fallible functions
    have an `# Errors` section;
  - outside tests, nothing can panic: no `unwrap`, `expect`, `panic!` or
    unchecked indexing;
  - no `unsafe`.

  If a lint really has to go, put `#[expect(lint, reason = "…")]` on that
  one item.
- **Tests**:
  - Unit tests sit next to the code. Once they grow, they move to a
    `tests.rs` beside the module (`src/edit/papers/tests.rs`). They are
    named `test_<function>_<scenario>`, and share helpers from
    `src/testing.rs`.
  - Integration tests in `tests/` run the binary through `tests/common/`.
  - Tests use made-up people only, never anyone's real CV.
  - No test uses the network except the ignored `tests/live.rs`. HTTP
    goes through the `fetch::Http` trait, and tests answer with
    `fetch::recorded::Recorded`.
- **Fixtures**:
  - `samples/academic/` and `samples/resume/` are complete data folders.
    Many tests read them:
    - unit tests (the export, the MCP tools, queries), through
      `testing::academic()`;
    - the CLI, privacy and Pandoc integration tests, on copies made by
      `common::sample`;
    - `tests/latex.rs`, which builds them.

    Editing a sample can change what those tests expect, and the samples
    must keep building.
  - `tests/fixtures/website/` is the old website's `data/*.yml`, the input
    of `vitae init --from` (`src/import.rs`). Its old shape is the point
    (it still has a `presentations.yml`), so don't modernise it.
  - `tests/fixtures/http/` holds responses for the made-up OpenAlex author
    `A5000000001` and for DOIs under `10.5555`, Crossref's test prefix
    (`Recorded::example_author`).
- **Messages**: an error names the file, the entry (its id or citation
  key) and the field, and says what would be accepted. `vitae check` lists
  every problem rather than stopping at the first.
- **Dependencies** are added with `cargo add`, kept to a curated few, and
  only in the change that first uses them.
- **Commits**: one logical change each, with the gate green. Never use
  `--no-verify`. Anything a user would notice gets a line under
  `[Unreleased]` in `CHANGELOG.md`. Docs change in the same commit as the
  behaviour they describe: the README, `docs/getting-started.md` and
  `docs/website.md`, the command help in
  `src/cli/args.rs`, the MCP tool descriptions in `src/mcp/`, and
  `CLAUDE.md`'s map when a module is added or moved.

## What must stay true

Users rely on these promises, and the tests named here fail when one
breaks.

| Promise | Where it is kept | Guarded by |
|---|---|---|
| `private.yml` reaches only a render with contact details, and a site build reads it only to check that no page publishes it | `export.rs`, `render/`, `site/` | `tests/privacy.rs` (sentinel values) |
| Every value printed into TeX, HTML or Markdown is escaped, and templates never mark data `\| safe` | `render/markup.rs`, `tex.rs`, `html.rs`, `md.rs` | the render and site tests with hostile text; `tests/pandoc.rs`; `tests/latex.rs` |
| A link is only a web or mail address or a path on the website | `link.rs` | its tests, and the `url` filters' |
| In `vitae mcp`, stdout carries nothing but JSON-RPC | `mcp/`, `hooks.rs`, `process.rs` | `tests/mcp.rs` (a noisy hook) |
| A change is checked like `vitae check` before anything is written, under a lock, and only its own file is rewritten | `edit/mod.rs`, `store/write.rs` | the `edit` tests |
| A hand-kept `.bib` keeps its layout: an edit replaces only that entry's text | `model/bib/entry.rs`, `edit/papers.rs` | the `edit/papers` tests; `tests/latex.rs` runs biber on what vitae writes |
| A site build replaces or removes only the files it wrote | `site/write.rs` (the `.vitae-site` manifest) | the site tests |
| No MCP tool writes code that CI runs (the Pages workflow is CLI-only) | `site/workflow.rs` | — |

## Why it is built this way

These are the decisions, made while planning and building vitae, that
still shape the code.

- **Citations are formatted in Rust, not by biber** (`cite.rs`; which
  entries each CV keeps, and their numbering, is `render/view.rs`). That
  keeps bold self-names, award marks, newest-first numbering and the short
  CV's choices in vitae's hands, and the export and the website reuse the
  same text. BibTeX's LaTeX (`{\"o}`, `--`) becomes Unicode once, on the
  way in, and the TeX templates escape it on the way out, so nothing is
  escaped twice.
- **The `.bib` is edited as text.** An edit replaces only that entry's
  `@type{key, …}` span and an add appends, so a hand-kept file keeps its
  layout and still works in a paper's `\addbibresource`. Talks live there
  too, marked `keywords = {talk}` as Zotero writes a presentation, so
  LaTeX can split the same file with `[keyword=talk]`.
- **YAML is rewritten in a canonical form.** serde cannot keep comments,
  so instead of comments each file names its JSON Schema (generated with
  schemars), which gives editors completion and also drives `vitae add`'s
  questions and the MCP `describe_section` tool.
- **What a CV shows is decided in one place**, `render/view.rs`, not in
  the templates, so the TeX, HTML and Markdown forms always agree.
- **Every change is locked, checked whole, then written atomically.** The
  CLI and a running MCP server share the folder, so a lock file
  serialises them, and a change after which `vitae check` would find an
  error writes nothing.
- **Hooks run in their own process group, with output in unnamed
  temporary files.** A timeout then stops everything a hook started, and a
  hook that leaves a program running (a PDF viewer) cannot hang vitae, as
  it would holding a pipe open. `VITAE_HOOK` keeps a hook that runs
  `vitae` from firing hooks again, and a command fires once however many
  entries it changed.
- **A file that might be published fires no hooks unless it is the usual
  one.** A contact render and a trial render (another look, period or
  sections) get names of their own, so a hook that copies the usual PDF
  somewhere public never picks one up.
- **The website is made only from `export::public`**, then checked for any
  value of `private.yml`, so a template, a page of yours or a later change
  cannot leak one without the build failing. It writes by a manifest, so it
  never removes a file it did not write.
- **Site PDFs are dated by the data** (`SOURCE_DATE_EPOCH` from the newest
  data file), so unchanged data rebuilds identical files and a publishing
  hook has nothing to push.
- **The MCP server runs each tool on a blocking thread** of a
  current-thread runtime, so pings and cancellations are still read while
  LaTeX, the network or a hook runs. `main` must not lock stdout for the
  whole run: the transport writes to it, and once deadlocked on that.
- **OpenAlex is read by page number, not cursor.** Cursor paging needs an
  API key; page numbers reach 10,000 works without one, and vitae stops
  with an error past that rather than cutting the list silently.
- **Exit codes:** 0 for success, 1 for a problem in the data or the
  command, 2 for a usage error (clap's), and 3 when something outside
  vitae failed (LaTeX, the network, a hook under `vitae hooks run`), so a
  script can tell the cases apart.

## Recipes

### A new field on a section's entries

1. Add the field to the struct in `src/model/<section>.rs`, with a doc
   comment. The comment becomes the field's description in the JSON
   Schema, and that schema drives `vitae add`'s questions (`prompt.rs`),
   `vitae schema`, the MCP `describe_section` tool and editor completion.
   An optional field follows `news.rs`'s pattern: `Option<…>` with
   `#[serde(default, skip_serializing_if = "Option::is_none")]`.
2. If the value can be wrong (a date, a link checked through `link.rs`),
   check it in the section's `check` function with the `Checker` from
   `problem.rs`.
3. To show the field, put it in the `Document` in `render/view.rs`. Then
   print it in each language's template: `templates/cv.tex.j2`,
   `cv-sections.html.j2` and `cv.md.j2` (or `resume.*`), and
   `templates/site/` for the website.
4. The export carries the field automatically, because it serialises the
   model. A new optional field can't break a reader, so `schema_version`
   stays the same.
5. Add tests beside each change, put the field in a sample if it is worth
   showing, and update the README and the CHANGELOG.

Papers and talks have no struct of their own to add to: their fields are
BibTeX's.

- `src/model/bib.rs` reads a paper (`parse`), and `src/model/bib/talk.rs`
  reads a talk (`read`).
- `src/model/bib/entry.rs` writes an entry.
- `src/edit/papers.rs` lists the fields `vitae add` asks for (`FIELDS`,
  `TALK_FIELDS`). It also refuses, in `READ_NAMES`, the names that
  `vitae list --json` shows for a field, pointing to the BibTeX name to
  set instead.

### A new built-in section

Follow how `news.yml` was added (commit `6c5bd12`, which predates the
HTML and Markdown templates and the website, also listed below). Every
`match` on `Section` is exhaustive, so the compiler finds most of the
places:

- `src/model/<name>.rs`: the entry type (`impl Entry`: its id, summary,
  date and spans), its `FILE` and its `check`.
- `src/model/mod.rs`: a field on `Cv`, plus its check and id assignment.
- `src/model/section.rs`:
  - a `Section` variant, with its names, aliases and file;
  - its place in `BUILT_IN`, which is its default place in `[cv] order`
    (the résumé keeps `RESUME_ORDER`, in `render/view.rs`);
  - `is_opt_in`, if the CVs leave it out unless `[cv] show` names it, as
    they do news.
- `src/store.rs` (`CV_FILES` and reading) and `src/store/write.rs`
  (writing).
- `src/schema.rs`: `NAMES` and its schema.
- `src/edit/entries.rs`: one line in `dispatch`.
- `src/query.rs`: `within`, so that a period trims the section.
- `src/render/view.rs`, and the templates in each language:
  `cv.tex.j2`, `cv-sections.html.j2`, `cv.md.j2` and their `macros.*.j2`.
- `src/export.rs`.
- The website, if the section gets a page:
  - `src/site/theme.rs`: the page list, and when the page shows;
  - `templates/site/pages/<name>.html.j2`, with its line in
    `src/render/html.rs`;
  - the `hide` doc in `src/site/settings.rs`.
- `src/config.rs`: the comments in `SETTINGS_TEMPLATE` that name the
  sections (`order`, and `show` for an opt-in section).
- Tests:
  - next to each of the files above;
  - the samples and `tests/latex.rs`;
  - `tests/privacy.rs`, if the section can hold something kept off the
    website;
  - `src/import/tests.rs`, if `vitae init --from` should bring the file
    along.
- Docs: the README, `samples/README.md`, the CHANGELOG and
  `CLAUDE.md`'s map.

### A setting in `vitae.toml`

- Put the field on its struct, with a doc comment and a default:
  `src/config.rs` (`Settings`, `CvSettings`), `src/style.rs` for
  `[style]`, or `src/site/settings.rs` for `[site]`.
- Add a commented example to `SETTINGS_TEMPLATE` in `src/config.rs`, the
  file `vitae init` writes. Tests parse the template, some with its
  examples uncommented.
- If a value can be wrong, check it from `Settings::check`.
- `vitae schema vitae` picks the field up automatically.

### A command, or an MCP tool

- The logic goes in a library module, never in `cli.rs` or `src/mcp/`.
- **Command**: the clap definition goes in `src/cli/args.rs`, the dispatch
  in `src/cli.rs`.
  - A command that changes or writes something returns its `Event`, so
    that `run_with` fires the hooks.
  - Test it through `tests/cli.rs`.
- **MCP tool**: the work goes in `src/mcp/tools.rs`, as a request struct
  with `deny_unknown_fields` and a JSON Schema, and a JSON object as the
  result. The `#[tool]` wrapper goes in `src/mcp/server.rs`.
  - Say when to use the tool in the server's `instructions`, and add it
    to the README's MCP list.
  - Test it in `tools.rs`'s tests and in `tests/mcp.rs`.
  - Nothing may print to stdout.

### A template change

- The built-in templates are in `templates/`. They are compiled in with
  `include_str!` and listed in `src/render/tex.rs`, `html.rs` (which also
  lists the website's theme) and `md.rs`, so a new file needs a line
  there.
- **Delimiters**: TeX templates use `((( )))`, `((* *))` and `((= =))`;
  HTML and Markdown templates use Jinja's own.
- **Printing**: the formatter escapes every value. Print styled text with
  `| rich` and links with `| url`, never `| safe`.
- A section's look usually changes in all three languages at once
  (`cv.tex.j2`, `cv-sections.html.j2`, `cv.md.j2`).
- The page-break rules are listed at the top of `cv.tex.j2`, and
  `tests/latex.rs` checks them on real PDFs.

### A recorded web response

Write the response by hand, in the shape the service returns, with a
made-up author and DOIs under `10.5555`. Never copy a real person's record.
Put it in `tests/fixtures/http/` and serve it with
`Recorded::default().file(url, status, file)`, or give the text inline with
`.text(…)`. `tests/live.rs` checks that the real services still answer in
that shape.

### The export's shape

In `src/export.rs`, a change a reader could trip over (a field renamed,
removed or changing type) raises `SCHEMA_VERSION`. It also needs a
CHANGELOG line and an update to the README's paragraph on the version. A
new optional field doesn't raise it. `vitae schema export` prints the
JSON Schema, and a test checks the sample export against it.

## Not done yet

- vitae hasn't been released. It is at version 0.1.0, not on crates.io,
  and every change so far is under `[Unreleased]` in the CHANGELOG.
- Shell completions (`vitae completions`, with clap_complete) are not
  built.
