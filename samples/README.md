# Samples

Two complete data folders for made-up people. All names, institutions, venues,
DOIs and contact details are fictional. Use them to try vitae, or as a starting
point for your own folder.

| Folder | Who | Shows |
|---|---|---|
| `academic/` | Maya Okafor, a computer science professor | Every built-in section, publications in `publications.bib` (conference, journal, chapter, abstract, workshop), awards, a `dated` user-defined section (`sections/memberships.yml`), projects (`projects.yml`, one kept off the website) and news stories (`news.yml`), which its `vitae.toml` turns on with `[cv] show = ["projects", "news"]`; and a website (`site/`: an introduction, a lab page, a photo; `[site]` in `vitae.toml`) |
| `resume/` | Jordan Rivera, a backend engineer | A one-page résumé: `headline`, `summary` and `location` in the profile, `categories` and `dated` user-defined sections marked `forms: [resume]` |

## Build them

```bash
vitae --data samples/academic render long --contact   # 3 pages
vitae --data samples/academic render short            # 2 pages, no contact details
vitae --data samples/resume render resume --contact   # 1 page
vitae --data samples/academic site build              # the website, in samples/academic/out/site/
```

Try a look without changing anything (see the README's Styles):

```bash
vitae --data samples/academic render long --contact --look fancy --palette harbor
vitae --data samples/resume render resume --look fancy --palette crimson
vitae --data samples/academic render --list      # every template, look and palette
```

The PDFs land in each folder's `out/` (not committed), named after the person and template;
one rendered with `--contact` ends in `-contact.pdf`, and a trial look adds it to the name
(`maya-okafor-long-fancy-harbor-contact.pdf`). `vitae --data samples/academic check`
validates a folder, and `vitae --data samples/academic list talks` shows its entries.

The LaTeX test suite renders both samples, so they stay in step with the templates:

```bash
cargo test --all-features --test latex -- --ignored
```
