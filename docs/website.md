# Websites with vitae

`vitae site build` turns your data folder into a static website: your CV's
facts, your own pages, and your PDFs, in one place you can upload anywhere
that serves files. This guide covers everything a site can do. The
[README](../README.md#website) has the short version, and
[getting-started.md](getting-started.md) builds a first site from
nothing.

## Quick start

```bash
vitae site init        # site/pages/index.md, site/static/, site/templates/, [site]
vitae site serve       # a preview at http://127.0.0.1:8080/, rebuilt as you edit
vitae site build       # writes the site to <data>/out/site/
```

`samples/academic/site/` is a complete example:
`vitae --data samples/academic site build --no-pdf --out /tmp/maya`.

Every link on the site starts with `/`, so serve it from the root of a
domain (`https://ada.example.org/`), not from a subfolder.

## What a site has

The built-in theme makes a page for each part of your CV that has
something in it:

| Page | Address | Shows |
|---|---|---|
| home | `/` | Your photo, current roles (positions with `site_role`), interests, your `index.md` as an introduction, highlighted projects as cards (then "All projects →" when the site has a projects page, in the menu or not), the three latest papers and news stories |
| research | `/research/` | Publications, newest first, then talks, newest first, and `[cv] talks_note` |
| teaching | `/teaching/` | Every course on the website, as the catalogue lists it, with the terms you taught it (not their notes) |
| service | `/service/` | Roles by where they are held, with their notes when `[site] service_notes = true` |
| projects | `/projects/` | Every project on the website, as a list: title, description and links, then role, status and years. `nav_hide = ["projects"]` keeps it out of the menu, reached from the home page's "All projects →" link under the highlighted projects (highlight at least one) |
| news | `/news/` | Every story |
| cv | `/cv/` | The PDFs `[site] pdfs` names, and the long CV as a web page: only with `[site] show = ["cv"]` |

The CV page is off unless you turn it on, since the whole site is your CV
already; without it no PDFs are built or published. A not-found page (`/404.html`, where GitHub Pages and most hosts look) is
written too. The home page describes you for search engines (schema.org
`Person`), and with `[site] url` set, pages carry canonical links and the
build writes `sitemap.xml`. Add `robots.txt` to `site/static/` if you want one.

## Your pages

Each file in `site/pages/` is a page, Markdown (`.md`, `.markdown`) or
HTML (`.html`, `.htm`):

| File | Address |
|---|---|
| `index.md` | `/`: the home page's introduction |
| `research.md` | `/research/`, in place of the built-in page |
| `lab.md` | `/lab/` |
| `talks/2026.md` | `/talks/2026/` |
| `talks/index.md` | `/talks/` |
| `404.md` | `/404.html`, in place of the built-in one |

Hidden files and folders (a `.drafts/` folder) are skipped. Two pages at one
address are an error that names both.

### Front matter

A page may start with YAML between `---` lines:

```markdown
---
title: The Lab
description: The Computing Education Research Lab.
nav: 3
layout: layout
permalink: /lab/
---
# The Lab
```

- `title`: the menu label, and the browser tab's (`Title | Site`; the page
  at `/` always shows the site's title). A page in place of a built-in one
  keeps that page's title unless it sets its own.
- `description`: for search engines and link previews.
- `nav`: its place in the menu (the built-in pages are 1 to 7, home first;
  a page with the same number goes after the built-in one). A page in place
  of a built-in one keeps its place. A page without one is not in the menu.
  `[site] nav`, when set, is the whole menu instead.
- `layout`: the template it goes in: `layout` by default, and for the page
  in place of a built-in one, that page's layout. So the page at `/`
  (`index.md`) goes in `home`, under your photo; `layout: layout` gives a
  plain page there instead.
- `permalink`: where it is served instead (`/about/`, or `/404.html`).
  Each part is a plain name: letters, digits, `-`, `_` and `.`, never
  starting with `.`.

### Showing your data

A page is a template before it is Markdown, so it can print anything from
your data with `{{ … }}` and `{% … %}`. Every value is HTML-escaped.

```markdown
{% if data.profile.interests %}
I work on {{ data.profile.interests | join(", ") }}.
{% endif %}

{% from "partials/lists.html.j2" import publication_list %}
{{ publication_list(data.publications) }}
```

The lists in `partials/lists.html.j2` are the ones the built-in pages show:

| Macro | Takes |
|---|---|
| `publication_list(pubs, numbered=true)` | `data.publications`, or a slice (`data.publications[:5]`) |
| `talk_list(talks)` | `data.presentations.talks` |
| `news_list(items)` | `data.news` |
| `course_list(courses)` | `data.teaching` |
| `service_list(groups)` | `data.service` |
| `project_cards(projects)` | `data.projects`, or a filtered list (`data.projects \| selectattr("highlight") \| list`) |
| `project_list(projects)` | The same, as the projects page's list |

Each prints one block of HTML with no blank line in it, so a Markdown page
keeps it whole.

A field that is empty is left out of the data, and printing or looping over
a missing field is an error that names the page, so test an optional one
first (`{% if data.profile.headline %}…{% endif %}`), or give a list a
fallback, which keeps a loop's `{% else %}`: `{% for item in
course.courses or [] %}`.

A Markdown page may hold HTML of its own, since your pages are trusted, and
that HTML is left as you wrote it. Its Markdown links and images must be web
or mail addresses, paths on the site or relative addresses: a `javascript:`
link, which a value printed into the page could otherwise make, keeps its
text and loses its link.

### What templates see

| Name | What it is |
|---|---|
| `data` | The public data, as `vitae export` writes it (`vitae schema export` describes it): `data.profile`, `data.employment`, `data.publications` (each with `citation`, styled text), `data.projects`, `data.news`, and so on |
| `site` | `title`, `name`, `full_name`, `url`, `description`, `photo`, `photo_url`, `social`, `credit`, `repository` (where vitae lives, for the credit), `self_names`, `roles` (the current positions' `site_role`s), `year`, `generator`, `pages` (the built-in pages there are, by name: `site.pages.research`), `stylesheet`, `custom_css` |
| `page` | `title`, `description`, `url`, and in a layout `content` (the page's body as HTML) |
| `nav` | The menu, each item with `label`, `url` and `current` |
| `pdfs` | The PDFs on the CV page, each with `label` and `url` |
| `cv` | The long CV as the CV page shows it (`{% with doc = cv %}{% include "cv-sections.html.j2" %}{% endwith %}`) |
| `jsonld` | On the home page only: the schema.org description of you, ready for a `<script type="application/ld+json">` |

`site.css.j2` sees only `style` (your `[style]`, with its `colors`), and
`sitemap.xml.j2` sees `site` and `urls` (every page's address but the
not-found one's).

Filters and functions: `| date` (`2025-07` to `July 2025`), `| year`,
`span(start, end)` (`2019 – Current`), `| url` (a safe link target or
nothing), `| rich` (styled text such as a citation, as HTML),
`authors(pub.authors, site.self_names) | rich` (`A, B, and C`, as the CVs
list them), `publication_link(pub)` (its DOI, else its `url`) and
`icon(name)` (one of the theme's icons as inline SVG, or nothing).

## Static files

Everything in `site/static/` is copied into the site as it is: images, a
`CNAME`, downloads. `site/static/css/custom.css` is linked on every page
after the theme's stylesheet, so a few rules there restyle the site without
touching the theme. Hidden files are skipped except `.well-known/` and
`.nojekyll`. A static file where the theme writes a page is an error.

## Changing the theme

A file in `site/templates/` replaces the theme's file of the same name; one
in the data folder's `templates/` does too, after it. The theme's files:

| File | What it is |
|---|---|
| `layout.html.j2` | Every page: head, header with the menu, footer |
| `home.html.j2` | The home page (it extends `layout`) |
| `site.css.j2` | The stylesheet, in your `[style]` colours |
| `sitemap.xml.j2` | The sitemap |
| `pages/research.html.j2` … `pages/cv.html.j2`, `pages/404.html.j2` | Each built-in page's body |
| `partials/lists.html.j2` | The lists |
| `partials/project.html.j2` | A project's card |
| `partials/project-parts.html.j2` | A project's links and its role, status and years, shared by its card and the projects page's list |
| `partials/social.html.j2` | One footer link: its icon, or its name |
| `cv-sections.html.j2`, `macros.html.j2` | The CV page's sections, shared with `vitae render --format html` |

Templates use Jinja's syntax (`{{ value }}`, `{% if %}`, `{# note #}`), which
reads almost exactly like Nunjucks. Every value prints HTML-escaped, even
inside `{% autoescape false %}`; `safe` and `tojson` are not there; and a
template cannot include a file from outside the templates folders.

## Settings

`[site]` in `vitae.toml`:

| Key | Default | What it does |
|---|---|---|
| `title` | your name | The header and browser tab |
| `url` | none | The site's address: canonical links, the sitemap, link previews |
| `description` | none | A sentence for search engines |
| `photo` | none | A path on the site (`/images/me.jpg`, from `site/static/`) or a web address |
| `nav` | the pages there are | The menu: `[[site.nav]]` tables, each a `label` and a `url` |
| `social` | none | Footer links: `[[site.social]]` tables, each a `name`, a `url` and an optional `icon`: one the theme draws (`github`, `linkedin`, `scholar`, `email`, `university`) or an image of yours (`/images/orcid.svg` from `site/static/`, or a web address). A link without one shows its name |
| `out` | `out/site` | Where the site is built, inside the data folder: not `out/` itself, where renders (a CV with contact details among them) go, nor the preview's `out/site-preview/` |
| `show` | none | Built-in pages that are off unless named: `cv` (the CV page, with its PDFs) |
| `nav_hide` | none | Built-in pages built as usual, and in the sitemap, but left out of the menu; a page of yours in their place too. Without effect when `nav` sets the menu. To drop a page altogether, use `hide` |
| `service_notes` | `false` | Publish service roles' notes (the long CV's details under each role) on the service page, and so in `vitae export` |
| `pdfs` | `long` | The CVs on the CV page (`short`, `resume`, any template of yours; never with contact details) |
| `hide` | none | Built-in pages to leave out (not built, not in the menu or the sitemap): `home`, `research`, `teaching`, `service`, `projects`, `news`. Their data stays: with `projects` hidden, the home page still shows the highlighted projects |
| `credit` | `true` | "Built with vitae" in the footer, linking to vitae's repository |

