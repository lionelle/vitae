# Getting started

This guide takes you from nothing to a CV you can print: install vitae,
make a data folder, put your career in it, check it and render it, then
build your website from the same data. An assistant comes after that, and
hooks and the JSON export last, under Advanced, for when you want them.
The [README](../README.md) is the reference for every command and
setting; this is one path through them.

The examples use a made-up person, Ada Example. Use your own details.

## 1. Install vitae

vitae is written in Rust. Install Rust with [rustup](https://rustup.rs),
then build vitae from its repository:

```bash
git clone https://github.com/lionelle/vitae.git
cd vitae
cargo install --path .
vitae --version
```

The repository's `rust-toolchain.toml` makes rustup fetch the right Rust
version on first use. `cargo install` puts `vitae` in `~/.cargo/bin`,
which rustup adds to your `PATH`; hooks and assistants call it by name.

PDFs need TeX Live with `xelatex` and `latexmk`. On Debian or Ubuntu:

```bash
sudo apt-get install texlive-xetex texlive-latex-recommended texlive-latex-extra \
  latexmk lmodern fonts-lmodern texlive-fonts-recommended
```

The templates use the Libertinus fonts when they are installed, and Latin
Modern otherwise. Without TeX you can still render Markdown, HTML and the
TeX itself.

## 2. Choose where your data lives

vitae keeps your CV in a folder of its own, never in vitae's repository.
Pick a folder and tell your shell about it, in `~/.bashrc` or your shell's
profile:

```bash
export VITAE_DIR=~/cv
```

Every command then finds it. Instead, you can set `data_dir = "~/cv"` in
`~/.config/vitae/config.toml`, or pass `--data ~/cv` to a command. With
none of these, vitae uses `~/.local/share/vitae`.

## 3. Create the folder

```bash
vitae init --name "Ada Example"
```

This writes:

- `vitae.toml`: your settings, every option listed and commented out;
- `profile.yml`: your name;
- an empty file for each section (`employment.yml`, `teaching.yml`, …,
  `publications.bib`) and a `sections/` folder for sections of your own;
- `.schema/`: a JSON Schema per file, for your editor;
- `.gitignore`, which keeps `out/` (where vitae writes your CVs) out of
  git.

At a terminal, `init` also asks whether to add a workflow that publishes
a website with GitHub Pages. Answer no for now; part 8 comes back to it.

Make the folder a git repository, for history and backup:

```bash
cd ~/cv
git init
git add -A
git commit -m "Start my CV"
```

Keep that repository private. If it might ever be shared, first add
`private.yml` (part 7) to `.gitignore`.

## 4. Write your profile

Only `name` is required. Open `profile.yml` and add what you have:

```yaml
name: Ada Example
headline: Assistant Professor of Computer Science
website: https://ada.example.org
interests:
- Computing Education
education:
- degree: PhD
  field: Computer Science
  school: Example University
  date: May 2020
```

The profile also takes a `summary` (the résumé's opening paragraph),
`orcid`, `openalex` (your OpenAlex author id, for part 5), `certifications`
and more: `vitae schema profile` lists every field. Each file's first line
points at its schema, so an editor that uses yaml-language-server (VS
Code's YAML extension, for one) completes field names and flags mistakes
as you type.

Two things to know when you edit by hand:

- **Comments are not kept.** When vitae changes a file, it rewrites it in
  a canonical form.
- **Entries get ids.** vitae gives every entry an `id` so commands can
  name it. After adding entries by hand, `vitae check` says when some
  have none, and `vitae fmt` writes them.

## 5. Add your career

`vitae add SECTION` adds an entry. At a terminal it asks for each field;
`--set FIELD=VALUE` gives fields up front, and then it asks only for the
required ones you left out. A section answers to its singular:
`position`, `course`, `role`, `paper`, `talk`, `project`, `news`.

```bash
vitae add position
vitae add position --set title="Assistant Professor" --set org="Example University" \
  --set start=2024 --set 'bullets=[Teaches introductory programming]'
```

It prints the new entry's id: `Added assistant-professor-2024 to
employment.yml`. A value is text as you type it, except `true`, `false`
and YAML lists (`[a, b]`). Dates take any of `2024`, `2024-09`,
`2024-09-01`, `Sep 2024` and `Fall 2024`.

**Teaching.** A course, then each term you taught it:

```bash
vitae add course --set title="Introduction to Programming" --set school="Example University"
vitae add semester --set course=introduction-programming --set term="Fall 2025"
```

**Service.** A role names the group it belongs to (where it was held):

```bash
vitae add role --set group="Example University" --set name="Curriculum Committee" \
  --set level=Department --set start=2025
```

**Papers** live in `publications.bib`, ordinary BibTeX you can also use in
LaTeX. vitae only ever rewrites the entries it changes. There are three
ways in:

- By DOI: `vitae add paper --doi 10.xxxx/your-paper` fetches the BibTeX
  from doi.org, and asks only for what it cannot know (a short venue name,
  an award).
- From OpenAlex: put your author id in `profile.yml` (`openalex:
  A5000000001`), look with `vitae pubs import --dry-run`, then run
  `vitae pubs import` (add `--select` to pick which works). Each
  imported entry is marked `cvreview = {true}`: it stays off your CVs and
  your website until you have checked it and deleted that line, and
  `vitae check` lists the ones left.
- By hand: `vitae add paper --set kind=journal --set title="Learning from
  Examples" --set 'author=[Ada Example, Dana Chen]' --set journal="Journal
  of Examples" --set date=2025`, or write the BibTeX yourself.

**Talks** go in `publications.bib` too, marked with `keywords = {talk}`:

```bash
vitae add talk --set type=Keynote --set title="On Examples" --set 'author=Example, Ada' \
  --set eventtitle="Example Conference" --set venue=Springfield --set date=2025-10-17
```

**Sections of your own**, such as skills or memberships, take one command
to create:

```bash
vitae section new skills --title Skills --layout categories
vitae add skill --set label=Languages --set 'items=[Rust, Python]'
```

A section's layout is `categories` (a label and its items, as here),
`list` (titles with optional details) or `dated` (a title, an
organization, dates and details).

**Changing entries.** `vitae list` shows every section and how many
entries it holds, and `vitae list employment` shows that section's
entries with their ids. Then:

```bash
vitae edit position assistant-professor-2024 --push 'bullets=Directs the lab'
vitae end position assistant-professor-2024      # it ends this year; --date for another
```

`edit` also takes `--set` and `--unset`. Every change is checked like
`vitae check` before anything is written, and only that section's file is
rewritten.

## 6. Check

```bash
vitae check
```

It prints `ok: 11 entries, 0 warnings`, or every problem it found, each
naming the file, the entry and the field. Run it after you edit a file by
hand. It also says when LaTeX is missing.

## 7. Render your CV

```bash
vitae render long --format md    # ~/cv/out/ada-example-long.md: no TeX needed
vitae render long                # ~/cv/out/ada-example-long.pdf
vitae render short
vitae render resume
```

- **long**: everything.
- **short**: about two pages: current positions, papers with an award,
  and the last five years (`recent_years`) of papers and talks.
- **resume**: one page: summary, experience, education, and the sections
  of your own marked `forms: [resume]`.

`--format` also takes `html` (one web page) and `tex`.

**Contact details** live in `private.yml`, which you write by hand:

```yaml
email: ada@example.org
phone: 555-0100
address:
- 1 Example Street
- Springfield
```

Run `chmod 600 private.yml`; `vitae check` warns while others can read
it. Only `vitae render … --contact` prints these details, into a file of
its own that only you can read (`ada-example-long-contact.pdf`). Nothing
else publishes them: not the export, not the website.

**Style.** Try a look before you settle on it:

```bash
vitae render long --look fancy --palette harbor   # …-long-fancy-harbor.pdf
vitae render --list                               # every look, palette and template
```

A trial goes to a file of its own, so your usual PDF stays as it was. To
make a choice your default, find its line under `[style]` in
`vitae.toml`, remove the `#` and fill it in:

```toml
[style]
look = "fancy"
palette = "harbor"
```

**A year, or some sections**, for an annual review or a report:

```bash
vitae render long --year 2025                       # …-long-2025.pdf
vitae render long --year 2025 --section papers,talks
```

`vitae.toml` holds the other settings, each explained in its comments:
`[cv] self_names` bolds your name in author lists, `order` sets the order
of the sections, `hide` leaves some out, and `recent_years` sets the short
CV's window. To change a template itself, copy it from vitae's
`templates/` into `~/cv/templates/` and edit it there (see the README's
Rendering).

## 8. Build your website

The same data makes a static website: a home page with your photo, roles
and interests, pages for research, teaching, service, projects and news,
and pages of your own.

```bash
vitae site init     # site/pages/index.md (the home page's introduction), site/static/, site/templates/
vitae site serve    # a preview at http://127.0.0.1:8080/
```

Leave the preview open while you work: it builds again whenever a file in
the data folder changes, and the page reloads. Write your introduction in
`site/pages/index.md`, put a photo in `site/static/images/`, and set the
site's address and photo under `[site]` in `vitae.toml`: every setting is
listed there, commented out, so remove the `#` from the ones you want:

```toml
[site]
url = "https://ada.example.org"
photo = "/images/me.jpg"
```

Then build it:

```bash
vitae site build    # ~/cv/out/site/
```

Upload `out/site/` anywhere that serves files. Every link starts with
`/`, so serve it from the root of a domain, not a subfolder.

**Publish with GitHub Pages.** GitHub can build and publish the site on
every push, from your data folder's own repository. Pages from a private
repository needs a paid GitHub plan; in a public one every file is
public, entries you keep off the website included. So before you push,
keep `private.yml` out (the site never needs it). If you have already
committed it, it is in the repository's history, which would go public
too: remove it from the history first, or start a new repository.

Create an empty repository on GitHub, named `<you>.github.io` (or give it
a custom domain later, in its Settings > Pages), then:

```bash
echo private.yml >> .gitignore
vitae site workflow                 # writes .github/workflows/vitae-site.yml
git add -A
git commit -m "Publish my website"
git remote add origin git@github.com:<you>/<you>.github.io.git
git push -u origin HEAD
```

Then, in the repository's Settings > Pages, set Source to "GitHub
Actions", and re-run the workflow from the Actions tab. The workflow
leaves out the PDFs, so it needs no TeX.

The site holds only what the export publishes: never `private.yml`,
nothing you mark `site: false`, nothing still marked `cvreview`, and no
service role's notes (unless `[site] service_notes = true`).
[docs/website.md](website.md) covers the rest: your own pages, the data
a page can show, the theme, every setting, and other ways to publish.

## 9. An assistant (optional)

`vitae mcp` lets an assistant read and change your CV over the Model
Context Protocol. With Claude Code:

```bash
claude mcp add vitae -- vitae mcp
```

Then ask it, for example, to add last week's keynote or to list this
year's service. Its changes go through the same checks as yours. The
README's MCP section lists the tools.

## Advanced

Most people need nothing more than the parts above. These two are for a
setup of your own.

### Hooks

`vitae.toml` can run a command after every change, render, export or site
build. Hooks run in the data folder, so this one commits each change to
your data repository:

```toml
[[hooks]]
on = ["change"]
run = "git add -A && git commit -qm \"vitae: $VITAE_EVENT $VITAE_ID\""
```

A hook that fails is reported, and your change stays made. Changes made
by an assistant fire the same hooks. The README's Hooks section lists
the events and the variables a hook gets, and docs/website.md's
Publishing shows hooks that publish the site from your own machine.

### The JSON export

`vitae export` prints the website's data as JSON, for another site
generator or a script: everything but `private.yml` and what you keep off
the website, with citations already formatted. `--to PATH` writes it to a
file, and `vitae schema export` prints its JSON Schema. A hook can keep
another site's copy current:

```toml
[[hooks]]
on = ["change"]
run = "vitae export --to ~/my-site/data/cv.json"
```

## Where to go next

- The [README](../README.md): every command, the data files and every
  setting.
- [docs/website.md](website.md): the website in full.
- `samples/academic` and `samples/resume`: complete data folders for two
  made-up people. Try `vitae --data samples/academic render long --format
  md` from vitae's repository.
- [CONTRIBUTING.md](../CONTRIBUTING.md): to change vitae itself.
