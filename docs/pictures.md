# Pictures

| Command | You get | Needs | Takes |
| --- | --- | --- | --- |
| [`fusio preview`](#previews) | flat drawings of kits and keyboards | nothing | less than a second |
| [`fusio blender render`](#renders) | rendered pictures with true colours | Blender | seconds to minutes |
| [`fusio sheet`](#kit-sheets) | renders of kits with rows and sizes on them | renders | seconds |
| [`fusio web`](#for-the-web) | small files of finished kit sheets | kit sheets | seconds |

## Previews

```sh
fusio preview my-keyset -o my-keyset/previews
```

![The keyboard of the demo keyset as a preview](images/preview-keyboard.webp)

Each picture is an SVG and a PNG. The SVG is 1:1 in millimetres, the PNG has about 10 pixels to the
millimetre.

| File | Shows |
| --- | --- |
| `kit_<kit>` | one kit |
| `kits` | all kits as they lie on the kit sheet, if there are several |
| `layout_<placement>` | a keyboard that wears its caps |

- `--kit base` draws only that kit.
- `--layout` draws only a keyboard: a placement's name, a layout file or a built-in example. If no
  placement is on it, it takes caps from all kits.
- When `keyset.json` defines [`colourways`](format.md#colourways), each colourway goes into its own
  subfolder (`default/`, `night/`, …) and a `compare_<subject>` picture puts all selected
  colourways together in a grid. `--colourway` (repeatable) chooses which colourways to draw or
  compare, and `--compare` writes only the comparison pictures. A name that is too long for its
  tile, or has characters that Fusio's fonts lack, has the tile's number in front.
- On a keyboard, a seat without a cap is a dashed outline with what it needs. A small amber dot
  marks a cap that is sculpted for another row.

A preview has the right colours, legends and sizes, but it is a drawing. Grain, metallic flakes and
clear plastic only show in a render. [Materials](materials.md#what-each-output-shows) compares them.

## Renders

![The same keyboard, rendered with Blender](images/keyboard.webp)

You need [Blender](https://www.blender.org/download/) 5.3 or newer as `blender` on the `PATH`. You
never have to open it.

```sh
fusio blender render my-keyset
fusio blender render my-keyset --camera Overview --preset final
```

`render` exports the project to `build/`, makes a `.blend` file there, and takes a picture for each
[camera](format.md#cameras) of the kit sheet and for each [placement](layouts.md#placements).
`--camera` and `--placement` take only those that you name. A keyboard is seen from the right, unless
its placement has [another `camera`, or several](layouts.md#placements).

| `--preset` | Size | Depth | Samples | For |
| --- | --- | --- | --- | --- |
| `preview`, if left out | half | 8 bits | 256 | a look |
| `final` | full, the `size` in `keyset.json` | 16 bits | 1024 | publishing |

For a sense of the time: with a GeForce RTX 3080, the demo keyset's `.blend` file took 30 seconds
and its 11 preview pictures 3 to 10 seconds each.

### What is up to date stays

Blender only starts for what has changed. A picture is taken again if it is missing or was edited,
or if what it shows, the script or the Blender executable is different. Fusio keeps track of that in
`.fusio.json` in `build/` and `renders/`. You can stop a run at any time and lose no finished
picture.

`--force` makes everything again. You need it if your `blender` is a launcher that stays the same
when Blender itself is updated.

### Colours

The build compares the rendered caps with your palette and corrects the lights, so that a cap
measures the colour that you wrote down. `build/colour-report.txt` lists the differences. If they
are larger than they should be, the command warns with `colours-off`.

### The graphics card

Blender renders on the graphics card if it knows one: NVIDIA (OptiX or CUDA), AMD (HIP), Intel
(oneAPI) or Apple (Metal). If the card runs out of memory, the picture is finished on the processor,
and the command warns with `gpu-failed`. `--cpu` does not use the card at all. That is slower.

### Working in Blender

`build/<slug>.blend` has the kits and keyboards with materials, lights and cameras, ready to render.
`fusio blender build my-keyset` makes it without taking pictures. Save your changes under another
name, because the next build writes over the file.

To turn caps over, add `--underside`: they then have their [undersides](profiles.md#undersides).

### OctaneRender

If you have [OctaneRender](https://home.otoy.com/render/octane-render/) for Blender, it can take the
pictures instead of Cycles:

```sh
fusio blender render my-keyset --octane
```

You need Blender 5.0 or newer, with the OctaneRender add-on turned on in the preferences and the
preferences saved. Start OctaneServer first. It needs a graphics card, so there is no `--cpu`.

The pictures have the same names, so they take the place of those from Cycles, and `fusio sheet` and
`fusio web` work with them. Without `--octane`, the next `render` takes them with Cycles again.

`fusio blender build my-keyset --octane` only makes the file, `build/<slug>-octane.blend`. It is
beside the one for Cycles, and neither makes the other out of date. In it,

- each camera of the kit sheet and each keyboard has a scene, ready to render,
- each style has a material, `Style_<style>`. Its nodes with a name, such as `Cap colour`, `Top
  roughness` and `Grain strength`, are there to be changed.

Save your changes under another name in the same folder. The legends are a picture beside the file,
`<slug>-octane-legends.png`: if you move the file, take that along. How true the colours are is in
`build/colour-report-octane.txt`.

[The Blender scripts](blender.md) is about the scripts themselves. For another
renderer, start from [the export](export.md).

## Kit sheets

```sh
fusio sheet my-keyset
```

![The demo's kit sheet with rows and sizes](images/kit-sheet.webp)

This puts the row of each line of caps and the size of each wider cap over the renders of the kits,
for the final ones as well as for previews. The labels are in `renders/overlay_<camera>.svg`, and
you can edit that file: the next `fusio sheet` uses your version. If the project was built again
since, it is renamed to `overlay_<camera>.edited.svg`, and a new one is written.

## For the web

```sh
fusio web my-keyset
```

This writes a WebP and an AVIF of each final kit sheet to `renders/web/`. The WebP is lossless. AVIF
needs the program `avifenc` from [libavif](https://github.com/AOMediaCodec/libavif), which the
development environment has. Without it the WebP is still written, and the command fails with exit
code 1.

## Files in `renders/`

`<slug>` is the keyset's name in lower case with hyphens.

| File | Written by |
| --- | --- |
| `<slug>_<camera>_<preset>.png` | `fusio blender render` |
| `<slug>_<camera>_shadow_<preset>.png` | `fusio blender render` |
| `<slug>_layout_<placement>_<preset>.png` | `fusio blender render` |
| `<slug>_layout_<placement>_<camera>_<preset>.png`, if the placement has several cameras | `fusio blender render` |
| `overlay_<camera>.svg`, `overlay_<camera>.png` | `fusio sheet` |
| `<slug>_<camera>_kit.png`, or `_kit_preview.png` from a preview | `fusio sheet` |
| `web/<slug>_<camera>.webp`, `web/<slug>_<camera>.avif` | `fusio web` |

A `_shadow` picture has nothing but the shadows of the caps, in black on a transparent ground. The
picture of the kits has none, and neither has a kit sheet: lay the shadows over it if you want them.

`fusio sheet` and `fusio web` work with the pictures of any renderer that keeps to these names and
to the manifest's cameras.
