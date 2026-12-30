# Architecture

Fusio turns a keyset project into pictures, checks and meshes. `fusio-core` does all of the work,
and `fusio`, in `crates/fusio-cli/`, is the program, which parses arguments and prints results.
`fusio-ui` is a window on a project, the program `fusio-studio`, on top of an engine without one in
`crates/fusio-studio/`. Only the window needs the libraries of a desktop, so `cargo` builds it when it
is named. Rendering with Cycles
(`fusio_cycles.py`) or OctaneRender (`fusio_octane.py`) is in `backends/blender/`, sharing
`fusio_common.py` and knowing only the exported files.

```text
keyset.json  --kit-->  Keyset  --preview-->  SVG and PNG of kits and keyboards
kits, layouts,            |
icons, novelties          +--layout-->  caps on seats, coverage
                          |
                          +--manifest-->  manifest.json, legends.png, *.glb
                                             |
                                 a renderer, such as backends/blender
                                             |
                                    renders  --preview-->  kit sheets, WebP, AVIF
```

## Modules of `fusio-core`

| Module | What it does |
| --- | --- |
| `schema` | the JSON files as Rust types, and their JSON Schemas |
| `registry` | closed sets of names (rows, shapes, icons) that are enums in Rust, JSON and the command line |
| `error` | `Diagnostic`: file, path, code and message of a problem, and lists of them |
| `kit` | loads a project (`Keyset::load`) and finds all problems, ready-made kits, KLE import, and what every import has to find out |
| `qmk` | QMK's repository: fetching and reading its archive, its boards, their legends, all that as a layout, and all boards for a survey |
| `profile` | a cap's name (`CapSpec`), the profiles' design numbers, and the rules that make a cap and its underside from them |
| `mesh` | cap meshes, booleans for caps of several parts, `.glb`, `.obj` and `.stl` |
| `surface` | fonts, icons, legends, novelties, and the legend atlas |
| `material`, `colour` | what plastics and inks look like, and colour maths |
| `layout` | seats, which cap each takes, coverage of one keyboard or of many, how a keyboard stands, the body round its keys, the example boards |
| `manifest` | [the export](export.md) |
| `preview` | 2D previews, kit sheet labels, finished kit sheets, WebP and AVIF |
| `blender` | runs a renderer's script in Blender for what is out of date, and keeps track of that |
| `process` | starting other programs without a window of their own |
| `files` | writing files whole or not at all |

[The Rust library](library.md) has examples, and `cargo doc --open` the rest. Good places to start
are `kit::keyset::Keyset`, `profile::spec::CapSpec` and `manifest::Export`.

## Libraries it stands on

| For | Crates |
| --- | --- |
| the command line and JSON | `clap`, `serde`, `serde_json`, `schemars` |
| geometry, on all processor cores | `glam`, `kurbo`, `manifold3d`, `rayon` |
| fonts | `skrifa` |
| SVG and drawing | `resvg` with `usvg` and `tiny-skia`, `roxmltree` |
| images | `png`, `image-webp` |
| fingerprints | `sha2` |
| QMK's archive | `flate2`, `tar` |

The writers for `.glb`, `.obj` and `.stl` are Fusio's own. `avifenc`, curl and Blender are separate
programs that it runs if they are there.

## Frames and units

| Where | Unit | Axes | Origin |
| --- | --- | --- | --- |
| kit and layout files | 1u = 19.05 mm | x right, y to the typist, angles clockwise | the file's own |
| legends, icons, novelties | mm | x right, y to the typist | back left of the printed top, or of the SVG page |
| cap mesh | mm | x right, y back, z up | the middle of the foot, which is at z = 0 |
| a mesh's UVs | 0 to 1 over the printed top, from 2 on [inside](export.md#the-inside-of-caps) | u right, v back | front left |
| plate of a keyboard | mm | as a cap mesh, z square to the plate | the layout's, on top of the plate |
| kit sheet and desk | mm | as a cap mesh | the surface is at z = 0 |
| `.glb` files | m | y up, z to the typist, as glTF wants | the same |

The matrices of the manifest are lists of rows and take a cap mesh, in millimetres with z up, to
where it stands. An importer that brings a `.glb` to z up has already undone the last row of the
table but for the scale from metres.

## Rules that hold everywhere

[Design decisions](decisions.md) has the reasons.

- **All problems at once.** Reading goes on after a problem and collects `Diagnostic`s.
- **The same input gives the same bytes**, on any number of processor cores. The manifest's
  `fingerprint` is a hash of the Fusio version, the target, `--underside` and the files that are used.
- **`f64` inside**, `f32` only in mesh files.
- **No system fonts.**
- **No network**, but for one file: `fusio import qmk` and `fusio coverage --qmk` have curl fetch
  QMK's repository, the first time and with `--refresh`, and Fusio Studio does when somebody asks for
  it. Everything else, also a second import, works without one.

## Adding things

[Working on Fusio](CONTRIBUTING.md) has the setup and the checks. Closed sets are defined with
`registry!`. A new entry appears by itself in the JSON Schemas, in `fusio list` and in error
messages, and the compiler points at the places that have to handle it. Afterwards run `fusio schema
--write schema`: a test compares the committed schemas with the code.

- **A profile:** a variant of `ProfileId` in `profile/mod.rs`, a file with its design numbers like
  `profile/cherry.rs` or, for spherical tops, `profile/sa.rs`, and its arm in `ProfileId::profile` in
  `profile/rules.rs`. The numbers say what kind of dish it has, which rows, how the walls bulge, which
  row is in front of the lower letters, the usual homing, and whether legends are in the corner or in
  the middle. Both styles of legends have the sizes of the tops they were made for, so look at them on
  the new ones. What its caps are made of is an arm in `KeycapMaterials::of` in `material.rs`. The tests go through all profiles by themselves and want golden values for the new
  one. The KLE importer reads the profile's name, and has others for it in `kit/kle.rs`.
- **A finish:** a variant of `Finish` and its numbers in `material.rs`, how it looks in 2D in
  `preview/render2d/light.rs` and in a `.glb` in `mesh/export/gltf.rs`, and its shaders in
  `backends/blender/fusio_cycles.py` and `backends/blender/fusio_octane.py`.
- **An icon:** a variant of `BuiltinIcon` and its drawing in `surface/icons/mod.rs`, and a line in
  `tests/golden/icons_ink.tsv`. For a modifier to print it, name it in
  `surface/legends/standard/words.rs`.
- **A standard legend:** the module of its kind in `surface/legends/standard/`, its description in
  `names.rs` there, and lines in `tests/golden/legends_standard.tsv`.
- **A ready-made kit:** a variant of `KitPreset` in `kit/templates.rs`.
- **An example board:** a variant of `ExampleBoard` in `layout/mod.rs`, its rows in
  `layout/boards.rs`, and a line in `tests/layout_boards.rs` with starter kits that cover it. It gets
  its case by itself. Only standard layouts go into the repository, written from their measures. In
  [the documents](layouts.md#the-example-boards) it has a row with a picture, which `node
  docs/images/make.mjs boards` draws.
