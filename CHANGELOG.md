# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Docs: `docs/getting-started.md` walks from installing vitae to a
  rendered CV and a published website, then an assistant, with hooks and
  the JSON export under Advanced; `docs/website.md` is the website's guide,
  and `docs/README.md` lists every guide. The README puts the website
  ahead of the export and hooks, now its Advanced section.

- Talks in `publications.bib`: an entry whose `keywords` include `talk` is a
  talk, written as Zotero writes a presentation (`@unpublished`, `type`,
  `eventtitle`, `venue`; vitae adds `eventdates`), so LaTeX can split the
  same file with `\printbibliography[keyword=talk]` and `[notkeyword=talk]`.
  Talks are never numbered with the publications, share the file's keys,
  honour `cvshort` and `cvreview`, and print with their speakers like
  authors (`self_names` in bold). `vitae add talk` (and the MCP
  `add_entry`) writes one; at a terminal it asks for `type`, `title`,
  `author`, `eventtitle`, `venue`, `date` and `eventdates`. An edit names a
  key in its own section, and editing an entry's `keywords` moves it
  between papers and talks. The line after the talks is `[cv] talks_note`
  in `vitae.toml`.
- Markdown: `vitae render … --format md` (or `markdown`) writes the CV as
  Markdown, from templates `NAME.md.j2` like the TeX and HTML ones. Every
  value is escaped so it reads as its own text in CommonMark, GitHub,
  Pandoc, the original Markdown, Python-Markdown and kramdown (it never
  makes a link, bare or not, a mention, HTML, a heading, a list, an
  admonition, emphasis, a table, a citation or an attribute list), links
  are limited to web and mail addresses, and publications are numbered as
  in the CV. The MCP `render` tool returns the Markdown's text with the
  file, except with contact details, which stay in their owner-only file.
  `tests/pandoc.rs` (ignored; needs pandoc) reads a hostile render with
  seven Pandoc readers.
