# Fusio

*Fusio* (Latin: casting / pouring) is a fast, open-source Rust toolkit for mechanical keycap
design:

- **Keycap modeling** — parametric profiles (Cherry profile, extensible) → watertight,
  exact-normal quad meshes and compound shapes exported directly to `.glb`, `.obj`, and `.stl`.
- **Surface: labels, legends & novelties** — live font rendering (`Fusio Sans` + OFL scripts +
  bring-your-own `.ttf`/`.otf`), procedural icons, programmatic per-symbol vector overrides,
  custom 1-colour icons, and 1:1 mm multi-ink novelties packed into high-resolution legend atlases.
- **Materials & colour** — physical material descriptors (textured ABS, metallic ABS, doubleshot
  vs UV-printed inks, clear inserts), CIE Lab / ΔE2000 colour math, glTF PBR previews, and
  calibrated Cycles shader presets.
- **Kitting** — native versioned JSON schemas (`keyset.json`, `kits/*.json`) + KLE import,
  layout scaffolding, coverage verification, instant 2D previews, and kit-sheet overlays.
- **Keyboard layout & placement** — native `layout.json` + KLE import; matches kit caps onto
  keyboard seats and exports ready-to-render 3D `.glb` scenes, plus one original parametric
  unibody HHKB 60% (7u spacebar) example board.
- **Agent-friendly CLI & library** — single binary (`fusio`) with `--json` output, runtime JSON
  Schema export (`fusio schema`), and the `fusio-core` Rust crate.

Rendering is intentionally **modular**: `fusio` exports renderer-agnostic `.glb` + `legends.png`
+ `manifest.json` usable in any 3D app, alongside an optional, thin headless Cycles script under
`backends/blender/` for calibrated kit-sheet and example-board renders.

## Development

```sh
devenv shell -- cargo check
devenv shell -- cargo test
devenv shell -- cargo clippy --all-targets -- -D warnings
devenv shell -- cargo fmt --check
```

## Documentation

- Domain vocabulary: [GLOSSARY.md](GLOSSARY.md)
- Agent guide: [AGENTS.md](AGENTS.md)

## Licence

Licensed under the **Apache License 2.0** (see [LICENSE](LICENSE) and [NOTICE](NOTICE)).
Bundled fonts under `assets/fonts/` are licensed under the **SIL Open Font License 1.1**.