The colours are your `[style]` palette and `[style.colors]`, so the site
matches your PDFs. `vitae check` checks `[site]` like the rest.

## What stays private

The site is made from what `vitae export` would publish: nothing marked
`site: false` (courses, service roles, projects, user-defined sections), no
publication or talk still to review, no service role's notes (unless
`[site] service_notes = true` publishes them, on the service page and in
`vitae export`), and never `private.yml`. The PDFs on the site leave out the same. If a page would
publish a value of `private.yml` that the export does not already hold
(ignoring case, HTML escapes and typographic quotes), the build fails and
writes nothing. The check reads the text files of the site (pages, the
stylesheet, the sitemap, text files in `site/static/`), not PDFs or
images, and matches values as written: a phone number formatted another
way on a page of yours is yours to catch.

## Previewing

`vitae site serve` builds the site into `<data>/out/site-preview/` (never
the folder you publish) and serves it at `http://127.0.0.1:8080/`
(`--port` for another; the preview is only reachable from your own
machine, and answers only to `127.0.0.1` and `localhost`). It looks at
the data folder twice a second; when a file changes (your YAML,
`publications.bib`, `vitae.toml`, `templates/`, anything in `site/`) it
builds again, and an open page reloads itself. When a build fails, the
error shows at the bottom of the page and in the terminal, and the last
good build stays served until you fix it. Ctrl-C stops it.

