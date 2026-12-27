# The Blender scripts

`backends/blender/` has two scripts that turn an export of Fusio into colour-true renders, sharing
`fusio_common.py`. Both run headless inside Blender and know nothing of Fusio but the files that
`fusio export` writes. Blender is optional: nothing else in Fusio needs it.

- `fusio_cycles.py` renders with Cycles inside Blender 5.3 or newer, writing `<slug>.blend` and
  `colour-report.txt`.
- `fusio_octane.py` builds `<slug>-octane.blend` (one scene per kit-sheet camera, sharing kit
  collections, plus one scene per keyboard placement) and `colour-report-octane.txt`, and renders
  with OctaneRender inside Blender 5.0 or newer with the OctaneRender addon enabled and
  `OctaneServer` running. The legends are in `<slug>-octane-legends.png`. If you move the `.blend`
  file, take that picture along: packed into the file, it would take Octane gigabytes of memory.

## With `fusio`

`fusio blender build` and `fusio blender render` run `fusio_cycles.py`, and with `--octane`
`fusio_octane.py`. Both are part of the `fusio` program. [Pictures](pictures.md#renders) explains the
commands.

Cycles runs without your own settings of Blender, so that it renders the same everywhere. Octane runs
with them, because its add-on is turned on there.

## By hand

Run these commands, and those further down, in the root of the repository.

With Cycles:

```sh
fusio export <project> -o out
blender -b --factory-startup --python-exit-code 1 -P backends/blender/fusio_cycles.py -- build out
blender -b --factory-startup --python-exit-code 1 -P backends/blender/fusio_cycles.py -- render out/<slug>.blend -o pictures
```

With OctaneRender (omit `--factory-startup` so Blender loads the OctaneRender addon, and have
`OctaneServer` running):

```sh
fusio export <project> -o out
blender -b --python-exit-code 1 -P backends/blender/fusio_octane.py -- build out
blender -b --python-exit-code 1 -P backends/blender/fusio_octane.py -- render out/<slug>-octane.blend -o pictures
```

Both scripts write the same PNG file names, so `fusio sheet` and `fusio web` work with either.

To turn caps over in Blender, add `--underside` to `fusio export`. The scripts need no option for
it: they find the plastics [inside the caps](export.md#the-inside-of-caps) in the export.

The top of each script documents its options and the lines that it prints for other programs. What
they read is described in [The export](export.md). Both refuse an export or a `.blend` file whose
paths or names lead to another folder, as either may come from somebody else.

To work on a script, have Fusio run your copy:

```sh
fusio blender build <project> --script backends/blender/fusio_cycles.py
fusio blender build <project> --octane --script backends/blender/fusio_octane.py
```

## Upgrading Blender

New versions rename node sockets, and change what lights and settings do. Run this with the new one
first. It takes a few seconds, needs no project, and says in plain words what is broken:

```sh
blender -b --factory-startup --python-exit-code 1 -P backends/blender/check_blender.py
```

For OctaneRender, with `OctaneServer` running:

```sh
blender -b --python-exit-code 1 -P backends/blender/check_octane.py
```

If it ends with `ok`, build a project of yours and see what `fusio blender build` says about its
colours: a mean difference of up to 0.6 and a largest one of up to 1.0 are fine. If a script
now needs a newer Blender than before, change `OLDEST_BLENDER` in it. A test in
`crates/fusio-core/src/blender/renderer.rs` then tells you to change it there as well.
