# Materials and colour

A keyset names colours, and Fusio knows what a plastic or an ink looks like. In `keyset.json`:

```json keyset.json
{
  "palette": {
    "Brass": {"hex": "#B08D57", "finish": "metallic"}
  },
  "styles": {
    "accent": {"cap": "Brass", "legend": "Slate"},
    "two-inks": {"cap": "Fog", "legend": "Slate", "sub": "Buoy", "process": {"sub": "doubleshot"}}
  }
}
```

![Five caps: solid cream, metallic copper, metallic blue, one with a doubleshot legend and one with a UV printed legend](images/plastics.webp)

## Finishes

`finish` is the plastic of a palette colour.

- `solid` is textured ABS, with a fine grain of round domes. It is what a plain `"#RRGGBB"` gets.
- `metallic` is the same with aluminium flakes in it. Most of them lie flat and make a satin sheen: a
  top runs from bright to dark, pale where it is bright and deep in colour where it is dark, and
  front walls go dark. A few are tilted, and glint. The palette colour is what a level top shows, its
  sheen included.

The melt leaves marks in metallic plastic, and no two caps have the same:

- hairlines from a doubleshot legend to the front and down the wall, where the melt that parted round
  it met again,
- swirls on the top, most of them round those lines,
- an arc on either side of the front wall's foot, also on a blank cap,
- faint folds, mostly on the side walls.

Fusio works out where the lines and arcs of each cap run. They are the same in every render, and
cannot be turned off.

Real caps of the two [profiles](profiles.md#profiles) do not have the same surface, and Fusio's do not
either:

| Profile | Top | Walls | Doubleshot legends |
| --- | --- | --- | --- |
| `cherry` | a grain that you can see and feel | satin, with half of the grain | flush |
| `sa` | glossier, with a finer and shallower grain, so a lamp is a soft round glow in each dish | nearly smooth, so they mirror the caps beside them | with a fine joint round them, which catches the light |

Light also travels a little way inside the plastic, further the lighter its colour. So a red legend
looks smoother than the dark cap round it, though both have the same grain.

The grain shimmers in a small, hard light such as the sun. Fusio takes its pictures in wide, soft
light, where it hardly shows: at most as fine glints along a cap's edges.

## Inks

A cap has up to three inks: `legend`, `sub` and `sub2`.

![A cap with a dark Q, an orange @ and a purple arrow](images/inks.webp)

`process` in a style is how an ink gets on the cap.

- `doubleshot` is moulded from plastic of its own, so it is level with the cap, textured like it, and
  can be metallic.
- `uv-print` is a thin matte film on the surface. It is always solid, even in a metallic colour.

Without a `process`, the legend is doubleshot, and so is a sublegend of the same colour. A sublegend
of another colour is uv-print. A novelty's inks go by the same rule and by its style's `process`.

## Inside a cap

In an export with [undersides](profiles.md#undersides), the inside of a cap shows how it was moulded.
Here each cap of the front row is the one behind it, turned over:

![Four caps and their undersides. The doubleshot one is lined in its legend's orange, with stripes. The one with two colours is lined half in each. The UV printed one and the blank one have one plastic throughout](images/inside.webp)

- A `doubleshot` legend is the outside of a piece of plastic that lines the cap. The walls inside are
  in its colour, and the roof is striped in that and the cap's. Rim, stems and ribs are the cap's
  plastic.
- With doubleshot inks of two colours, or three, the lining is split between them, from the back to
  the front as they lie on the top.
- Without a doubleshot ink there is the cap's plastic alone: a UV printed legend, a blank cap, a
  relegendable one. What counts is what the legend prints, so a style with inks that a cap does not
  use changes nothing on it.

## Clear parts

An indicator window's insert and a relegendable cap's lid are clear acrylic. They have no colour to
choose.

## Colour

A colour in the palette is sRGB, and what a photograph of the cap's top should measure under white
light. The library's `colour` module has the conversions to linear light and to CIE Lab (D65), and
the CIEDE2000 difference, of which about 1 is the least that people see side by side. The manifest
has every colour both as hex and in linear light.

## What each output shows

| | Colours | Legends | Metallic | Surface |
| --- | --- | --- | --- | --- |
| `fusio preview` | exact in the middle of a top | yes | a stronger shine | shaded walls and dish |
| `layout_<placement>.glb` | the caps' | no | metallic, glossier | one roughness |
| `caps.glb`, `fusio cap mesh` | light grey | no | no | one roughness |
| `fusio blender` | measured and corrected | yes | sheen, flakes, flow lines | grain, light in the plastic, ink edges, clear plastic |

A `.glb` has no legends because glTF has no material that mixes three inks by a mask. A clear part
is a quarter opaque there, not refracting, so that every viewer shows it.

The numbers behind the real materials, such as grain size, roughness and refractive index, are in
physical units under `materials` in the manifest, for the keyset's profile, so any renderer can use
them. What each means is
in `fusio schema manifest`. The Blender scripts build their shaders from them. Then they compare the
rendered colours with the palette at the manifest's `probes`, correct their lights and write the
differences to `build/colour-report.txt` (Cycles) or `build/colour-report-octane.txt`
(OctaneRender). [Pictures](pictures.md#renders) says how to run them.
