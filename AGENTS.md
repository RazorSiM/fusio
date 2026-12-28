# Fusio: agent guide

Read [docs/architecture.md](docs/architecture.md), [docs/decisions.md](docs/decisions.md) and
[docs/glossary.md](docs/glossary.md) first. [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md) explains the
setup, the checks and the tests, and the [README](README.md#documentation) lists all documents.

## Environment & Checks

All Rust/C++ tools come from `devenv` (`devenv shell -- <cmd>` when direnv is not active).
Blender (optional, only for `backends/blender/` verification) comes from system `PATH`.

Run before finishing any change:

```sh
devenv shell -- cargo test
devenv shell -- cargo clippy --all-targets -- -D warnings
devenv shell -- cargo fmt --check
```

When touching schemas (`crates/fusio-core/src/schema.rs`), regenerate `schema/*.schema.json` and
verify the schema freshness test passes. When touching `backends/blender/`, run:

```sh
blender -b --factory-startup --python-exit-code 1 -P backends/blender/check_blender.py
# When OctaneRender + OctaneServer are available and touching fusio_octane.py / fusio_common.py:
blender -b --python-exit-code 1 -P backends/blender/check_octane.py
```

Every fact has one place in the documents. When you change what Fusio does, change the document that
says so: tests in `crates/fusio-cli/tests/docs.rs` compare them with the program.

## Scope of a Change

- Do one thing at a time, and do all of it: the code, its tests and the document that describes it.
- If you find something else that needs work, report it rather than widening the change silently.

## Repo Hygiene & Open-Source Rules

- **Clean room only:** Never mention external/personal projects, sibling repository paths, private
  notes/vaults, or commercial third-party keycap sets/boards in code, comments, schemas, tests,
  or docs.
- **Terminology:** Use **Cherry profile** (`cherry` / `CHE`), **SA profile** (`sa`) and **textured
  ABS / metallic ABS** (`doubleshot` / `uv-print`). Keep `"GMK"` strictly as an accepted profile
  alias inside the KLE importer (`kle.rs`). Use R-rows (`R0`–`R5`, where `R1` is function/number row
  and `R4` is bottom).
- **No third-party board models:** A keyboard is a layout: one of Fusio's examples, or the user's own
  `layout.json` or import. The repo may have examples of any standard layout, under generic names
  (`60-ansi-tsangan`) and written by us, not copied from files under another licence. Every case is
  Fusio's own original, parametric design round a layout, never a model of somebody's keyboard.
- **No pre-baked legend sprites:** Legends are rasterized live in Rust (`skrifa` + `resvg`).
- **Keep Blender thin:** No Blender GUI addon, no mesh/boolean code in Blender, and zero imports
  of Rust/Python `fusio` packages inside `backends/blender/`. Blender consumes only `manifest.json`,
  `.glb`, and `legends.png`.
- **OSS licenses only:** Code is Apache-2.0 (with `NOTICE`); bundled fonts are SIL OFL 1.1 or MIT.
  Never commit non-OSI (`CC BY-NC-*`), commercial, or unattributed assets.
- **Agent-friendly CLI contract:** Every CLI command must support `--json` (valid JSON on stdout,
  human diagnostics on stderr), structured validation errors (`file`, `path`, `code`, `message`),
  and deterministic exit codes (`0` ok, `1` runtime error, `2` validation error).
- Commit only when the user asks. Messages are Conventional Commits, because they decide the next
  version: see [Commits and releases](docs/CONTRIBUTING.md#commits-and-releases).