- Periods and sections: `vitae render --year 2006` (or `--from DATE --to
  DATE`, with any date vitae reads, such as an academic year `--from
  2025-07 --to 2026-06`) keeps what falls in that period: talks and papers
  by date, positions, roles and projects while they ran, courses with the
  terms taught in it; the period goes under the name, and the short CV
  counts its recent years back from the period's end. `--section
  talks,service` keeps only those sections, even ones the CV leaves out,
  and refuses one the form never shows. Both go into the file name and fire
  no hooks, in every format and in the MCP `render` tool. A public file
  can no longer be named like a contact one (a section called `contact`).
- `vitae list --year`, `--from` and `--to` (`--since` is `--from`'s alias,
  and now takes any date): with a period or `--text` and no section, every
  section's entries that pass, also in the MCP `query` tool, whose
  `section` is now optional.
- `vitae site workflow [--branch BRANCH]` adds
  `.github/workflows/vitae-site.yml`: on every push to the repository's
  branch it installs the newest vitae (built once per commit and cached),
  builds the site without hooks or PDFs (they stay local) and publishes it
  with GitHub Pages; Pages rights go to the deploy job only. It replaces
  only a workflow it wrote, refuses a data folder inside another git
  repository, warns when `private.yml` is not in `.gitignore`, and is
  CLI-only (no MCP tool writes code that CI runs). `vitae init` asks whether
  to add it at a terminal; `vitae init --workflow` adds it without asking.
- `[site] nav_hide` keeps a built-in page but leaves it out of the menu
  (`["projects"]`), and `[site] service_notes = true` publishes service
  roles' notes on the service page (and in `vitae export`, which follows
  the website); both are off by default.
- MCP tools for the website: `site_pages` lists the pages a build would make
  (address, title, the built-in page it is or replaces, its file, its menu
  place), and `site_build` builds the site into `[site] out` (never a folder
  the client names, nor one that is or goes through a symbolic link) and
  fires the `site` hooks. `docs/website.md` shows how to publish with GitHub Actions and
  Pages.
- `vitae site serve [--port 8080] [--pdf]` previews the website while you
  edit: it builds into `out/site-preview/`, serves it on 127.0.0.1 only,
  builds again when a data file changes, and the open page reloads itself;
  a failed build shows its error on the page and keeps the last good build
  served. It fires no hooks.
- `vitae site init` starts a website without replacing anything: a home
  page introduction in `site/pages/index.md`, `site/static/`,
  `site/templates/`, and the commented `[site]` block in a `vitae.toml`
  that has none. `docs/website.md` is the guide; `samples/academic` has a site
  with an introduction, a page of its own and a photo.
- `vitae site build`: a static website of the CV, from the same data and in
  the `[style]` colours: home (photo, roles, interests, highlighted
  projects, latest papers and news), research, teaching (each course with
  the terms it was taught), service, projects,
  news, and (with `[site] show = ["cv"]`, as a whole site is a CV already)
  a CV page with the long CV and its PDFs. Pages of your own go in
  `site/pages/` (Markdown or HTML with front matter, each a template that
  can show your data), files in `site/static/` are copied, and
  `site/templates/` replaces any file of the theme. `[site]` in
  `vitae.toml` sets the title, address, photo, menu, footer links (drawn as
  icons: GitHub, LinkedIn, Google Scholar, email, university, or an image
  of yours), PDFs, hidden pages and the "Built with vitae" credit, which
  links to vitae's repository. The site comes from the
  public data only (`export::public`), a build that would publish a value of
  `private.yml` fails (CV values are escaped so that, printed into a
  Markdown page, they cannot form a link, an image or a block), `[site]
  out` may not be the renders' `out/` (where a CV with contact details
  goes), and the output folder is kept by a manifest, so a
  build touches only its own files. A `site` hook event fires when a build
  changed something. With `[site] url` the build writes a `sitemap.xml`,
  and the home page carries schema.org `Person` data for search engines.
- PDFs carry the date of the data's last change (`SOURCE_DATE_EPOCH`), so
  the same data builds the same file.
- HTML: `vitae render long --format html` (and `short`, `resume`, the MCP
  `render` tool's `format: "html"`) writes the CV as one web page, its
  style inside it, in the same look and colours as the PDF. Templates are
  `NAME.html.j2`, with Jinja's own delimiters, every value HTML-escaped and
  links limited to web and mail addresses; a file in `<data>/templates/`
  replaces a built-in one as for TeX. `render --list` shows the templates
  of each language, and replaced pieces carry theirs (`cv.tex`).
- Projects: `projects.yml` keeps what you lead or helped build (`title`,
  and optionally `description`, `url`, `links`, `role`, `status`, `start`,
  `end`, `highlight`, `site`), with `vitae add project`, `vitae end`, the
  MCP tools, and a `projects` list in the export (without `site: false`
  ones). Like news, the CVs show them only with `[cv] show`: the long CV
  all, the short CV the current ones. `vitae init --from` imports a
  `projects.yml`.
- `url` on a user-defined section's entries: a web address or a path on
  your website, checked like a position's `site_role` link and exported as
  written; the CVs link the title (a category's label) to a web address.
- News: `news.yml` keeps stories about your work for a website's news page
  (`title`, `url`, `source`, and optionally `date` and `tag`, the fields a
  website's news list uses), with `vitae add news`, the MCP tools, and a
  `news` list in the export. The CVs leave it out unless `[cv] show =
  ["news"]`: then the long CV has "In the News" after service, every title
  linked, and the short CV keeps the dated ones from the recent years. A
  copied `cv.tex.j2` needs the new `news` branch (and the `linked` macro) to
  print them.
- `[cv] hide` in `vitae.toml`: sections left out of every render (long,
  short and résumé), by name or alias, while their entries stay in the data
  and the export; `hide = ["certifications"]` keeps the degrees. `vitae
  check` reports a name that is no section, as it does for `order`.
- Styles: `[style]` in `vitae.toml` picks a look, `plain` (the default,
  unchanged) or `fancy` (a band across the top of the first page, the name
  and headline on one colour and the contact details on another, with a
  mark of colour on every section title), and a palette: ink, harbor,
  forest, plum, ember or crimson. `[style.colors]` replaces any of the
  seven colours. Templates see it as `doc.style`.
- Render options: `vitae render` takes `--format pdf|tex`, `--form` (the CV
  a template gets), `--look`, `--palette` and `--color NAME=HEX` for one
  render, without touching `vitae.toml`; what differs from the usual goes
  into the file name, and such a trial fires no render hooks. `vitae render
  --list` shows every choice. The MCP `render` tool takes the same
  (`format`, `form`, and `style` with `look`, `palette` and `colors`), and
  a new `render_options` tool lists them.
- Code documentation, committed in `docs/code/` to browse without
  building: rustdoc's pages, private items included, with a front page
  that walks from a data folder to a rendered file; test files say what
  they test. `scripts/code-docs.sh` rebuilds them, and pre-commit and CI
  fail when they are out of date.
- A render with contact details writes a file of its own (`…-contact.pdf`)
  and fires no render hooks, so a hook cannot publish it by mistake.
- `vitae mcp`: an MCP server over stdio (rmcp) with tools to check, list,
  describe and query sections, add, update and end entries, create
  sections, add papers by DOI, import from OpenAlex, render and export.
  Every change is validated like the CLI's and fires the hooks, whose output
  comes back in the result; stdout carries only JSON-RPC. The server is the
  default `mcp` feature; the rest builds without it.
- Hooks: `[[hooks]]` in `vitae.toml` run after a change, a render or an
  export, once per command, with `VITAE_EVENT`, `VITAE_SECTION`, `VITAE_ID`,
  `VITAE_DIR` and `VITAE_FILE`, a time limit, and their output on stderr; a
  failure is reported without undoing the change. `--no-hooks` skips them,
  `vitae hooks run` runs them by hand, and they never fire inside a hook.
- `vitae export [--to PATH]`: the public JSON snapshot for a website, with
  `schema_version` (2 now; see Changed) and preformatted citations, leaving out `private.yml`,
  `site: false` entries and sections, entries to review, and service notes;
  `vitae schema export` prints its JSON Schema. Integration tests check that
  `private.yml`'s values reach no output but a `--contact` render.
- `vitae add <section>` (asks for each field at a terminal, generated from the
  entry's JSON Schema, or takes `--set field=value`), `vitae add semester`,
  `vitae edit <section> <id> --set/--unset/--push`, and `vitae end`. Section
  names also take singulars (`talk`, `paper`, `position`). Each change is
  validated before it is written and rewrites only its own file.
- `vitae add paper --doi DOI`: BibTeX from doi.org by content negotiation,
  or built from Crossref's metadata when doi.org has none; refused when the
  DOI is already in the `.bib`.
- `vitae pubs import [--openalex ID] [--since YEAR] [--select] [--dry-run]`
  and `vitae pubs sync`: an author's works from OpenAlex into the `.bib`,
  skipping works already there (by OpenAlex id, DOI, or title and year),
  merging preprint and published versions, and marking each new entry
  `cvreview`. `vitae.toml` takes an optional OpenAlex `api_key`.
- `vitae check` warns when two publications share a DOI.
- Publications can be added and edited too (`vitae add paper`, `vitae edit
  papers KEY`), by BibTeX field name plus `kind` and `date`; the change
  replaces only that entry's text in `publications.bib`.
- Project scaffold: lint policy, pinned toolchain, pre-commit hooks and CI;
  the global `--data` and `--no-hooks` flags.
- The data model: `profile.yml`, `employment.yml`, `teaching.yml`,
  `presentations.yml` (since retired; see Changed), `service.yml`, `advising.yml`, `grants.yml`,
  `private.yml`, user-defined `sections/*.yml` (`categories`, `list` and
  `dated` layouts) and `publications.bib`, each validated with errors that
  name the file, entry id and field.
- One `Date` type for every section: `2026`, `2026-03`, `2026-03-15`,
  `Mar 2026`, `Fall 2026`.
- Stable entry ids, assigned on import and by `vitae fmt`.
- `vitae init [--from DIR] [--name NAME]`: a new data folder, or a one-time
  import of a website's `data/*.yml`, with `publications.yml` converted to
  BibTeX and checked field by field.
- `vitae check`, `vitae fmt`, `vitae list`/`query` (`--since`, `--text`,
  `--json`), `vitae schema` (JSON Schema per file, referenced from each YAML
  file for editor completion) and `vitae section new|list`.
- Atomic writes under a lock file shared by every command.
- `vitae render <long|short|resume|NAME> [--contact] [--out DIR] [--tex-only]`:
  minijinja templates to TeX, built with `latexmk -xelatex`. Built-in `long`
  and `short` academic CVs (ported from the website's Typst CV) and a
  one-page `resume`; `<data>/templates/NAME.tex.j2` overrides or adds one.
  Every value is TeX-escaped; contact details appear only with `--contact`.
- Citations formatted in Rust (bold self-name, awards, brief venue form for
  the short CV), shared with the export.
- Profile fields `headline`, `summary` and `location`, and a `resume` form for
  user-defined sections.
- Exit code 3 when an external tool fails (LaTeX errors are shown, and the
  `.tex` is kept so their line numbers can be looked up).
- `[cv]` settings used by render: `self_names`, `recent_years`, `order`.
- `samples/academic` and `samples/resume`: complete data folders for made-up
  people, rendered by the LaTeX tests.

### Changed

- A project on a CV prints its web address at the end of its description
  (on a line of its own when it has none), without the scheme or a
  trailing slash (`github.com/a/q`), linked as the title is: a link on
  paper is invisible. A project at a path on the website prints
  no address (the HTML CV still links its title there).
- The website's projects page lists the projects (title, description and
  links, then role, status and years) instead of showing them as cards;
  `project_list` in `partials/lists.html.j2` prints that list for a page of
  yours, and a copy of `lists.html.j2` in `site/templates/` made before
  needs it for the projects page. A card and the list share
  `partials/project-parts.html.j2`. The home page links "All projects →"
  under the highlighted cards when the site has a projects page, so with
  `nav_hide = ["projects"]` it is reached from there (highlight at least
  one project). The home page's "All …" links sit right-aligned, in
  smaller type, and a blank role or status is left out of a project's
  card.
- A project on a CV prints its `status` after its role (`lead · archive`),
  as the website's project cards do; the status alone when it has no role.
- `presentations.yml` is retired: talks live in `publications.bib` (see
  Added). A leftover file is ignored, with a warning from `vitae check`;
  `vitae init --from` converts a website's `presentations.yml` into talk
  entries, and its note into the new `vitae.toml`. A talk's title is always
  in quotation marks (`quoted` is gone), and a date written as a term is
  refused for any `.bib` entry, as BibTeX would keep only its year. A
  talk's id is its citation key now (`example2026spacing`, not
  `spacing-practice-2026`), in `vitae edit`, hooks' `VITAE_ID` and the MCP
  tools, and its fields go by their BibTeX names: `event` is `eventtitle`,
  `when` is `eventdates`, `speakers` is `author`, `short` is `cvshort` (the
  old names are refused with the new one). Publications refuse their
  read-back names too (`authors`, `venue_short`, `editors`, `book`,
  `review`, `page_count`). The CVs list talks newest first by date, not in
  file order. The `talk` keyword is matched as biblatex matches it
  (lowercase, comma-separated), with a warning for a near miss. `pubs
  import` and `sync` skip a work that was imported as a paper and then made
  a talk (it keeps its `openalex`).
- The export's `schema_version` is 2: a talk has a `key` (no `id`), a
  `speakers` list, `location` and `event_dates` (no `when` or `quoted`),
  talks are newest first, and talks still to review are left out.
- `[site] pdfs` defaults to the long CV only; `pdfs = ["long", "short",
  "resume"]` publishes all three as before.
- `vitae render` takes only templates (`long`, `short`, `resume`, and your
  own): a piece they share (`cv`, `macros`, a website's `layout`) is
  refused by name, as `render --list` leaves it out.
- `vitae check` names the sections there are when `[cv] order`, `hide` or
  `show` names one that is not; a news story's `url` may be a path on your
  website, like a project's; a user-defined dated entry with an `end` and
  no `start` is an error, as a project's is; and a blank course code names
  its place (`courses[1].code`). A row's site path (`/projects/x/`) is now
  a link on the HTML CV; the PDF still links web addresses only.
- `news`, `press`, `stories` and `story` now name the built-in news
  section, and `projects`, `project` and `software` the built-in projects
  section, so a user-defined section of one of those names (such as
  `sections/news.yml` or `sections/projects.yml`) fails `vitae check`:
  rename the file, or move its entries into `news.yml` or `projects.yml`.
- A `&` in a link target is escaped for TeX, so a link with a query string
  (`?a=1&b=2`) no longer breaks the build where it sits in a table cell
  (a news title, or the plain header's website).
- Author lists bold nobody by default, in the CVs and the export: only the
  names `[cv] self_names` lists are bolded (before, an empty `self_names`
  meant the profile's name). Set `self_names = ["Your Name"]` to keep the
  old look.
- A position's website role is now `site_role:` (the old `site:` still
  reads, and `vitae fmt` rewrites it and refreshes the editor schemas in
  `.schema/`), so `site` means one thing everywhere: `false` leaves an entry
  or section out of the export.
- Rendering is a set of formats (`src/render/format.rs`): each fills in a
  template in its template language and finishes the file, so the PDF is
  one format among others. The MCP `render` tool's `tex_only` is now
  `format: "tex"`.

### Fixed

- A heading no longer ends a page. In the built-in templates a section
  title, a group heading (a school, a service group), an opening note or an
  entry with bullets moves to the next page with what follows it. The
  section rule's colour change was a place TeX could break the page, every
  list allowed a break before its first item, and a heading that wrapped
  could split across pages.
- No widows or orphans: in the built-in templates a page no longer starts
  or ends with a lone line of a longer paragraph, bullet or citation. One
  split across pages leaves at least two lines on each, and one of two or
  three lines moves whole. Lists do the same with their items: a page
  break leaves two bullets or citations on each page, never one.
- A printed address (a citation's DOI) no longer runs into the margin: one
  that does not fit at the end of a line moves to the next.
- The website builds when a course has no catalogue listing or no terms
  yet, as `vitae add course` makes one: the teaching page failed on the
  missing list.

### Security

- A citation key may not contain `..`: it is the entry's id, which hooks
  get in `VITAE_ID`.
- `vitae site build` publishes only the public data (`export::public`, PDFs
  included), and fails before writing anything when a page would hold a
  value of `private.yml` the export does not (case, HTML escapes and
  typographic quotes ignored). A Markdown page's links and images must be
  web or mail addresses, site paths or relative addresses, and its headings
  take no attributes, so a CV value printed into one cannot make a
  `javascript:` link or an event handler. The output folder is written by a
  manifest: never through a symbolic link or a hidden name, never over a
  file vitae did not write, and a page address may not start with `.`.
- Templates, TeX and HTML alike, print every value escaped through one
  formatter, even inside `autoescape false`, and may not load a file from
  outside the templates folder (`{% include "../private.yml" %}` is an
  error), so a theme or template from someone else cannot print CV text
  raw or read the data folder.
- Link targets in a rendered CV (a paper's DOI or URL, a website) are
  percent-encoded. Before, TeX's `^^` notation got through: `^^7d` is a
  closing brace to TeX, so a link from a Crossref or OpenAlex record could
  end `\href`'s argument and run TeX, reading local files into the PDF.
- LaTeX runs with `-no-shell-escape`.
- The MCP `export` tool refuses paths outside the data folder (absolute,
  or through `..`); before, it could write a `.json` file anywhere.
- CI runs `cargo audit` on every push and pull request, failing on a known
  vulnerability in a dependency.
- A render with contact details (PDF, `.tex`, or the `.tex` kept after a
  LaTeX error) is written readable only by its owner, like `private.yml`.
- Templates auto-escape in a TeX mode of their own, so the `e` filter and any
  user template TeX-escape CV text too; only macro output, `rich` and `url`
  print as TeX. The `safe` and `tojson` filters are gone: both printed a
  value unescaped, even in a template of your own.
- Nothing written to `publications.bib` can change its structure. Through
  MCP, a crafted citation key, field name or DOI could close an entry early
  and add an `@preamble`, which BibTeX and biber run in any paper using the
  file (it could read local files into that paper). Keys, field names and
  values are now checked before anything is written: braces must balance
  counting every one (BibTeX does not skip `\{`), and a DOI or URL has no
  brace, backslash, `^` (`^^5c` is a backslash to TeX) or space. A key must
  differ from the others in more than case, which BibTeX ignores. BibTeX
  fetched from doi.org is rewritten as the plain text vitae reads from it,
  so no TeX in a registry's record reaches the file. `vitae check` warns of
  an entry already in the file that vitae would not write that way, and of
  an `@preamble` (found as BibTeX finds one) or `@string`.
- Links must be web addresses: a profile `website` and a publication `url`
  are `http://` or `https://` with nothing TeX or HTML reads specially (a
  website role's link may also be a path on the site, `/teaching/`), or
  `vitae check` reports an error. A `run:` link launched a program from the
  PDF, and a `javascript:` one would run script on a website showing the
  export. A rendered CV links only web and `mailto:` addresses.
- Contact details stay owner-only: a render with them now makes the file
  readable by its owner only even when an older copy was readable by
  others, and `vitae check` warns of a `private.yml`, or a contact render in
  `out/`, that others can read. A template's name cannot end in `-contact`,
  which marks those files.
- Errors no longer echo secrets: a `vitae.toml` error gives its line and
  column, not the line (which can hold the OpenAlex key); a `private.yml`
  error gives its place, not the value; and an error from a render with
  contact details shows `[private]` for each of them, as typed or as TeX,
  where LaTeX quotes it whole.
- Control characters are dropped from TeX and BibTeX text (a newline or tab
  is a space), refused in a DOI or URL, dropped from fetched titles, and
  shown as `?` by `vitae list`, so data can neither break a render nor steer
  the terminal.
- latexmk runs within a time limit (5 minutes), stopped with what it started,
  so a template caught in a loop cannot hang a render; at most 1 MiB of a
  program's output is read back.
- The MCP `export` tool refuses a path that leaves the data folder through
  a symbolic link, and web requests refuse a redirect to plain `http`.
