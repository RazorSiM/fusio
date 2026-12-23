# Fusio — Agent Guide

Read [GLOSSARY.md](GLOSSARY.md) first, then check `bd ready` to see the next unblocked ticket.

## Environment & Checks

All Rust/C++ tools come from `devenv` (`devenv shell -- <cmd>` when direnv is not active).
Blender (optional, only for `backends/blender/` verification) comes from system `PATH`.

Run before finishing any ticket:

```sh
devenv shell -- cargo test
devenv shell -- cargo clippy --all-targets -- -D warnings
devenv shell -- cargo fmt --check
```

When touching schemas (`crates/fusio-core/src/schema.rs`), regenerate `schema/*.schema.json` and
verify the schema freshness test passes. When touching `backends/blender/`, run:

```sh
blender -b --factory-startup --python-exit-code 1 -P backends/blender/check_blender.py
```

## Task Tracking (`beads`)

This repository tracks all epics, architectural decisions, and implementation tickets in `beads`
(`.beads/`).

```sh
bd ready                          # next unblocked tickets
bd show <id>                      # full spec, design notes, and acceptance criteria
bd update <id> --claim            # claim a ticket before starting work
bd close <id> --reason "..."      # close once checks pass
bd graph                          # inspect full dependency graph
```

- Work one ticket at a time; follow each ticket's acceptance criteria strictly.
- If a ticket uncovers follow-up work, create a linked bead (`bd create ... --deps discovered-from:<id>`)
  rather than expanding scope silently.

## Repo Hygiene & Open-Source Rules

- **Clean room only:** Never mention external/personal projects, sibling repository paths, private
  notes/vaults, or commercial third-party keycap sets/boards in code, comments, schemas, tests,
  or docs.
- **Terminology:** Use **Cherry profile** (`cherry` / `CHE`) and **textured ABS / metallic ABS**
  (`doubleshot` / `uv-print`). Keep `"GMK"` strictly as an accepted profile alias inside the KLE
  importer (`kle.rs`). Use R-rows (`R0`–`R5`, where `R1` is function/number row and `R4` is bottom).
- **No third-party board models:** Fusio is BYOB (Bring Your Own Board) via `layout.json` / KLE.
  Only Fusio's own original parametric HHKB 60% (7u) example board lives in the repo.
- **No pre-baked legend sprites:** Legends are rasterized live in Rust (`skrifa` + `resvg`).
- **Keep Blender thin:** No Blender GUI addon, no mesh/boolean code in Blender, and zero imports
  of Rust/Python `fusio` packages inside `backends/blender/`. Blender consumes only `manifest.json`,
  `.glb`, and `legends.png`.
- **OSS licenses only:** Code is Apache-2.0 (with `NOTICE`); bundled fonts are SIL OFL 1.1. Never
  commit non-OSI (`CC BY-NC-*`), commercial, or unattributed assets.
- **Agent-friendly CLI contract:** Every CLI command must support `--json` (valid JSON on stdout,
  human diagnostics on stderr), structured validation errors (`file`, `path`, `code`, `message`),
  and deterministic exit codes (`0` ok, `1` runtime error, `2` validation error).
- Commit only when the user asks.
