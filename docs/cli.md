# Command line

Every command of `fusio`, and what it answers. `--help` after a command says the same in the
terminal.

| To | Use |
| --- | --- |
| start | [`init`](#fusio-init), [`kit build`](#fusio-kit-build), [`kit scaffold`](#fusio-kit-scaffold), [`kit iso`](#fusio-kit-iso), [`import kle`](#fusio-import-kle) |
| check | [`validate`](#fusio-validate), [`coverage`](#fusio-coverage) |
| look | [`preview`](#fusio-preview) |
| render | [`blender build`](#fusio-blender-build), [`blender render`](#fusio-blender-render), [`sheet`](#fusio-sheet), [`web`](#fusio-web) |
| use elsewhere | [`export`](#fusio-export), [`cap mesh`](#fusio-cap-mesh) |
| look up | [`guide`](#fusio-guide), [`list`](#fusio-list), [`schema`](#fusio-schema), [`cap inspect`](#fusio-cap-inspect), [`cap template`](#fusio-cap-template), [`info`](#fusio-info) |

## For all commands

- `<PROJECT>` is the keyset's folder or the `keyset.json` in it.
- **Files you work on are never written over.** `init`, `kit build`, `kit scaffold`, `kit iso`, `import kle`
  and `cap template` stop with `file-exists` instead. Generated files are replaced.
- `--json` prints one JSON document on stdout, also if the command fails. Messages for people about
  a failure are on stderr either way.
- `--help` explains a command, and `fusio --version` prints the version.

| Exit code | Meaning |
| --- | --- |
| 0 | it worked |
| 1 | a failure at run time, such as a full disk or a missing program |
| 2 | a problem of the input: a wrong file, a wrong argument, or seats without a cap that fits in `coverage` |

Wrong usage, such as an unknown option, is exit code 2 with a message on stderr and nothing on
stdout.

## For scripts

The same input always gives the same previews and exports, byte for byte, so a comparison with an
earlier result shows what changed. From Rust, use [the library](library.md) instead. [For AI
agents](agents.md) says how to design a keyset with these commands.

With `--json`, a failure looks like this for every command:

```json
{
  "ok": false,
  "errors": [
    {
      "file": "kits/base.json",
      "path": "keys[1].style",
      "code": "unknown-style",
      "message": "unknown style 'alhpa': did you mean 'alpha'?"
    }
  ]
}
```

The sections below list the fields that `--json` answers with on success. New versions may add
fields.

## `fusio guide`

```sh
fusio guide
fusio guide surface
```

Prints one of these documents, as Markdown. They are inside the program, so they are always those
of its version. Without a name it is [the page for AI agents](agents.md), which lists the others. A
name is that of the document's file: a link to `surface.md` is `fusio guide surface`.

`--json`: `topic`, `text`.

## `fusio init`

```sh
fusio init my-keyset --template tkl
fusio init my-keyset --profile sa
fusio init my-keyset --profile sa --bottom-row R4
fusio init my-keyset --template tkl --iso nordeuk
```

Creates the folder of a new keyset. The keyset is named after the folder.

- `--template` is `minimal` (one kit for a 60% HHKB board), `tkl` (an ANSI base kit and a numpad),
  or `complete` (all seven modular starter kits).
- `--profile` is the [profile](profiles.md#profiles) of its caps, `cherry` or `sa`. If left out, it is
  `cherry`.
- `--bottom-row` is the row of the caps in [the bottom row](profiles.md#the-bottom-row), if it is not
  the usual one of the profile.
- `--iso` adds a deduplicated ISO add-on kit to the new project for one or more built-in locales or
  bundles (repeatable, e.g. `--iso nordeuk` or `--iso fr --iso it`). Run `fusio list locales` for
  every built-in name.

`--json`: `name`, `project`, `template`, `files`.

## `fusio validate`

```sh
fusio validate my-keyset
```

Checks the whole project and reports every problem at once, including seats of a
[placement](layouts.md#placements) that no kit covers.

`--json`: `ok`, `name`, `keys`, `distinct_caps`, `distinct_legends`, `kits` with `kit`, `name` and
`keys` each, and `colourways` with their names if the keyset has any.

## `fusio coverage`

```sh
fusio coverage my-keyset --layout example:hhkb-7u
fusio coverage my-keyset --layout example:tkl-iso --locale nordeuk
fusio coverage my-keyset --all
fusio coverage my-keyset --all --kits base --locale de
```

Says how the kits fit a keyboard, seat by seat, or surveys all built-in curated keyboards offline.
One of these has to be there:

- `--layout` is a layout file, from the working folder, or a built-in example. Placements on that
  layout are checked one by one, as they are. If there are none, all kits are used in their order.
  The exit code is 2 if a seat has no cap, or only one of a wrong row.
- `--all` looks at [all built-in curated keyboards](layouts.md#all-built-in-keyboards) offline. The
  exit code is 0, however few they fit.
- `--locale` localizes physical ISO seats (of `--layout`, or of every physical ISO board with
  `--all`). Accepts any built-in locale (`de`, `fr`, `uk`, …), a multi-region bundle (`nordeuk`,
  `euro`, …), or a custom `locales/<name>.json` file (relative paths are looked up from the working
  folder first, then the project folder).
- `--kits` limits the check to the named kit IDs (comma-separated or repeatable). An unknown kit ID
  fails with exit code 2 (`unknown-kit`).

`--json` with `--layout`: `ok`, and `reports` with `ok`, `layout`, `placement`, `totals`, `missing`,
`wrong_row`, `could_fit`, `filled`, `kits` and `seats` each. In `wrong_row` and `could_fit`, `legend` and
`cap` are what the keyboard has, and `has` is the cap from a kit. Where nobody knows the legend of a
key, there is `"unknown": true`. [Coverage](layouts.md#coverage) explains the words.

`--json` with `--all`:

- `source`: `"curated"`.
- `kits`: the kit IDs that were checked.
- `locales`: the names of any locales applied to physical ISO boards.
- `survey`: the full survey report, containing:
  - `totals`: how many `keyboards` were checked, and how many of these are `as_designed`,
    `could_fit`, or only have caps of a `wrong_row` on some keys.
  - `families`: the same by kind of keyboard.
  - `near_misses`: what keyboards lack that lack one to three caps, with the names of the `keyboards`.
  - `advice`: the steps, each with the caps to `add`, the names of the keyboards that it `wins`, and
    how many are `fitting` then.
  - `own_legends`: up to twelve caps that others stand in for, each with its `legend`, its `cap` and
    the names of the `keyboards` that fit without it.
  - `keyboards`: each with its `name`, its `family`, its `layout`, its `status` (`as-designed`,
    `could-fit`, `wrong-row` or `missing`), and what it `lacks`.

## `fusio preview`

```sh
fusio preview my-keyset -o previews
fusio preview my-keyset -o previews --kit base
fusio preview my-keyset -o previews --compare
```

Draws kits and keyboards as SVG and PNG, see [Previews](pictures.md#previews).

- `--out` (`-o`) is the folder to write to.
- `--kit` draws only that kit.
- `--layout` draws only a keyboard: a placement's name, a layout file or a built-in example.
- `--locale` localizes the physical ISO seats of `--layout` to a built-in locale (`de`, `fr`, `uk`,
  …) or a custom `locales/<name>.json` file (relative paths are looked up from the working folder
  first, then the project folder) when drawing a keyboard preview.
- `--colourway` chooses one or more [colourways](format.md#colourways) (`default` for the base
  palette). Can be given several times.
- `--compare` draws only the `compare_*` comparison pictures, without each colourway's own folder.

`--json`: `name`, and `previews` with `svg`, `png`, `size_mm`, `size_px`, `bytes` and `kits` each.
A keyboard also has `layout`, `placement` and `totals`. With colourways, each individual picture
also has `colourway`, and each comparison picture has `colourways`.

## `fusio export`

```sh
fusio export my-keyset -o build --target layout
```

Writes the meshes, the legend atlas and the manifest, see [The export](export.md).

- `--out` (`-o`) is the folder to write to. If `fusio blender` is at work in it, the export waits for
  that to end.
- `--target` is `kits`, `layout` for the keyboards, or `all`, which is both. Without placements
  `all` is the kits.
- `--underside` makes the caps hollow, with stems and ribs, see [Undersides](profiles.md#undersides).

`--json`: `name`, `folder`, `fingerprint`, `files`, `distinct_caps`, `legend_drawings`, `kit_sheet`,
`placements`.

## `fusio blender build`

```sh
fusio blender build my-keyset
```

Exports the project to `build/` and makes a calibrated `.blend` file there, see
[Renders](pictures.md#renders). Does nothing if that is up to date.

- `--no-colour-check` skips the calibration, which is quicker. `render` still does it.
- `--force` builds even if nothing has changed.
- `--octane` makes the file for [OctaneRender](pictures.md#octanerender) instead of Cycles.
- `--cpu` renders on the processor, not on the graphics card. Not with `--octane`.
- `--underside` makes the caps hollow, to turn them over in Blender. Without it, the next run makes
  them solid again.
- `--script` runs another copy of the renderer's script, to work on it.

`--json`: `written`, `skipped`, `warnings`, and `colour` with

- `mean`, `max` and `worst`: how far the colours are off, and the cap that is furthest off.
- `rig_scale`: how strong the lights are after the calibration.
- `probes`: for every cap that was measured its `cap`, the colours `wanted` and `rendered`, and
  their `delta_e`. A metallic one is measured as plain plastic, and also has it `with_glints`: with
  its sheen and its flakes.

## `fusio blender render`

```sh
fusio blender render my-keyset --camera Overview --placement desk --preset final
```

Takes the pictures that are missing or out of date, into `renders/`. Builds first if it has to.

- `--camera` takes this picture of the kit sheet, `--placement` that keyboard, from all of its
  cameras. Both can be given several times. Without either it is all pictures.
- `--preset` is `preview` or `final`.
- `--octane` renders with [OctaneRender](pictures.md#octanerender) instead of Cycles.
- `--force`, `--cpu`, `--underside` and `--script` are as for `build`.

`--json`: as for `build`.

## `fusio sheet`

```sh
fusio sheet my-keyset --camera Overview
```

Puts rows and sizes on rendered kits, see [Kit sheets](pictures.md#kit-sheets).

- `--camera` makes only this one. It can be given several times.

`--json`: `written`, `kept` for labels that you edited, and `set_aside` for those that were renamed.

## `fusio web`

```sh
fusio web my-keyset
```

Writes WebP and AVIF versions of the final kit sheets, see [For the web](pictures.md#for-the-web).

- `--camera` writes only those of this one. It can be given several times.

Files that are newer than their kit sheet stay as they are.

`--json`: `written`, `skipped`.

## `fusio kit scaffold`

```sh
fusio kit scaffold iso -o my-keyset/kits/iso.json
```

Writes a modular ready-made kit to start from: `base`, `hhkb`, `numpad`, `iso`, `spacebars`,
`40s`, `ergo` or `extensions`. `base` covers ANSI 60/65/75/TKL, Tsangan, WKL, HHKB, F13, split
backspace and split right shift (126 keys); `hhkb` is a standalone 60-key HHKB board; `numpad`
includes the standard 17-key numpad plus 1u `Num 0`, `Num 00` and `Num =` (20 keys). The remaining
five are child kits: `iso` adds physical ISO conversion keys including `1.25u`, `1u` and `1.5u`
`AltGr` (7 keys); `spacebars` adds convex split spacebars (including 2x `3u` and `6u`), a second
`B` and Alice bottom mods (18 keys); `40s` adds row-correct 1u mods, arrows and core 40s/ortho
bars (43 keys); `ergo` adds 1.5u outer columns and vertical plain thumbs (47 keys); and `extensions`
adds non-R1 `F3`–`F10`, Mac `Command`/`Option` and extra accent keys (24 keys). [The example
boards](layouts.md#the-example-boards) shows which kits cover which board.

The keys use the styles `alpha`, `mod` and `accent`, or two of them. Every project of `fusio init`
has all three. List the kit under `kits` in `keyset.json` to use it.

- `--profile` is that of the keyset that the kit is for, `cherry` if left out. It changes the rows of
  [the bottom row](profiles.md#the-bottom-row).
- `--bottom-row` is the `bottom_row` of that keyset, if it has one.
- `--out` (`-o`) is the file to write.

`--json`: `file`, `name`, `preset`, `keys`, `styles`.

## `fusio kit iso`

```sh
fusio kit iso nordeuk --project my-keyset
fusio kit iso fr it es --project my-keyset --id south-eu --name "South Europe"
fusio kit iso de --full -o my-keyset/kits/de-full.json
fusio kit iso --locale-file locales/ro.json --project my-keyset
```

Builds a composable ISO or international language kit from any combination of built-in locales
(`uk`, `de`, `se-fi`, `dk`, `no`, `fr`, `it`, `es`, `pt`, `ch`, `be`, `nl`, `pl`, `cz`, `hu`, `is`,
`tr`, `iso`), multi-region bundles (`iso-addon`, `nordic`, `norde`, `nordeuk`, `euro`), and custom
[`locales/<name>.json`](format.md#localesnamejson) files. Shared keys and sculpt-row alpha swaps
(such as QWERTZ `Y`/`Z` or AZERTY `A`/`Q`/`W`/`Z`/`M`) are deduplicated automatically and packed
cleanly.

- `--project` adds the kit directly into an existing project: inherits its profile, bottom row and
  legend options, deduplicates against existing kits, writes `kits/<id>.json`, and registers it in
  `keyset.json`.
- `--out` (`-o`) writes a standalone kit file instead of editing a project.
- `--locale-file` adds a custom ISO locale JSON file (repeatable and combinable with built-in names;
  with `--project`, relative paths are looked up from the working folder first, then the project
  folder).
- `--id` sets the kit filename stem under `kits/` when using `--project`.
- `--name` sets the kit's display name.
- `--full` builds a full standalone 88-key localized TKL ISO kit instead of a delta add-on kit
  (single locale).
- `--iso-mods` chooses which physical ISO conversion keys to include in add-on mode: `none`,
  `basic` (accent ISO Enter, 1.25u Shift, and 1.25u/1u/1.5u AltGr), or `both` (accent + mod ISO
  Enter, 1.25u Shift, and 1.25u/1u/1.5u AltGr).
- `--no-dedupe` keeps caps already supplied by existing kits in `--project`.
- `--profile` and `--bottom-row` set the cap profile and bottom row when writing a standalone file
  with `--out`.

`--json`: `file`, `id`, `name`, `locales`, `keys`, `duplicates_skipped`, `full`, `iso_mods`,
`styles`, `added_to_keyset`.

## `fusio kit build`

```sh
fusio kit build --board 60-ansi,tkl-ansi -o my-keyset/kits/core.json
fusio kit build --board alice,40-staggered --project my-keyset --id extras --place
fusio kit build --board 60-split-7u --only spacebars --style accent --project my-keyset
fusio kit build --board tkl-iso --locale de,uk --project my-keyset --id iso-de-uk --place
```

Composes a kit covering one or more target keyboard layouts using pointwise supremum multiset math:
shared keys are never over-duplicated across boards while per-board multiplicities (such as 2x `3u`
spacebars or 2x `B`) are preserved, and caps already supplied by an existing project are skipped by
default.

- `--board` selects one or more curated example boards (comma-separated or repeatable; see
  `fusio list examples`).
- `--layout` adds a custom layout JSON file (repeatable).
- `--project` adds the composed kit directly into an existing project: inherits its profile, bottom
  row and legend options, deduplicates against existing kits, writes `kits/<id>.json`, and
  registers it in `keyset.json`.
- `--out` (`-o`) writes a standalone kit file instead of editing a project.
- `--id` sets the kit filename stem under `kits/` when using `--project`.
- `--name` sets the kit's display name.
- `--no-dedupe` keeps caps already supplied by existing kits in `--project`.
- `--only` filters emitted keys to specific categories: `alphas`, `mods`, `spacebars`, or `numpad`
  (comma-separated or repeatable).
- `--locale` applies built-in ISO locales or bundles to physical ISO targets (comma-separated or
  repeatable; ANSI targets stay unlocalized).
- `--locale-file` applies a custom ISO locale JSON file to physical ISO targets (repeatable).
- `--style` forces every emitted cap to use one style instead of automatic style assignment.
- `--place` registers placements for the selected boards in `keyset.json` when using `--project`.
- `--profile` and `--bottom-row` set the cap profile and bottom row when writing a standalone file
  with `--out`.

`--json`: `file`, `id`, `name`, `targets`, `locales`, `categories`, `keys`, `duplicates_skipped`,
`category_counts`, `styles`, `added_to_keyset`, `placements_added`.

## `fusio import kle`

```sh
fusio import kle board.json --as layout -o my-keyset/layouts/board.json --angle 7
```

Converts a keyboard-layout-editor file, see [Importing from KLE](layouts.md#importing-from-kle).

- `--as` makes a `kit` of its caps or a `layout` of its switch positions.
- `--out` (`-o`) is the file to write.
- `--angle` is how far the keyboard leans towards the typist, in degrees. Only for a layout.

`--json`: `as`, `file`, `name` and `notes`, what was guessed or left out. A kit also has `keys`,
`styles` and `keyset`, the colours and styles to add to `keyset.json`. A layout has `seats` and
`typing_angle_deg`.

## `fusio cap mesh`

```sh
fusio cap mesh "cherry R3 2.25u" -o enter.glb --detail 2
```

Writes the mesh of one cap. [Naming a cap](profiles.md#naming-a-cap) explains the text.

- `--out` (`-o`) is the file. Its extension, `.glb`, `.obj` or `.stl`, is the format.
- `--detail` is `1`, enough for whole keyboards, or `2`, for close-ups.
- `--underside` makes it hollow, with stems and ribs, see [Undersides](profiles.md#undersides).

`--json`: `cap`, `file`, `format`, `detail`, `vertices`, `triangles`, `bytes`.

## `fusio cap template`

```sh
fusio cap template "cherry R1 1u" -o my-keyset/novelties/wave.svg
```

Writes an SVG page with the outline of the cap's printed top, to draw a
[novelty](surface.md#novelties) on.

- `--out` (`-o`) is the file to write.

`--json`: `cap`, `file`, `top_size_mm`.

## `fusio cap inspect`

```sh
fusio cap inspect "cherry R3 1u bar"
```

Prints a cap's size, printed top and mesh sizes.

`--json`: `cap`, `shape`, `homing`, `window`, `footprint_mm`, `height_mm`, `bounds_mm`,
`top_rect_mm`, `homing_mark_mm`, `meshes`.

## `fusio list`

```sh
fusio list legends
fusio list icons --json
```

Prints the names that can go into the files: `profiles`, `shapes`, `homings`, `legends`, `icons`,
`novelties`, `scripts`, `finishes`, `processes`, `cameras`, `examples` or `locales`.

`--json`: `registry`, and `items` with `name` and `description` each (`locales` items also include
`kind` and `locales`).

## `fusio schema`

```sh
fusio schema keyset
fusio schema locale
fusio schema --write my-keyset/schema
```

Prints the JSON Schema of `keyset`, `kit`, `layout`, `locale` or `manifest`. Without a name it is
all five in one object. The same files are in `schema/`.

- `--write` writes `<name>.schema.json` into a folder instead.

`--json`: the schema itself, or `written`.

## `fusio info`

Prints the name and version of the program.

`--json`: `name`, `version`.
