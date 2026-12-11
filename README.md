# vitae

Keep the facts of your CV in one folder — YAML for most sections, BibTeX for
publications — and let `vitae` do the rest:

- render a **long** and a **short** CV to PDF through LaTeX (`latexmk -xelatex`);
- **export** a JSON snapshot for a website, without your private contact details;
- run **hooks** after every change (for example, export to your website's repo and commit);
- serve an **MCP** server so an assistant can add and query entries.

> Status: early development. See `docs/PLAN.md` for the design and build order.

## Install

```bash
cargo install --path .
```

Hooks and MCP registration call `vitae` by name, so it needs to be on your `PATH`.
Rendering needs `latexmk`, `xelatex` and the Libertinus fonts.

## Your data

`vitae` never stores your CV in this repository. The data folder is found in this order:

1. `--data <dir>`
2. `$VITAE_DIR`
3. `data_dir = "…"` in `~/.config/vitae/config.toml`
4. `~/.local/share/vitae`

Making the data folder its own private git repository gives you history and backup.

## License

MIT
