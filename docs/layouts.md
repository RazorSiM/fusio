# Keyboards

A layout is the seats of a keyboard's switches. Caps from the kits go on them, to see whether the
kits cover the keyboard and what it looks like. Fusio has sixty-four [example boards](#the-example-boards)
of common shapes, such as `example:tkl-ansi`. Any other keyboard is a file, which Fusio can write if
[KLE](#importing-from-kle) has a drawing of it.

## A layout file

`layouts/pad.json`:

```json layouts/pad.json
{
  "schema_version": 1,
  "name": "Pad",
  "typing_angle_deg": 4,
  "seats": [
    {"x": 0, "y": 0, "row": "R1", "accepted_legends": ["Esc"]},
    {"x": 1, "y": 0, "row": "R1", "accepted_legends": ["1"]},
    {"x": 0, "y": 1, "w": 1.5, "row": "R2", "accepted_legends": ["Tab", "Ctrl"]},
    {"x": 1.5, "y": 1, "row": "R2", "accepted_legends": ["Q"]},
    {"id": "thumb", "x": 0.5, "y": 2.25, "w": 2, "row": "R4", "accepted_legends": ["Space"],
     "rotation_deg": 10, "rx": 1.5, "ry": 2.75}
  ]
}
```

![Five caps on a small keyboard, the last one turned by ten degrees](images/pad.webp)

`typing_angle_deg` is how far the keyboard leans towards the typist, from -45 to 45, and 6 if left
out. `case` says whether it has a [case](#cases), and in which colour. A seat is one switch:

| Field | What it is | If left out |
| --- | --- | --- |
| `x`, `y` | its left and back edge in units, from any origin | required |
| `row` | the [row](profiles.md#rows) of the cap that belongs there. In [the bottom row](profiles.md#the-bottom-row), that of the keyset counts instead | required |
| `accepted_legends` | first the legend that the keyboard has there, then others that [could fit](#which-legends-could-fit) and that pictures can show | required |
| `w`, `h` | the size of its cap in units | 1 |
| `shape` | the [shape](profiles.md#shapes) of its cap | `convex` for a Space, else `plain` |
| `homing` | the homing it prefers, if there is a choice | none |
| `rotation_deg` | how far it is turned clockwise about the point (`rx`, `ry`) | 0 |
| `rx`, `ry` | that point | 0 |
| `id` | its name in reports | its first legend |

There are no SA caps for a seat in `R0`, or in `R5` outside the bottom row, so a layout with one is
only for keysets of the Cherry profile.

## Importing from KLE

Fusio reads a download of keyboard-layout-editor.com, or the text of its Raw data tab:

```sh
fusio import kle board.json --as layout -o layouts/board.json --angle 7
fusio import kle board.json --as kit -o kits/board.json
```

The result lists what the file did not say and Fusio had to guess, such as sculpt rows, and what it
left out, see [the notes](problems.md#kle-import). Check the rows: write `CHERRY R3` or `SA R3` as the
profile of a key in the editor to set one. An imported kit comes with the `palette` and `styles` to paste
into `keyset.json`.

## Coverage

```sh
fusio coverage my-keyset --layout layouts/board.json
fusio coverage my-keyset --layout example:hhkb-7u --json
```

A preview shows it too, here for a kit that lacks half of the modifiers. Dashed seats have no cap:

```sh
fusio preview my-keyset --layout example:hhkb-7u -o previews
```

![A keyboard with letters and a few modifiers. The empty seats name the legend and the cap they need](images/coverage.webp)

A cap can go on a seat if its foot has the same size and outline. Every key of a kit is one cap, so
two Shifts need two keys.

| Status | Meaning |
| --- | --- |
| `as-designed` | a kit has a cap in the right row with the keyboard's own legend |
| `could-fit` | a kit has a cap in the right row with another legend. The report names both: `Fn, the board has Lower` |
| `wrong-row` | a kit has one with a legend that the seat accepts, but sculpted for another row. It does not count, and the exit code is 2 |
| `filled` | the placement made it up, see `fill` below |
| `missing` | no kit has one that fits. The exit code is 2 |

Where there is a choice, as many seats as possible have a cap that fits. Then Fusio follows `swap`,
then takes the keyboard's own legends, then the closest others, and then the first kits. A key whose
legend nobody knows comes after all of this.

### Which legends could fit

The keyboard's own legend is the first in `accepted_legends`, also under another name of the same key:
Win, Super and Command are one key, and so are Alt and Option, and Enter and Num Enter. The others in
the list could fit. So could these, whatever the list says:

| The keyboard has | What could go there |
| --- | --- |
| a modifier | any other modifier of its size: Ctrl, Win, Alt, AltGr, Fn, Menu, Lower, Raise and so on |
| a key left of A, over 1u and up to 1.75u | Caps Lock, Ctrl, Fn, Tab, Esc or Backspace |
| a Space over 1u and under 2u | a modifier, Backspace, Enter or Shift |
| any 1u key with a word on it, a modifier too, or a 1u Space | any 1u cap with a word on it, also with a legend of your own |
| a key whose legend nobody knows, of any size | any cap with a word on it that no other key needs |

A blank cap could go to all of these but the last, if nothing else could. Letters, digits, signs,
function keys, arrows and a numpad's keys only go where the keyboard has them, and so do larger keys,
such as a Shift of 2.25u.

A key for the volume, a knob, or one that has no standard legend can be written as `Blank` (or
`unknown`). A knob needs no cap at all: take its seat out of the layout, or it is missing there. A
blank cap of the right row is `as-designed` on such a key, and one of another row is no cap for it.
Fusio cannot tell whether you want a blank there, so other keys go first.

A legend of your own that prints the same as another counts as that one.

### What pictures show

Previews, exports and renders only take the legends in `accepted_legends`, and they do show a cap of a
wrong row. So they have the fewest empty seats that this allows. Then they follow `swap`, then they take
caps of the right row, then the keyboard's own legends, and then the first kits.

A seat that only another cap could fit stays empty there, and `fusio validate` says which of the caps
that are left over could go on it. To have one on the picture, add its legend to the list.

### All built-in keyboards

Which curated keyboards do the kits fit, and which few caps would win the most?

```sh
fusio coverage my-keyset --all
fusio coverage my-keyset --all --kits base --locale nordeuk
```

This checks all built-in curated keyboards offline, instantly and deterministically, using the same
coverage rules. Use `--kits` to scope the check to specific kit IDs, and `--locale` to localize
every physical ISO board in the survey. The report has:

- **how many the kits fit**, and with which legends (`as-designed`, `could-fit`, or `wrong-row`).
- **the same by kind of keyboard**, grouped by family.
- **which ones the kits just miss**: what keyboards lack that lack one to three caps, the most
  frequent first.
- **what to add**, in up to eight steps, each adding to those before.
- **which legends others stand in for**, on the keyboards that fit: up to twelve caps that would make
  one more key as designed on the most of them.

With `--json`, the report lists `source`, `kits`, `locales`, and the full `survey` object with every
board by name.

## Placements

A placement in `keyset.json` says which kits dress a keyboard, for previews, exports and renders:

```json keyset.json
{
  "placements": {
    "pad": {
      "layout": "layouts/pad.json",
      "kits": ["base"],
      "swap": {"Esc": "base"},
      "fill": "alpha",
      "camera": "left"
    }
  }
}
```

- `kits` is in order of preference.
- `locale` localizes physical ISO seats of the layout to a built-in ISO locale (such as `"de"`,
  `"fr"`, `"uk"`, `"se-fi"`; see `fusio list locales`) or a project
  [`locales/<name>.json`](format.md#localesnamejson) file, for both coverage checks and 2D/3D
  previews.
- `swap` takes the caps of a legend from one kit first, for example a novelty Esc.
- `fill` makes up caps in this style for seats that no kit covers. Without it such a seat is an
  error, which `fusio validate` reports.
- `camera` is where the [render](pictures.md#renders) is taken from: `right`, which it is if left
  out, `left`, `high` or `front`. For pictures from several sides write a list, `["right", "front"]`.
- `case` sets the colour of the keyboard's case for this placement, as a palette colour name or a
  `#RRGGBB` hex value. It beats the layout's own case colour, needs no copy of a built-in layout,
  and follows colourways when given a palette name. It has no effect when the layout has no case
  (`"case": false`, or a typing angle outside 0 to 15 degrees with `case` left out).

![The same keyboard four times: from the right, from the left, from higher up and from the front](images/cameras.webp)

`fusio preview` draws every placement as `layout_<placement>.png`. `fusio export` writes each as it
stands on the desk, with a camera, see [the export](export.md).

## Cases

Every keyboard gets a case that Fusio makes round its keys: what is no key is case. A gap is solid
from a quarter unit up, also if keys surround it on all sides. Only a crumb of less than half a unit
each way stays open there. Between keys that are turned and those beside them there is a wedge, which
is open where it is narrower than about half a unit. In the middle of an Alice, where two blocks lean
away from each other, all of it is case. If keys are turned, the front of the case follows them.
`case` in the layout file is for keyboards that want something else:

| `case` | What the keyboard gets |
| --- | --- |
| left out | a case in the usual colour, `#CFCAC0` |
| `{"colour": "#30343A"}` | one in this colour |
| `{"split": true}` | one round each half of a split keyboard. It can have a `colour` too |
| `true` | one in the usual colour, or a problem if there can be none |
| `false` | none. Its caps are in the air over the desk, as high as they would be on switches |

There can be no case if the keyboard leans by less than 0 or more than 15 degrees. If the file does
not say anything about a case, such a keyboard just has none. If it asks for one, that is a
[problem](problems.md#keyboards). Older files have `"case": "hhkb-7u"`, which means `true`.

With `split`, a keyboard parts near its middle, where that leaves the two halves furthest apart. The
case of a half follows its keys all round. Between the halves, there has to be room for the frames of
both: about one unit, and some more if the sides are slanted. If there is less, the
[problem](problems.md#keyboards) says how much.

A case is always Fusio's own design, 8 mm wide round the keys. There is no way to bring another one.

On the desk, the keyboard leans by its typing angle and stands on its lowest point: that of the
case, or without one that of the switches' pins, 8.3 mm below the plate. A cap's foot is 6.6 mm
above the plate.

## The example boards

These boards are built into Fusio, and need no file and no network. `example:60-ansi` can go wherever
a layout file can: after `--layout`, and as the `layout` of a placement. They are layouts like any
other, and lean by 6 degrees.

The starter kits are those that cover the board together, each cap in the right row. [`fusio kit
scaffold`](cli.md#fusio-kit-scaffold) writes them.

| Name | Keys | Starter kits | With their caps |
| --- | --- | --- | --- |
| `hhkb-7u` | 60 | `hhkb` | ![A 60% board without its two front corners, and a 7u spacebar](images/board-hhkb-7u.webp) |
| `60-ansi` | 61 | `base` | ![A 60% board of five full rows](images/board-60-ansi.webp) |
| `60-iso` | 62 | `base` and `iso` | ![A 60% ISO board with an ISO Enter, short left Shift and AltGr](images/board-60-iso.webp) |
| `60-iso-tsangan` | 61 | `base` and `iso` | ![A 60% ISO board with a 7u Tsangan bottom row and 1.5u AltGr](images/board-60-iso-tsangan.webp) |
| `60-tsangan` | 60 | `base` | ![A 60% board with a 7u Tsangan bottom row](images/board-60-tsangan.webp) |
| `60-wkl` | 58 | `base` | ![A 60% winkeyless board with a 7u spacebar and blocked 1u bottom corners](images/board-60-wkl.webp) |
| `60-ansi-split` | 63 | `base` | ![A 60% ANSI board with split backspace and split right shift](images/board-60-ansi-split.webp) |
| `60-ansi-arrows` | 63 | `base` | ![A 60% ANSI board with dedicated arrows and a 1.75u right shift](images/board-60-ansi-arrows.webp) |
| `60-2u-shift` | 64 | `base` | ![A 60% ANSI board with a 2u left shift, 1u right shift and dedicated arrows](images/board-60-2u-shift.webp) |
| `60-split-space` | 63 | `base` and `spacebars` | ![A 60% ANSI board with split spacebars](images/board-60-split-space.webp) |
| `60-split-7u` | 62 | `base` and `spacebars` | ![A 60% Tsangan board with 3u/1u/3u split spacebars](images/board-60-split-7u.webp) |
| `65-ansi` | 67 | `base` | ![A 65% board with a column at its right and a gap before the arrows](images/board-65-ansi.webp) |
| `65-iso` | 68 | `base` and `iso` | ![A 65% ISO board with a column at its right and a gap before the arrows](images/board-65-iso.webp) |
| `65-ansi-compact` | 68 | `base` | ![A compact 65% board without a gap before the arrows](images/board-65-ansi-compact.webp) |
| `65-tsangan` | 66 | `base` | ![A 65% board with a 7u Tsangan bottom row and a gap before the arrows](images/board-65-tsangan.webp) |
| `65-wkl` | 65 | `base` | ![A 65% winkeyless board with a 7u spacebar, blocked Win key and a gap before the arrows](images/board-65-wkl.webp) |
| `65-split-bs` | 68 | `base` | ![A 65% ANSI board with split backspace and stepped Caps Lock](images/board-65-split-bs.webp) |
| `65-xt` | 77 | `base` and `extensions` | ![A 65% ANSI board with a 2x5 left XT function column](images/board-65-xt.webp) |
| `75-ansi` | 83 | `base` | ![A 75% board with a function row, a column at its right and the arrows a little lower](images/board-75-ansi.webp) |
| `75-iso` | 84 | `base` and `iso` | ![A 75% ISO board with a function row, a column at its right and dropped arrows](images/board-75-iso.webp) |
| `75-compact` | 84 | `base` | ![A compact 75% board with no gaps between its blocks](images/board-75-compact.webp) |
| `75-wkl` | 80 | `base` | ![A 75% winkeyless board with a function row, a 7u spacebar and dropped arrows](images/board-75-wkl.webp) |
| `tkl-ansi` | 87 | `base` | ![A tenkeyless board with the navigation keys and the arrows at its right](images/board-tkl-ansi.webp) |
| `tkl-iso` | 88 | `base` and `iso` | ![A tenkeyless board with an ISO Enter, a short left Shift and AltGr](images/board-tkl-iso.webp) |
| `tkl-tsangan` | 86 | `base` | ![A tenkeyless board with a 7u spacebar and 1.5u and 1u modifiers in the bottom row](images/board-tkl-tsangan.webp) |
| `tkl-wkl` | 84 | `base` | ![A tenkeyless winkeyless board with a 7u spacebar and blocked Win keys](images/board-tkl-wkl.webp) |
| `tkl-f13-ansi` | 88 | `base` | ![A tenkeyless ANSI board with an F13 key in the function row](images/board-tkl-f13-ansi.webp) |
| `tkl-f13-wkl` | 85 | `base` | ![A tenkeyless winkeyless board with an F13 key and a 7u spacebar](images/board-tkl-f13-wkl.webp) |
| `tkl-f13-iso` | 89 | `base` and `iso` | ![A tenkeyless ISO board with an F13 key in the function row](images/board-tkl-f13-iso.webp) |
| `tkl-frl` | 71 | `base` | ![An F-rowless tenkeyless ANSI board](images/board-tkl-frl.webp) |
| `1800-ansi` | 98 | `base` and `numpad` | ![A compact 1800 board with a numpad, dropped arrows and a 1u 0](images/board-1800-ansi.webp) |
| `1800-iso` | 99 | `base`, `numpad` and `iso` | ![A compact 1800 ISO board with a numpad, dropped arrows and a 1u 0](images/board-1800-iso.webp) |
| `1800-southpaw` | 98 | `base` and `numpad` | ![A compact 1800 board with the numpad on the left side](images/board-1800-southpaw.webp) |
| `96-ansi` | 100 | `base` and `numpad` | ![A compact 96% ANSI board with a numpad and no gaps](images/board-96-ansi.webp) |
| `full-ansi` | 104 | `base` and `numpad` | ![A full-size board with a numpad](images/board-full-ansi.webp) |
| `full-iso` | 105 | `base`, `numpad` and `iso` | ![A full-size ISO board with a numpad](images/board-full-iso.webp) |
| `numpad` | 17 | `numpad` | ![A standalone 17-key numeric keypad](images/board-numpad.webp) |
| `ortho-4x12` | 47 | `base` and `40s` | ![A 40% board of twelve straight columns with a 2u spacebar](images/board-ortho-4x12.webp) |
| `ortho-4x12-grid` | 48 | `base` and `40s` | ![A 40% grid board of twelve by four 1u keys](images/board-ortho-4x12-grid.webp) |
| `ortho-4x12-2x2u` | 46 | `base` and `40s` | ![A 40% ortholinear board with dual 2u spacebars](images/board-ortho-4x12-2x2u.webp) |
| `ortho-5x12` | 59 | `base` and `40s` | ![A 50% ortholinear board of twelve by five keys with a 2u spacebar](images/board-ortho-5x12.webp) |
| `ortho-5x12-grid` | 60 | `base` and `40s` | ![A 50% grid board of twelve by five 1u keys](images/board-ortho-5x12-grid.webp) |
| `ortho-5x15` | 75 | `base` and `40s` | ![A 60%-width ortholinear board of fifteen by five keys with center navigation](images/board-ortho-5x15.webp) |
| `40-staggered` | 43 | `base` and `40s` | ![A 40% board with staggered rows and a 6.25u spacebar](images/board-40-staggered.webp) |
| `40-split-space` | 45 | `base` and `40s` | ![A 40% staggered board with split spacebars](images/board-40-split-space.webp) |
| `40-12u-split` | 43 | `base` and `40s` | ![A 12u staggered 40% board with 2u/2.25u split spacebars and inline arrows](images/board-40-12u-split.webp) |
| `40-13u-3u` | 45 | `base` and `40s` | ![A 13u staggered 40% board with 2u and 3u spacebars](images/board-40-13u-3u.webp) |
| `45-13u-arrows` | 49 | `base` and `40s` | ![A 13.75u staggered 45% board with dedicated arrows and split spacebars](images/board-45-13u-arrows.webp) |
| `35-10u-staggered` | 37 | `base` and `40s` | ![A 10u staggered sub-40% board with split spacebars](images/board-35-10u-staggered.webp) |
| `alice` | 65 | `base` and `spacebars` | ![An Alice, whose letters are in two blocks that lean away from each other, with a column at its left](images/board-alice.webp) |
| `alice-split-bs` | 66 | `base` and `spacebars` | ![An Alice with split backspace and a column at its left](images/board-alice-split-bs.webp) |
| `alice-arrows` | 69 | `base` and `spacebars` | ![An Alice with arrows and a column at its right](images/board-alice-arrows.webp) |
| `alice-75` | 82 | `base` and `spacebars` | ![An Alice with arrows, a right column and a function row](images/board-alice-75.webp) |
| `alice-arrows-iso` | 70 | `base`, `spacebars` and `iso` | ![An Alice with arrows, an ISO Enter and a short left Shift](images/board-alice-arrows-iso.webp) |
| `ergo-unibody-3x6` | 41 | `base` and `ergo` | ![A unibody angled 3x6 columnar ergonomic board with a 2u center bar](images/board-ergo-unibody-3x6.webp) |
| `ergo-unibody-4x6` | 52 | `base` and `ergo` | ![A unibody angled 4x6 columnar ergonomic board with dual 2u bars](images/board-ergo-unibody-4x6.webp) |
| `split-3x6` | 42 | `base` and `ergo` | ![A split board with three rows of six keys and three thumb keys on each side, and a case round each half](images/board-split-3x6.webp) |
| `split-3x5` | 36 | `base` and `ergo` | ![A compact split board with three rows of five keys and three 1u thumb keys per side](images/board-split-3x5.webp) |
| `split-4x6` | 58 | `base` and `ergo` | ![A split board with four rows of six keys and five thumb keys per side](images/board-split-4x6.webp) |
| `split-4x6-splay` | 50 | `base` and `ergo` | ![A split 4x6 board with splayed outer pinky columns and three thumb keys per side](images/board-split-4x6-splay.webp) |
| `split-thumb-76` | 76 | `base` and `ergo` | ![A 76-key split ergonomic board with 1.5u outer columns and vertical 1x2u thumbs](images/board-split-thumb-76.webp) |
| `split-ortho-4x12` | 48 | `base` and `40s` | ![A split 4x12 ortholinear board with two 4x6 halves](images/board-split-ortho-4x12.webp) |
| `split-60-staggered` | 63 | `base` and `spacebars` | ![A row-staggered 60% split board with split spacebars](images/board-split-60-staggered.webp) |
| `split-65-staggered` | 70 | `base` and `spacebars` | ![A row-staggered 65% split board with right column, arrows and split spacebars](images/board-split-65-staggered.webp) |

Which row the caps on thumb keys have is a choice, as there is no usual one. The split has R4 there.

These sixty-four boards cover the standard ANSI, ISO, Tsangan, winkeyless, split-backspace,
arrow-60%, XT, F13 and F-rowless TKL, 1800, southpaw 1800, 96%, full-size, standalone numpad,
ortholinear, 40%, sub-40%, Alice, unibody ergonomic and split form factors. For custom boards,
[import from KLE](#importing-from-kle) or write a `layouts/*.json` file directly.