The preview leaves out the PDFs, as LaTeX would slow each build; `--pdf`
builds them too. It fires no hooks, so a `site` hook that publishes runs
only on `vitae site build`.

## The output folder

The folder is kept by a manifest, `.vitae-site`, listing what the build
wrote. A build replaces and removes only those files:

- it will not build into a folder holding files it did not write (hidden
  ones, such as `.git`, aside);
- it will not write a new page over a file of yours;
- it never writes or removes through a symbolic link or a hidden name (but
  `.well-known/` and `.nojekyll`).

A folder vitae has built into before holds its manifest, and later builds
need nothing more. The first build wants an empty folder (hidden files
aside), so to build into a clone of the repository your host publishes,
start from an empty repository, or move its files (a `README`, a `CNAME`)
into `site/static/` so the build writes them. GitHub Pages also wants
`site/static/.nojekyll`.

The same data builds the same files, PDFs included: each PDF is dated by
the newest of your data files, `vitae.toml` and templates. A rebuild with
nothing new changes nothing and fires no hook. A fresh clone, or an edit to
`vitae.toml`, re-dates the PDFs.

## Publishing

`vitae site build` writes an ordinary folder of files, so any host that
serves files can publish it: upload `out/site/` by hand, or let GitHub do
it on every push.

### GitHub Pages, from GitHub Actions

