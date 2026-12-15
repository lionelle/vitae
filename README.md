# vitae

This project was created because I always struggle at updating both my website and CV, tracking all the info, and finding where I put everything. Its goal is to keep a CV file base that can be used for multiple purposes. Will come back to it a bit later, but if you are interested, let me know.

---


Keep the facts of your CV in one folder — YAML for most sections, BibTeX for
publications and talks — and let `vitae` do the rest:

- render a **long** and a **short** academic CV, or a one-page **résumé**, to PDF through
  LaTeX (`latexmk -xelatex`) or as TeX, one web page or Markdown, plain or fancy, in a
  palette of your choice, for your whole career or one period;
- **export** a JSON snapshot for a website, without your private contact details;
- run **hooks** after every change (for example, export to your website's repo and commit);
- serve an **MCP** server so an assistant can add and query entries.

> Status: everything below works: data and checks, editing (by hand, by DOI, from
> OpenAlex), the three CVs (PDF, TeX, HTML or Markdown), export, hooks, the MCP server and
> the website. Not yet released; `CHANGELOG.md` lists everything so far, and
> `CONTRIBUTING.md` is the guide to the code.

## Install

```bash
cargo install --path .
```

This needs Rust 1.100 or newer: with rustup, the repository's
`rust-toolchain.toml` picks the right version for you. Hooks and MCP
registration call `vitae` by name, so it needs to be on your `PATH`.
Rendering a PDF needs `latexmk`, `xelatex` and `biber` (`--format tex`,
`html` and `md` need none of them). `.github/workflows/ci.yml` lists the
Ubuntu packages. The templates use the Libertinus fonts when they are
installed, and Latin Modern otherwise.

## Your data

`vitae` never stores your CV in this repository. The data folder is found in this order:

1. `--data <dir>`
2. `$VITAE_DIR`
3. `data_dir = "…"` in `~/.config/vitae/config.toml`
4. `~/.local/share/vitae`

Making the data folder its own private git repository gives you history and backup.

Only `profile.yml` (your name, at least) is required; every other file may be
missing or empty:

```text
<data>/
  vitae.toml        settings: the CVs' order and hidden sections, style, hooks, website, OpenAlex
  profile.yml       name, headline, summary, website, ORCID and OpenAlex ids, interests, education
  employment.yml    positions
  teaching.yml      courses, each with the terms you taught it
  service.yml       service roles, grouped by where they were held
  advising.yml      graduate committees and other advising (long CV only)
  grants.yml        grants, awards and fellowships (long CV only)
  publications.bib  papers, and talks (entries with keywords = {talk})
  projects.yml      projects, for a website (on the CVs only when [cv] show names them)
  news.yml          stories about your work, for a website (likewise)
  private.yml       phone, email, address: used only by render --contact
  sections/*.yml    sections of your own: skills, memberships, honors, …
  templates/        your copies of built-in templates (optional)
  site/             your website's own pages, files and templates (optional)
  out/              what vitae writes (vitae init adds it to .gitignore)
  .schema/          JSON Schemas for your editor (vitae schema --write)
```

To start your own:

1. Choose the folder once, for example `export VITAE_DIR=~/cv` in your
   shell's profile (or `data_dir` in `~/.config/vitae/config.toml`), so
   every command finds it.
2. Run `vitae init --name "Ada Example"`. It writes a commented
   `vitae.toml`, your profile and an empty file for each section.
3. Add entries with `vitae add position`, `vitae add talk` and the rest.
   Each one asks for the entry's fields.
4. For a section of your own, such as skills, first run `vitae section new
   skills --title Skills --layout categories`. Then `vitae add skill`
   works.
5. Write `private.yml` by hand (`vitae schema private` shows its fields)
   and `chmod 600` it. Keep it out of any repository others can read.

`vitae schema employment` prints a YAML file's fields as a JSON Schema; a
name it doesn't know lists the ones it does. Papers and talks take BibTeX's
fields instead (see Publications and talks below). The samples show every
file in use.

## Try it

`samples/` holds two complete data folders for made-up people (see `samples/README.md`):

```bash
vitae --data samples/academic check
vitae --data samples/academic list talks
vitae --data samples/academic render long --contact
vitae --data samples/resume render resume --contact
```

`check` warns that the samples' `private.yml` can be read by others: git
doesn't keep a file's mode. `chmod 600 samples/*/private.yml` quiets it.

## Commands

| Command | Does |
|---|---|
| `vitae init [--from DIR] [--name NAME] [--workflow]` | A new data folder, or a one-time import of a website's `data/*.yml`; at a terminal it asks whether to add the GitHub Pages workflow |
| `vitae check` | Every problem in the folder, and whether LaTeX is installed |
| `vitae list [SECTION] [--year Y \| --from DATE --to DATE] [--text Q] [--json]` | Sections and their entries; with a period or text and no section, every section's matches (`query` is the same) |
| `vitae fmt` | Rewrite the YAML in canonical form, writing missing ids |
| `vitae schema NAME` / `vitae schema --write` | JSON Schemas for editor completion |
| `vitae section new NAME --title T --layout categories\|list\|dated [--forms long,short,resume] [--after S]` | A user-defined section |
| `vitae section list` | The user-defined sections |
| `vitae render long\|short\|resume\|NAME [--format pdf\|tex\|html\|md] [--form …] [--look …] [--palette …] [--color NAME=HEX] [--year Y \| --from DATE --to DATE] [--section S,…] [--contact] [--out DIR]` | A CV as PDF (or TeX, a web page or Markdown), in any style, for a period or some sections |
| `vitae render --list` | The templates, formats, forms, looks and palettes `render` takes |
| `vitae add SECTION [--set FIELD=VALUE]… [--no-prompt]` | Add an entry; at a terminal it asks for the fields not given |
| `vitae add semester --set course=ID --set term="Fall 2026"` | Add a term to a course |
| `vitae edit SECTION ID [--set F=V]… [--unset F]… [--push F=V]…` | Change an entry's fields |
| `vitae end SECTION ID [--date DATE]` | End a position, a service role, a project or a user-defined section's entry (default: this year) |
| `vitae add paper --doi DOI [--set venueshort=…]` | Add a paper by DOI: BibTeX from doi.org, or built from Crossref |
| `vitae pubs import [--openalex ID] [--since YEAR] [--select] [--dry-run]` | Import your works from OpenAlex into `publications.bib` |
| `vitae pubs sync` | The same, asking nothing: every new work |
| `vitae export [--to PATH]` | The public JSON snapshot for a website (`vitae schema export` describes it) |
| `vitae site init` | Start a website: a home page introduction, `site/static/`, `site/templates/`, `[site]` |
| `vitae site serve [--port 8080] [--pdf]` | Preview the website on 127.0.0.1, rebuilt and reloaded as you edit |
| `vitae site build [--out DIR] [--no-pdf]` | A static website of the CV, with your own pages (see Website) |
| `vitae site workflow [--branch BRANCH]` | Add a GitHub Actions workflow that publishes the site with GitHub Pages on every push (`vitae init` asks; `--workflow` adds it) |
| `vitae hooks run [--event change\|render\|export\|site]` | Run the hooks in `vitae.toml` now |
| `vitae mcp` | Serve the CV to an assistant over MCP (stdio) |

### Editing entries

Sections take their names, aliases or singulars: `talk`, `paper`,
`position`, `role`, or `skill` for a section of your own called `skills`.
Talks are the `presentations` section (alias `talks`), the name `vitae
list` prints. Values are text as typed, except `true`/`false` and YAML
starting with `[`, `{` or a quote: `--set 'bullets=[Leads the lab, Hires]'`.
New entries go in newest-first order (current positions first), and so do new
semesters. A service role names its group with `--set group=…`, and changing
it moves the role. Each change is checked like `vitae check` before anything
is written, and only the section's own file is rewritten.

### Publications and talks

Publications take their BibTeX field names (`booktitle`, `venueshort`,
`award`, `cvshort`), plus `kind` (`conference`, `journal`, `abstract`, …),
which sets the entry type, `date`, written as `date` for a day and as
`year`/`month` otherwise (a term such as `Fall 2024` has no BibTeX form, so
it is refused), and `key` (or `id`), the citation key, which renames the
entry: `vitae add paper --set kind=journal --set title=… --set 'author=[Ada
Example]' --set date=2026`. Only that entry's text in `publications.bib`
changes.

Talks (invited lectures, keynotes, panels) live in `publications.bib` too:
an entry whose `keywords` include `talk` is a talk, listed under "Invited
Lectures and Presentations" and never numbered with the publications. A
talk is written as Zotero writes a presentation (`@unpublished` with
`type`, `eventtitle` and `venue`), and the keyword lets the same file work
for LaTeX: `\printbibliography[keyword=talk]` lists the talks, and
`[notkeyword=talk]` leaves them out of a paper that prints the whole file.
The keyword is matched as biblatex matches it, lowercase between commas;
`vitae check` warns of a `Talk` or an `education; talk`, which stay
publications.

```bibtex
@unpublished{example2025examples,
  keywords   = {talk},
  type       = {Opening Keynote},
  title      = {On Examples},
  author     = {Example, Ada and Chen, Dana},
  eventtitle = {Example Conference},
  venue      = {Springfield},
  date       = {2025-10-17},
  eventdates = {October 17--18, 2025},
}
```

`type` is the kind the line starts with (`Presentation` when it is left
out); `author` lists the speakers (none for a panel), printed like authors
with `self_names` in bold; `eventtitle` (else `booktitle` or
`howpublished`) is the event and `venue` the place; `eventdates` reads
instead of the date; and `cvshort` and `cvreview` work as they do for
papers. A talk's title is always in quotation marks. `vitae add talk --set
type=Keynote --set title=… --set 'author=Example, Ada' --set eventtitle=…
--set date=2025-10-17` writes such an entry, with a key from the papers'
scheme (`example2025examples`; with no speaker, the kind stands in:
`panelist2024generative`). Papers and talks share the file's keys, and
editing an entry's `keywords` moves it between the two.

Edits to papers and talks take BibTeX field names, not the names `vitae
list --json` shows: `event`, `speakers`, `event_dates`, `short`, `authors`,
`venue_short`, `editors` and the like are refused, naming the field to set.
The venue `vitae list --json` shows for a paper is its `booktitle` or
`journal`; BibLaTeX's `venue` is where an event was held. Talks once lived
in `presentations.yml`; vitae now ignores that file, and `vitae check`
warns while it is there.

### Importing from OpenAlex

`pubs import` reads the works OpenAlex lists for the `openalex:` id in
`profile.yml` (or `--openalex`). A work already among the papers (same
OpenAlex id, DOI, or title within a year), or made a talk (same OpenAlex id),
is skipped, and the preprint and published
versions of one paper count once. A new work's BibTeX comes from doi.org when
it has a DOI (from Crossref's metadata when doi.org has none), else from
OpenAlex's own record, and is marked `cvreview = {true}`: it stays out of the
CVs, and `vitae check` lists it, until you have checked it and removed that
line. `--select` asks which works to import, so it needs a terminal.
OpenAlex answers without an account, but requests then share a small daily
budget; a free key (`api_key` under `[openalex]` in `vitae.toml`) gives you
your own. vitae never prints the key, even in errors.

### Export

`vitae export` holds everything except `private.yml` (never read for it) and
what you keep off the website: `site: false` on a course, a service role, a
project or a user-defined section; publications and talks still marked
`cvreview`; and service roles' `notes` (unless `[site] service_notes =
true`). Publications and talks carry their citation as the CVs format it,
both as styled spans and as plain text. The JSON starts with
`"schema_version": 2`, raised on any change a reader could trip over (2
when talks moved into the `.bib`: a talk has a `key` instead of an `id`, a
`speakers` list, `location`, and `event_dates` instead of `when`, and no
`quoted`). A
position's `site_role: {title, org, url}` puts it in the website's list of
roles (older files say `site:`; `vitae fmt` renames it).

### News, projects and links

`news.yml` keeps stories about your work for a website's news page, newest
first, with the fields a news list needs: `title`, `url` (a web address,
or a path on your website),
`source`, and optionally `date` (`2026-03`) and `tag` (how you are connected:
`my student`, `co-author`, `profile`). Add one with `vitae add news --set
title=… --set url=… --set source=…`. The export always carries them; the CVs
leave them out unless `[cv] show = ["news"]` (see Rendering). `vitae init
--from` imports a `news.yml` it finds with the other files.

`projects.yml` keeps what you lead or helped build, as a website shows it
(cards on the home page, a list on the projects page): `title`, and optionally
`description`, `url`, more `links` (each a `label` and a `url`), `role`,
`status` (`active`, `archive`, …), `start` and `end`, `highlight` (feature it
on the home page), and `site: false` to keep it off the website. Links take
a web address or a path on your website. Like news, the export always
carries projects (those on the site) and the CVs only show them when asked;
`vitae init --from` imports a `projects.yml` too.

An entry of a user-defined section may carry a `url`: a web address, or a
path on your website (`/projects/align/`). The export keeps it as written,
and the CVs link the entry's title (a category's label) when it is a web
address.

## Website

`vitae site init` starts one (a home page introduction in
`site/pages/index.md`, `site/static/`, `site/templates/`, and `[site]` in
`vitae.toml`), and
`vitae site build` makes a static website of your CV in `<data>/out/site/`
(`[site] out` or `--out` elsewhere): a home page with your photo, current
roles and interests, highlighted projects and the latest papers and news;
pages for research (publications and talks), teaching, service, projects
and news; and, with `[site] show = ["cv"]`, a CV page with the long CV and
its PDFs (`--no-pdf` skips LaTeX). Upload the folder anywhere that serves files, or let a `site` hook
publish it. `vitae site serve` previews it at `http://127.0.0.1:8080/`
while you edit: it builds into `out/site-preview/`, builds again when a
file changes, and the open page reloads.

It stays yours to shape:

- `site/pages/` holds pages of your own, Markdown or HTML, each with
  optional front matter (`title`, `description`, `layout`, `nav` for its
  place in the menu, `permalink`). `research.md` is served at `/research/`;
  one at the address of a built-in page takes its place, and `index.md` is
  the home page's introduction. A page is a template first, so it can show
  your data: `{% from "partials/lists.html.j2" import publication_list %}`
  then `{{ publication_list(data.publications) }}`.
- `site/static/` is copied as it is (images, a `CNAME`, and
  `css/custom.css`, which every page links after the theme's style), but
  for hidden files: only `.well-known/` and `.nojekyll` come along.
- `site/templates/` replaces any file of the theme (`layout.html.j2`,
  `home.html.j2`, `site.css.j2`, `pages/*.html.j2`, `partials/*.html.j2`).
- `[site]` in `vitae.toml` sets the title, address, description, photo, menu
  (`hide = ["projects"]` drops a page, `nav_hide` only its menu item),
  service roles' notes (`service_notes = true`), footer links with their
  icons (`github`, `linkedin`, `scholar`, `email`, `university`, or an image
  of yours), the CV page and its PDFs (`show = ["cv"]`), and `credit =
  false` to drop "Built with vitae" (a link to vitae's repository) from the
  footer. The colours are your `[style]` palette, so the site matches the
  PDFs.

[docs/site.md](docs/site.md) covers it all: pages and front matter, the
lists a page can show, what templates see, changing the theme, the
settings, and ways to publish. `samples/academic/site/` is an example.

With `[site] url` set, pages carry canonical links and the build writes a
`sitemap.xml`; the home page describes you for search engines (schema.org
`Person`: name, roles, schools, interests, your profiles elsewhere). Add a
`robots.txt` to `site/static/` if you want one.

Everything on the site comes from what `vitae export` would publish:
nothing marked `site: false`, no publication or talk still to review, no service
role's notes (unless `[site] service_notes = true`), and never
`private.yml`; a build that would publish one of its values fails and
writes nothing. The PDFs on the site leave out the same.
A Markdown page's links must be web or mail addresses, site paths or
relative addresses: a `javascript:` link (which a CV value printed into a
page could otherwise make) keeps its text and loses its link.

The folder is kept by a manifest (`.vitae-site`): a build replaces and
removes only the files it wrote, never through a symbolic link or a hidden
name (but `.well-known/` and `.nojekyll`), so a `.git` or a `CNAME` of yours
stays; it will not build into a folder holding files it did not write, nor
over one of yours where a new page goes. The same data builds the same
files, PDFs included (each is dated by the newest of your data files,
`vitae.toml` and templates), so a rebuild with nothing new changes nothing
and fires no hook; a fresh clone, or an edit to `vitae.toml`, re-dates the
PDFs. Every link starts with `/`, so serve the site from the root of its
domain (`https://ada.example.org/`, not a subfolder).

## Hooks

`vitae.toml` can run commands after every change (`add`, `edit`, `end`,
`fmt`, `section new`, `pubs import`, `pubs sync`), render, export to a
file that changed, or site build that changed a file, for instance to keep a website's copy of the export
current:

```toml
[[hooks]]
on = ["change"]
run = "vitae export --to ~/site/data/vitae.json && cd ~/site && git commit -qam 'Update CV data'"
timeout = 120   # seconds; the default
```

A hook runs in the data folder with `VITAE_EVENT`, `VITAE_SECTION`,
`VITAE_ID` (the entries changed, comma-separated: ids, or the citation keys
of papers and talks, which may hold `/`, `.`, `:` and `+` but never `..`),
`VITAE_DIR` and
`VITAE_FILE` (what a render or an export wrote, or the folder a site build
wrote) set. It fires once per
command, however many entries changed, and its output goes to stderr. A
hook that fails is reported, and the change stays made; one still running
after its `timeout` (1 to 86400 seconds) is stopped, with anything it
started. `--no-hooks` skips them, and they never fire from inside a hook, so
a hook that runs `vitae` cannot loop. `vitae hooks run` exits with 3 when a
hook fails. Render hooks fire only for a usual render: not with `--contact`
(the file holds your private details), and not for a trial with its own
form, style, period or sections (see Rendering), which a hook copying the
file somewhere fixed would otherwise publish.

## MCP

`vitae mcp` serves the data folder to an assistant over the Model Context
Protocol on stdin and stdout. Install vitae (`cargo install --path .`), then
register it, for instance with Claude Code:

```bash
claude mcp add vitae -- vitae mcp            # or: vitae --data ~/cv mcp
```

Its tools: `check`, `list_sections`, `describe_section` (an entry's fields),
`query` (a section's entries, or every section's in a period or with some
text), `get_entry`, `add_entry`, `update_entry`, `end_entry`,
`create_section`, `add_paper_from_doi`, `pubs_import` (with `dry_run` to list
new OpenAlex works first), `pubs_sync`, `render`, `render_options`,
`export`, `site_pages` (the website's pages) and `site_build` (the website,
into `[site] out`). `render` (always into `<data>/out/`) takes the same
choices as the command (a period as `year`, or `from` and `to`; `sections`;
`md`, whose text comes back with the file unless it has contact details),
with the style as one object
(`look`, `palette`, and any of the seven `colors`), and `render_options`
lists every choice
with each palette's colours. Changes go
through the same validation as the CLI and fire the same hooks; a hook's
output comes back in the tool's result, since stdout carries the protocol.
Nothing but `render` with `contact` reads `private.yml` (and `site_build`,
only to check no page publishes it), `export` writes only a `.json` file
inside the data folder, and `site_build` only `[site] out`.

## Rendering

A render fills in a template and finishes the file in one **format**:
`pdf` (the default) builds the TeX through `latexmk -xelatex` in a temporary
folder, with shell escape off; `tex` writes the TeX alone, as a `.tex`
file (`--tex-only` is the same as `--format tex`); `html` writes the CV as
one web page, its style inside it, in the same look and colours as the PDF
(templates `NAME.html.j2`, with Jinja's `{{ }}` and `{% %}`, every value
HTML-escaped, and links limited to web and mail addresses and paths on
your website); `md` writes it as
Markdown, to paste into a form or a document or convert with Pandoc
(templates `NAME.md.j2`; every value escaped so it reads as its own text in
CommonMark, GitHub, Pandoc, the original Markdown, Python-Markdown and
kramdown, never as a link, a mention, HTML, a list or an attribute, with an
unseen word joiner after each `@`; links limited to web and mail addresses;
no look, so `--look` and the colours change nothing; `markdown` works too).
It writes `<data>/out/<your-name>-<template>.pdf` (or `.tex`, `.html`,
`.md`).
`--contact` adds phone, email and address from `private.yml`, to a file of
its own (`…-contact.pdf`, readable only by you, like `private.yml`), and
fires no render hooks, which might publish it. Nothing else reads that file
but `vitae site build`, only to check that no page publishes it, and
`init --from`, which copies it in.

One render can also choose, without touching `vitae.toml`:

- `--form long|short|resume`: the CV the template gets (a template's own
  by default; `long` for one of yours).
- `--look plain|fancy` and `--palette NAME`: the style (see Styles below).
  A palette chosen here starts from its own colours, without
  `[style.colors]`.
- `--color NAME=HEX`, repeated: any of the seven colours, over the rest.

What differs from the usual goes into the file name, so trying a look never
replaces your usual PDF: `vitae render long --look fancy --palette harbor`
writes `…-long-fancy-harbor.pdf`, then `-custom` when its colours are not
the palette's own (`--form short` adds `-short`). Such a trial fires no
render hooks. `vitae render --list` shows every template (yours included),
format, form, look and palette with its colours, and the pieces of the
built-in templates you replaced with your own.

A render can keep only a stretch of time, or only some sections: for an
annual review, a report, or a list to paste somewhere.

- `--year 2006`, or `--from` and `--to` with any date vitae reads (`2025`,
  `2025-07`, `Fall 2025`), keep what falls in that period: a talk or a
  paper by its date, a position, a service role or a project while it ran
  (one still going from its start on), a course with only the terms taught
  in it. A year or a month counts in any period it reaches into, and a term
  as the month it starts (Winter January, Spring March, Summer June, Fall
  September), so an academic year (`--from 2025-07 --to 2026-06`) holds
  each term once. Undated entries (advising's, a user-defined section's
  undated ones) are left out, and so is a project with no start, unless it
  is still going and the period has no end (`--from` alone). The period
  goes under your name; the long CV leaves out the text that sums up a
  whole career (the teaching summary and topics, the talks' closing note),
  and the short CV counts its recent years back from the period's end and
  keeps the positions and roles that ran then.
- `--section talks,service` (or `--section` repeated) keeps only those
  sections, in the CV's order, even ones the CV leaves out (`hide`, news
  and projects, or a user-defined section whose `forms` leave this CV out);
  naming education keeps its certifications (unless `hide` names them),
  naming certifications alone prints them without the degrees. A section
  the form never shows (talks on the résumé, advising on the short CV) is
  an error.

Both go into the file name and fire no render hooks:

```bash
vitae render long --format md --year 2006                           # …-long-2006.md
vitae render long --from 2025-07 --to 2026-06 --section papers,talks
# …-long-2025-07-to-2026-06-publications-presentations.pdf
vitae list --year 2006            # the same entries, section by section (--json for scripts)
```

A user-defined section or a template named like a year, a form or a period
(`2019`, `short`, `long-2019`) can share a file name with another render's;
name them otherwise to keep every render's file apart.

- **long**: everything. **short**: about two pages: current positions, award
  winners and the last `recent_years` (default 5) of papers and talks.
  **resume**: one page: summary, experience, sections marked `forms: [resume]`,
  education.
- To restyle, copy a template from `templates/` into `<data>/templates/` and edit
  it: a file with a built-in name replaces it (`cv.tex.j2` restyles both long and
  short, `cv.md.j2` every Markdown form), any other `NAME.tex.j2` (or
  `NAME.html.j2`, `NAME.md.j2`) becomes `vitae render NAME`.
- A heading never ends a page: a section title, a group heading (a school, a
  service group) or an entry moves to the next page with its first line or
  bullet. Nor does a page start or end with a single line of a paragraph,
  bullet or citation (a widow or an orphan): one split across pages leaves
  at least two lines on each, and a list split across pages leaves at
  least two items on each. If you restyle, keep the page-break rules
  listed in the comment at the top of the built-in template.
- A DOI or other address that does not fit at the end of a line moves to
  the next one, instead of running into the margin.
- TeX templates use `((( value )))`, `((* block *))` and `((= comment =))` so they
  never clash with TeX (HTML and Markdown templates use Jinja's own). Every value is TeX-escaped for you, and link
  targets are percent-encoded, so text from a web record cannot run TeX.
- `vitae.toml`'s `[cv]` table sets `self_names` (names bolded in author
  and speaker lists, in the CVs and the export; none by default),
  `talks_note` (a line the long CV prints after the talks, and the website
  after its list of them; not in a period's render),
  `recent_years`, `order` (section order; the résumé keeps its own) and
  `hide`, sections left out of every render that does not name them with
  `--section`: `hide = ["grants"]` drops the
  grants section wherever it would print, while its entries stay in
  `grants.yml` (and in the export), so deleting the line brings it back. A
  name may be any alias (`talks`); `hide = ["certifications"]` keeps the
  degrees and drops the certifications under them. `vitae check` reports a
  name that is no section. Hiding employment leaves the header alone: its
  current roles still come from `employment.yml` unless `profile.yml` sets
  `headline`. `show` turns on the sections the CVs leave out by default,
  projects and news: `show = ["projects", "news"]` adds "Projects" and "In
  the News" (each title linked) to the long CV, all of them, and to the
  short CV, the current projects and the dated stories from the last
  `recent_years`; never to the résumé. A project prints its `status` after
  its role (`lead · archive`), and when its `url` is a web address, that
  address at the end of its description (on a line of its own when it has
  none), without `https://`, since a link on paper is invisible. A shown
  section goes where `order` puts it, else after service, and `hide` still
  wins.

### Styles

`[style]` in `vitae.toml` sets how every CV looks (one render can choose
another look, palette or colours without touching it: see above):

```toml
[style]
look = "fancy"        # "plain" (the default) or "fancy"
palette = "crimson"   # ink (the default), harbor, forest, plum, ember, crimson

[style.colors]        # optional: any colour, as six hex digits
highlight = "B22234"
```

- **plain**: black and white; `accent` on section titles, links and award
  labels, `muted` grey on dates, numbers and the footer.
- **fancy**: a band across the top of the first page, out to the paper's
  edges: your name and headline on one colour, your contact details on
  another (the name alone across the page when there are none to show).
  Each section title gets a mark of colour, a tinted rule and bold capitals
  (the résumé's small capitals too), and a thin strip of the name's colour
  runs along the top of later pages. The rest stays black and white.
- **Palettes**: ink (near-black and slate), harbor (navy and steel blue),
  forest (deep green and sage), plum (aubergine and mauve), ember (charcoal
  and amber) and crimson (deep red and grey).
- **`[style.colors]`** replaces any of the palette's colours: `name` and
  `name_text` (the name block and its text), `contact` and `contact_text`
  (the contact block and its text), `accent` (section titles, links, award
  labels), `highlight` (the marks and rules on section titles) and `muted`
  (dates, numbers, the footer). The plain look uses `accent` and `muted`
  only, so `look = "plain"` with a palette gives the plain layout in that
  palette's colours.
- A `cv.tex.j2`, `resume.tex.j2` or `macros.tex.j2` you copied into
  `<data>/templates/` before styles existed ignores `[style]` (and the fancy
  look fails on it): copy it again and redo your changes.

## Security

vitae treats what an MCP client sends and what web services return as
untrusted: every value reaches TeX, HTML, Markdown and BibTeX escaped,
links must be web or mail addresses (or a path on your website), the MCP
tools write only inside the data folder, and nothing reads `private.yml` but
a render with `contact` (and a site build, only to check no page publishes
it). The data folder's own
`vitae.toml` and `templates/` are trusted, so do not run vitae on a folder
you did not make or check: its hooks are shell commands that run after
changes and renders, and its templates can make TeX read any file you can
into the PDF (shell escape is off). Hook commands and their output come
back in MCP results, so keep secrets out of hook commands.

## Development

`vitae` is a Rust 2024 crate on the toolchain `rust-toolchain.toml` pins
(rustup installs it on first use). [CONTRIBUTING.md](CONTRIBUTING.md) is the
guide: setting up, the checks every commit passes, the rules the code keeps,
the promises tests guard, and how to make the usual changes (a field, a
section, a setting, a command or MCP tool, a template).

`scripts/api-docs.sh` builds the code documentation (every module, type
and function, private ones too) into `docs/api/`; open
`docs/api/vitae/index.html`. Its front page walks from a data folder to a
rendered file. The pages are generated, so git ignores them. `CLAUDE.md`
holds the same working agreement for coding assistants, with a map of the
modules, and `docs/PLAN.md` the original plan with notes on what was
built.

## License

MIT
