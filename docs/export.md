# The export

`fusio export` turns a project into files that any 3D program or renderer can use without knowing
Fusio. The [Blender backend](blender.md) starts from the same files.

```sh
fusio export my-keyset -o build
```

| File | What it is |
| --- | --- |
| `manifest.json` | colours, materials, where every cap stands, cameras, placements |
| `legends.png` | the [legend atlas](#the-legend-atlas) |
| `caps.glb` | the mesh of each different cap, named like `cherry R3 1u bar`. Hollow with `--underside` |
| `case_<placement>.glb` | the keyboard's [case](layouts.md#cases), if it has one |
| `layout_<placement>.glb` | the keyboard as it stands, to look at: no renderer needs it |

If you only want a keyboard to turn around in a 3D viewer, `layout_<placement>.glb` is all you need.
It has the right colours but no legends, because glTF has no material that mixes three inks by a
mask.

As long as the project and the version of Fusio stay the same, so does every byte.

## The manifest

`fusio schema manifest` describes every field. These are the parts:

| Field | What it has |
| --- | --- |
| `tool`, `fingerprint` | what wrote it, and a hash that changes when an input of the export does |
| `name`, `slug` | the keyset's name, and the same as file names carry it |
| `palette`, `backdrop`, `styles` | every colour of the `default` [colourway](format.md#colourways) as hex and as linear light, with its plastic |
| `materials` | the surfaces of the plastics and inks, in physical units |
| `atlas` | the size and scale of `legends.png` |
| `meshes` | where the mesh of each different cap is, and what its materials stand for |
| `kit_sheet` | the caps of all kits, the cameras over them, and points to measure colours at |
| `placements` | for each keyboard its caps, its case and a camera, or `cameras` if it has several |

A cap looks like this:

```json
{
  "name": "base.Esc",
  "kit": "base",
  "mesh": "cherry R1 1u",
  "style": "accent",
  "legend": "Esc",
  "row": "R1",
  "legend_uv": {"cap": [0.057, 0.459, 0.543, 0.652], "atlas": [0.869, 0.064, 0.924, 0.095]},
  "matrix": [[1, 0, 0, 9.525], [0, 1, 0, -9.525], [0, 0, 1, 0], [0, 0, 0, 1]],
  "unit_rect": [0, 0, 1, 1]
}
```

## Building a scene

1. Read `manifest.json` and stop if its `schema_version` is not 1.
2. For each cap, take the mesh `meshes[cap.mesh]`: the node `node` of the file `file`.
3. Bring it to millimetres with z up, then apply the cap's `matrix`. Matrices are lists of rows. A
   `.glb` is in metres with y up, and most importers turn it upright but do not scale it: that takes
   a factor of 1000. [Frames and units](architecture.md#frames-and-units) has all of them.
4. Colour it. `material_slots` says what each material of the mesh is: `keycap` is the plastic,
   whose colour is `styles[cap.style].cap`, and `clear` is a window's insert or a lid.
   A metallic cap also has `flow_marks`: where the [lines and arcs](materials.md#finishes) of the melt
   run on it, in millimetres in the mesh's frame. `materials.metallic_abs.flow_lines` says what they
   look like.
5. Print the legend from the atlas, as below. The inks are the cap's own `inks` if it has any, which
   novelties do, and else those of its style. Lay `legend` on the plastic first, then `sub`, then
   `sub2`.
6. Set up the camera. One of `kit_sheet` is orthographic, looks straight down and shows the
   rectangle from `lo_mm` to `hi_mm`. One of a placement is a perspective camera with a `matrix`, a
   lens and a sensor width, and looks along its own -z. `size_px` is the size of the final picture.
   If the placement has `cameras`, take a picture from each; `camera` is then the first of them.
7. To check the colours, render the kit sheet and compare it with `kit_sheet.probes`: each is a
   point on a cap and the colour that a calibrated render shows there. A slope is lit differently, so
   a cap whose legends leave only steep places has none, as long as another one shows its plastic.

If you name the pictures like [those of Fusio](pictures.md#files-in-renders) and keep the manifest
in the project's `build/`, `fusio sheet` and `fusio web` work with them.

## The inside of caps

With `--underside` the caps have an [underside](profiles.md#undersides), and `legends.png` also has
the plastics that [show inside](materials.md#inside-a-cap). A cap whose inside is not the cap's
plastic alone has an `underside_uv`, which works like `legend_uv`:

- The inks are the same, and each channel covers what is of that ink's plastic.
- `cap` is in the same UVs of the mesh, but beyond the printed top: all UVs inside a cap have a u of
  2 or more, and all others one of less than 1.5. So take `underside_uv` where u is over 1.5 and
  `legend_uv` elsewhere, and do the rest as for legends.

Several caps share one rectangle, as the UVs inside are shares of the roof. A u of 2 to 3 is the
roof, seen from above like the printed top. From 3.5 on it is the walls: 3.5 is where the lining
begins, and every further 0.1 is a millimetre up.

## The legend atlas

![A corner of an atlas: letters in red and hiragana in green on black](images/atlas.webp)

`legends.png` has every different legend once.

| Channel | Ink |
| --- | --- |
| red | `legend` |
| green | `sub` |
| blue | `sub2` |

A channel's value is how much of the pixel the ink covers, from 0 to 255. It is no colour and has no
gamma, so load it as data (in Blender: Non-Color). There are 40 pixels to the millimetre.

The `legend_uv` of a cap is one rectangle twice: `cap` on the printed top, in the mesh's UVs, and
`atlas` in the image, both as left, bottom, right and top with v up. A point of the cap inside `cap`
prints what is at the same place inside `atlas`. Outside it, nothing prints. A blank cap has no
`legend_uv`.

Set the image to repeat, and take no mipmap below a quarter of its size: legends are far enough
apart for that.

## Materials

`materials` has the grain, roughness, refractive index, sheen and flakes of the real plastics of the
keyset's profile in physical units, and how far light travels inside them, so that a renderer can
build its own shaders. [Materials](materials.md) says what they look like, and the scripts in
`backends/blender/` are complete examples. A camera's `grain_filter` says how to render each size of
the grain's domes when a pixel is larger than they are.