When your data folder is a repository of its own on GitHub, `vitae site
workflow` adds `.github/workflows/vitae-site.yml`, which builds the site
on every push to the branch the repository is on (`main` when it has none
yet; `--branch` for another) and publishes it. `vitae init` asks whether
to add it (`vitae init --workflow` adds it without asking). Then, in the
repository's Settings > Pages, set Source to "GitHub Actions" and re-run
the workflow from the Actions tab. Every link starts with `/`, so the site
must be served from a domain's root: name the repository
`<you>.github.io`, or set a custom domain in Settings > Pages (a `CNAME`
in `site/static/` is not enough for an Actions deploy).

- **What it runs:** it installs the newest commit of vitae's repository
  (built once per commit, runner image and architecture, and cached),
  builds the site with `--no-hooks`, so a hook that publishes from your
  machine does not run in CI, and deploys it. vitae's repository must be
  public for CI to fetch it.
- **Another branch:** GitHub lets only the default branch deploy to Pages
  until you allow another under Settings > Environments > github-pages.
- **PDFs stay local:** it builds with `--no-pdf`, so CI needs no TeX. With
  the CV page on, the published CV page links no PDFs.
- **Updates:** running `vitae site workflow` again refreshes the file
  itself (vitae in CI is always the newest). A workflow of yours at that
  path is never replaced, and deleting the file's first line makes it
  yours.
- **Privacy:** Pages from a private repository needs a paid plan. In a
  public repository every file is public: keep `private.yml` out of it
  (list it in `.gitignore`; the build does not need it), and know that
  entries kept off the website (`site: false`, `cvreview`) are public
  there too.
- **Repository root:** the data folder must be the repository's root,
  since GitHub runs only the root's `.github/workflows/`; vitae refuses to
  write it into a data folder inside another repository. No MCP tool
  writes a workflow: it runs code in CI, so only you add one.

### From your own machine, with a hook (advanced)

`vitae site build` fires the `site` hook event when it changed a file,
with `VITAE_FILE` set to the folder it wrote (the README's Hooks section
has the rest). A hook can publish from there, with the PDFs your machine's
TeX builds:

**A GitHub Pages repository** checked out as the output folder:

```toml
[site]
out = "out/site"      # a clone of github.com/you/you.github.io

[[hooks]]
on = ["site"]
run = "cd \"$VITAE_FILE\" && git add -A && git commit -qm 'Update site' && git push -q"
```

**Any server** you can reach with `rsync`:

```toml
[[hooks]]
on = ["site"]
run = "rsync -a --delete --exclude .vitae-site \"$VITAE_FILE\"/ you@host:/var/www/site/"
```

**Rebuild and publish after every change** to your data. A build that a
hook starts fires no hooks of its own (hooks never fire inside a hook), so
one hook does both:

```toml
[[hooks]]
on = ["change"]
run = "vitae site build && cd out/site && git add -A && (git diff --cached --quiet || git commit -qm 'Update site') && git push -q"
timeout = 600   # LaTeX builds the PDFs
```

## From an assistant

`vitae mcp` has two tools for the site. `site_pages` lists the pages a
build would make (each address and title, the built-in page it is or
replaces, the file in `site/pages/` it comes from, its place in the menu),
and `site_build` builds the site into `[site] out`, the only place it
writes, and fires the `site` hooks like the command. Its `no_pdf` leaves
the PDFs out, and so removes those an earlier build put there. An output
folder that is, or goes through, a symbolic link is left to
`vitae site build`.
