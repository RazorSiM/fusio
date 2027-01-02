<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/public/logo-dark.svg">
    <img src="docs/public/logo.svg" alt="Fusio" width="400">
  </picture>
</h1>

*Fusio* (Latin for casting, pouring) is a toolkit for designing mechanical keycaps, as a command
line program and a Rust library. You describe a keyset in JSON: colours, legends, kits. Fusio checks
it, draws it, tells which keyboards it covers, and makes the caps in 3D.

![A 60% keyboard with cream, purple and orange keycaps, rendered from the demo keyset](docs/images/keyboard.webp)

- **Checks** the whole project and reports every problem at once, for people and for programs.
- **Draws** kits and keyboards as SVG and PNG in less than a second.
- **Compares** kits with keyboards, lists the caps that are missing, surveys all built-in curated
  keyboards offline, and imports layouts from KLE.
- **Models** every cap and exports meshes (`.glb`, `.obj`, `.stl`), a legend texture and a manifest
  for any renderer.
- **Renders** pictures with measured colours in Blender, with Cycles or OctaneRender, if you have
  them, and finishes them as labelled kit sheets.

It comes with the Cherry and SA profiles, open-source fonts for Latin, Cyrillic, Greek, Japanese and Korean
legends, and 64 curated example keyboards across nine families, from sub-40% and ortholinear to Alice,
ergonomic, split, and full size.

![The kit sheet of the demo keyset, with the rows and sizes of its caps](docs/images/kit-sheet.webp)

## Quick start

[Download Fusio](docs/install.md) for Linux, Windows or macOS. It is one file, and nothing to build.
With Nix, `nix run github:RazorSiM/fusio` runs it. Then make a keyset:

```sh
fusio init my-keyset
fusio validate my-keyset
fusio preview my-keyset -o my-keyset/previews
fusio coverage my-keyset --layout example:hhkb-7u
fusio export my-keyset -o my-keyset/build
```

`my-keyset/previews/kit_base.png` shows the kit. [Your first keyset](docs/getting-started.md) goes
on from there. `examples/demo` is the keyset in the pictures above.

## Documentation

The guides are also a website, with search: [fusio.raz.wtf](https://fusio.raz.wtf).

Start here:

- [Install](docs/install.md): downloads, Nix, building it, and the optional programs.
- [Your first keyset](docs/getting-started.md): from an empty folder to two kits and a keyboard.
- [Pictures](docs/pictures.md): previews, renders with Blender, kit sheets, files for the web.
- [Problems](docs/problems.md): every message code, and what to do about it.
- [Fusio Studio](docs/studio.md): the same in a window, to see and drag instead of writing JSON.

Designing a keyset:

- [Project files](docs/format.md): the folder, and every field of `keyset.json` and the kits.
- [Legends, icons and novelties](docs/surface.md): what a cap prints, fonts, your own artwork.
- [Materials and colour](docs/materials.md): plastics, inks, and what each output shows of them.
- [Profiles, caps and meshes](docs/profiles.md): rows, sizes, shapes, homing marks, mesh files.
- [Keyboards](docs/layouts.md): layouts, imports from KLE, coverage, placements, cases, the
  example boards.

Using Fusio from other programs:

- [For AI agents](docs/agents.md): the way to work for an agent, also as `fusio guide`. There is a
  [skill](docs/install.md#a-skill-for-ai-agents) that leads there.
- [Command line](docs/cli.md): every command and option, `--json`, exit codes.
- [The export](docs/export.md): the manifest and the legend atlas, for any renderer.
- [The Rust library](docs/library.md): examples for `fusio-core`.
- [The Blender scripts](docs/blender.md): the Cycles and OctaneRender scripts on their own.

Working on Fusio:

- [Working on Fusio](docs/CONTRIBUTING.md): setup, checks, tests, what can go in.
- [Architecture](docs/architecture.md): crates, modules, frames and units, adding things.
- [Design decisions](docs/decisions.md): why it is the way it is.
- [Glossary](docs/glossary.md): what the words mean.
- [Agent guide](AGENTS.md): the rules in short, for AI agents.

## What it does not do

- The caps are for pictures. They can have stems, but not to the accuracy that a switch needs, so
  they are nothing to print or mould.
- Cherry and SA are the only profiles so far.
- Every keyboard gets a [case](docs/layouts.md#cases) of Fusio's own design, made round its keys. You
  cannot bring a case of yours.

## Licence

Fusio is under the [Apache License 2.0](LICENSE). The fonts in `assets/fonts/` are under the SIL
Open Font License 1.1, except Fusio Gorton, which is under the MIT License. [NOTICE](NOTICE) names the
authors of the fonts and libraries.
