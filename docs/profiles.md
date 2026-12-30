# Profiles, caps and meshes

## Naming a cap

A cap is a profile, a row, a size, and maybe a shape, a homing mark and a window. As text, which is
what `fusio cap` takes and what meshes are named after:

```text
<profile> <row> <width>[x<height>]u [shape] [homing] [window]
```

```sh
fusio cap inspect "cherry R3 1u bar"
fusio cap mesh "cherry R4 7u convex" -o space.glb
fusio cap mesh "cherry R1 1.75u window" -o caps-lock.stl --detail 2
```

Text may be in any case, and its options in any order. In a kit the same things are fields of a
key: `row`, `w`, `h`, `shape`, `homing` and `window`.

## Profiles

| Profile | Caps | Tops | Standard legends |
| --- | --- | --- | --- |
| `cherry` | low, with straight walls | scooped from side to side | [at the back left](surface.md#where-standard-legends-are) |
| `sa` | tall, with walls that bulge | hollow like a sphere | [in the middle](surface.md#where-standard-legends-are) |

A keyset has one, the `profile` in `keyset.json`, for all of its kits. A kit that names another is the
error `mixed-profiles`. `fusio init --profile sa` starts a keyset of SA caps.

## Rows

The rows of a profile differ in height and tilt. Those of `cherry` from the left, with the typist at
the right:

![The outlines of the Cherry profile rows R0 to R5 with their heights](images/rows.webp)

| Row | Keys | Highest point of a 1u cap |
| --- | --- | --- |
| `R0` | extra tall, behind R1 | 12.99 mm |
| `R1` | function and number rows | 9.80 mm |
| `R2` | Q row | 7.87 mm |
| `R3` | home row | 7.32 mm |
| `R4` | bottom letters and modifiers | 8.59 mm |
| `R5` | extra tall, in front of R4 | 10.35 mm |

`sa` has four rows. `R0` and `R5` are the error `row-not-in-profile`:

![The outlines of the SA profile rows R1 to R4 with their heights](images/rows-sa.webp)

| Row | Keys | Highest point of a 1u cap |
| --- | --- | --- |
| `R1` | function and number rows | 16.48 mm |
| `R2` | Q row | 13.79 mm |
| `R3` | home row, bottom row and spacebar | 12.54 mm |
| `R4` | lower letters and Shift | 13.79 mm |

These are the usual rows. A key of a kit can have any row of its profile, wherever it is, so a kit with
all caps in `R3` is fine, and pictures show it. [Coverage](layouts.md#coverage) lists the caps that are
sculpted for another row than their seat, and does not count them.

### The bottom row

The keys in front of the lower letters are usually `R4` in the Cherry profile and `R3` in SA. Some
makers have an `R4` there on SA caps too. If your keyset does, say so in `keyset.json`:

```json
{"profile": "sa", "bottom_row": "R4"}
```

`bottom_row` can be any row that the profile has. It says which caps the seats there want, whichever
row a [layout](layouts.md) gives them, so a layout is good for all keysets. The caps are those of your
kits: `fusio init` and `fusio kit scaffold` write them with this row if you add `--bottom-row R4`.

## Shapes

| `shape` | Sizes | Rows | Homing | Window |
| --- | --- | --- | --- | --- |
| `plain` | 0.75u to 10u wide, 1u to 3u high | all | `bar`, `nub`, `scoop` | yes |
| `convex` (spacebar) | 0.75u to 10u wide, 1u high | all | `bar`, `nub` | yes |
| `stepped` (Caps Lock) | 1.25u to 10u wide, 1u high | all | none | yes |
| `iso` (ISO Enter) | 1.5x2u | R3 | none | no |
| `big-enter` | 2.25x2u | R2 | none | no |
| `releg` (relegendable) | 1u to 10u wide, 1u to 3u high | all | none | no |

![Ten caps with their names on them: plain, convex, stepped, relegendable, ISO Enter and Big Enter, then a bar, a nub, a scoop and a window](images/shapes.webp)

What the table does not have is an error. Without a `shape` a key is `plain`, or `convex` if its
legend is `Space`. Without a `homing`, F, J and the numpad's 5 have the usual one of the profile: a
bar on Cherry profile caps, and a scoop, the deep dish, on SA caps. F and J also have a scoop if the
kit prints a [script](surface.md#options-of-a-kit). `"homing": "none"` leaves it out.

In `kits/base.json`:

```json kits/base.json
{
  "keys": [
    {"x": 4, "y": 0, "w": 1.75, "row": "R3", "style": "mod", "legend": "Caps Lock", "shape": "stepped"},
    {"x": 5.75, "y": 0, "row": "R3", "style": "alpha", "legend": "F", "homing": "none"},
    {"x": 6.75, "y": 0, "row": "R3", "style": "alpha", "legend": "J", "homing": "nub"},
    {"x": 4, "y": 1, "w": 1.75, "row": "R3", "style": "mod", "legend": "Caps Lock", "window": true},
    {"x": 5.75, "y": 1, "w": 1.5, "h": 2, "row": "R3", "style": "mod", "legend": "Enter", "shape": "iso"}
  ]
}
```

A key's row is that of the cap, not of its place: an ISO Enter spans two rows and is an R3.

## Sizes

One unit (1u) is 19.05 mm from key to key. A cap's foot is a little smaller than its place: a 1u cap
is 18.10 mm wide in the Cherry profile and 18.42 mm in SA. The printed top is smaller still, and
`fusio cap inspect` has its size: it is the area that [legends and novelties](surface.md) are placed
on. The top of an SA cap that leans is up to a millimetre wider at its low end than in the middle, and
as much narrower at its high end.

## Meshes

A cap is modelled as its outer surface over a flat underside. That is all that pictures of keyboards
need, and the meshes are not for making caps that fit a switch. To turn a cap over, ask for its
[underside](#undersides).

- Every solid is closed, with exact normals on the curved surface.
- A window's insert and a relegendable cap's lid are clear solids of their own that do not touch the
  cap.
- `--detail 1`, the default and what exports use, is enough for pictures of whole keyboards.
  `--detail 2` has about four times the faces, for close-ups and for formats without normals.
- UVs run over the printed top, from (0, 0) at the front left to (1, 1) at the back right.
- Caps are quads, but for the flat underside and a few triangles in the two big Enters. Those with a
  bar, a nub, a step, a window or a lid are triangles. Only `.obj` files keep quads.

| File | Unit | Up | Holds |
| --- | --- | --- | --- |
| `.glb` | metre | y | triangles, normals, UVs, preview materials |
| `.obj` | millimetre | z | quads and triangles, normals, UVs, material names |
| `.stl` | millimetre | z | triangles only. A clear part is a second solid in the same file |

A `.glb` cap has materials for looking at and no legend. See [materials](materials.md) for what they
show.

## Undersides

```sh
fusio cap mesh "cherry R4 2.25u" -o shift.obj --underside
```

With `--underside` a cap is hollow, with walls and a roof 1.5 mm thick, a stem, and ribs. It is for
animations and scenes in which caps turn over. `fusio export` and `fusio blender build` have the
option too.

![Five caps turned over: a 1u cap with one stem, a Shift with three in a row, an ISO Enter with three from front to back, a stepped Caps Lock whose stem is off the middle, and a cap with a window in its wall](images/undersides.webp)

- Caps from 2u have two more stems, for a stabiliser: 11.9 mm from the middle up to 2.75u, and from
  3u half a unit in from the ends. An ISO or Big-Ass Enter and a cap 2u high have them from front to
  back.
- The stem of an Enter is under what its two rows have in common. A stepped cap has the stems of its
  raised part, which is half a unit shorter, so there are three from 2.5u.
- The outside is the same as without the option, face by face. Caps that are quads stay quads, and
  have a little less than twice as many.
- Stems and ribs are closed solids that reach into the cap. They are not fused to it.

In an export, the legends' plastics [show inside](materials.md#inside-a-cap). `fusio cap mesh` writes
a cap without a legend, so its inside is one plastic.
