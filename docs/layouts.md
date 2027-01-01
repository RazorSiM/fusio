# Keyboards

A layout is the seats of a keyboard's switches. Caps from the kits go on them, to see whether the
kits cover the keyboard and what it looks like. Fusio has nineteen [example boards](#the-example-boards)
of common shapes, such as `example:tkl-ansi`. Any other keyboard is a file, which Fusio can write if
[QMK](#importing-from-qmk) knows the board or [KLE](#importing-from-kle) has a drawing of it.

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

## Importing from QMK

[QMK](https://qmk.fm) is firmware for keyboards, and its repository has the layouts of some 3,000 of
them. Name a board by its folder there, or a standard layout such as `60_ansi` or `tkl_iso`:

```sh
fusio import qmk 60_ansi_tsangan -o layouts/60.json
fusio import qmk maker/board --layout 65_ansi -o layouts/board.json --angle 7
```

The first time, curl fetches QMK's repository, about 15 MB. After that Fusio reads its
[own copy](install.md#optional-programs), until you ask for a newer one with `--refresh`.

QMK says where the keys are. The rest is worked out, and the answer lists what to look at, see
[the notes](problems.md#qmk-import):

- **Legends** are what the keys do in the board's default keymap. That is not always what is printed
  on them, above all right of the spacebar, so Alt, Win, Fn, Menu and Ctrl accept each other there,
  and an Alt also AltGr.
  A key for another layer is an Fn. If the keymap calls that layer lower or raise, as those of many
  40% boards do, it is a Lower or a Raise, and also accepts what an Fn does there.
  A key that has no legend for what it does, such as one for the volume, is a Blank. Above the
  number row it is F1 to F12 if a later layer of the keymap has that there.
- **Rows** go by where the keys are: three rows of letters are R2, R3 and R4, all above them R1.
- **Angles** are lost if QMK draws the board straight, as it does with an Alice and with the thumb
  keys of most splits. The [example boards](#the-example-boards) have three Alices with their angles.
- **Halves** of a split keyboard get a [case](#cases) each. QMK draws them at any distance, so they
  move apart until there are two units between them.
- **Keys on each other:** some boards have a layout with all their options drawn at once. Fusio
  writes it, but does not load it, and names the board's other layouts that it does load.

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

A key for the volume, a knob, or one that the keymap leaves out has no legend that anybody knows. An
import writes `Blank` for it, and in the report it has `unknown`. If you know the legend, write it into
the layout. A knob needs no cap at all, but QMK seldom says that it is one: take its seat out of the
layout, or it is missing there. A blank cap of the right row is `as-designed` on such a key, and one of
another row is no cap for it. Fusio cannot tell whether you want a blank there, so other keys go first.

A legend of your own that prints the same as another counts as that one.

### What pictures show

Previews, exports and renders only take the legends in `accepted_legends`, and they do show a cap of a
wrong row. So they have the fewest empty seats that this allows. Then they follow `swap`, then they take
caps of the right row, then the keyboard's own legends, and then the first kits.

A seat that only another cap could fit stays empty there, and `fusio validate` says which of the caps
that are left over could go on it. To have one on the picture, add its legend to the list.

### All keyboards of QMK

Which keyboards do the kits fit, and which few caps would win the most?

```sh
fusio coverage my-keyset --qmk
```

This checks all keyboards that [QMK](#importing-from-qmk) knows with 30 keys or more, by the same
rules, in about a second. All kits are used, in the keyset's order. All revisions of a board are one
keyboard, and the kits fit it if they fit one of its layouts. The report has

- **how many the kits fit**, and with which legends. A keyboard is as designed if every key has the
  keyboard's own legend, and it could fit if some keys have another one. One that has a cap of a wrong
  row somewhere is neither, and is counted apart.
- **the same by kind of keyboard.** The kind goes by the shape: how many rows there are and how wide
  they are. A split is what QMK calls one, or has a layout for halves. The standard layouts are listed
  apart.
- **which ones the kits just miss**: what keyboards lack that lack one to three caps, the most
  frequent first. A key with a cap of a wrong row lacks one of its own row.
- **what to add**, in up to eight steps. A step has up to six caps, and is the one that makes the most
  keyboards fit for its size, so that one cap that wins many goes before a whole row that wins a few
  more. Caps that have nothing to do with each other are steps of their own. Each step adds to those
  before. If several legends would do, it names the one that the most keyboards in reach were designed
  with: those that fit, or lack no more than six caps.
- **which legends others stand in for**, on the keyboards that fit: up to twelve caps that would make
  one more key as designed on the most of them. A kit without caps for 40% boards sees its Lower and
  Raise here, and not among what to add, as an Fn could go there.

Read the numbers with care:

- They count designs and not units sold. A keyboard that many people have counts as much as one that
  was never made.
- Legends and rows are worked out as for an import. A knob or a key for the volume has no legend, so
  nobody knows which cap it needs, if any. If no cap is left over for it, the keyboard is counted apart,
  and the advice leaves the key out.
- Some boards have layouts with keys on each other only. They cannot be checked and count nowhere.

The report has the date of QMK's data. With `--json` it has every keyboard by name, with the caps that
stand in for others and what it lacks.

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
| `60-ansi` | 61 | `tkl-base` | ![A 60% board of five full rows](images/board-60-ansi.webp) |
| `60-wkl` | 58 | `tkl-base` and `tsangan` | ![A 60% winkeyless board with a 7u spacebar and blocked 1u bottom corners](images/board-60-wkl.webp) |
| `65-ansi` | 67 | `65` | ![A 65% board with a column at its right and a gap before the arrows](images/board-65-ansi.webp) |
| `65-wkl` | 65 | `65` and `tsangan` | ![A 65% winkeyless board with a 7u spacebar, blocked Win key and a gap before the arrows](images/board-65-wkl.webp) |
| `75-ansi` | 83 | `tkl-base` and `65` | ![A 75% board with a function row, a column at its right and the arrows a little lower](images/board-75-ansi.webp) |
| `75-wkl` | 80 | `tkl-base`, `65` and `tsangan` | ![A 75% winkeyless board with a function row, a 7u spacebar and dropped arrows](images/board-75-wkl.webp) |
| `tkl-ansi` | 87 | `tkl-base` | ![A tenkeyless board with the navigation keys and the arrows at its right](images/board-tkl-ansi.webp) |
| `tkl-iso` | 88 | `iso` | ![A tenkeyless board with an ISO Enter, a short left Shift and AltGr](images/board-tkl-iso.webp) |
| `tkl-tsangan` | 86 | `tkl-base` and `tsangan` | ![A tenkeyless board with a 7u spacebar and 1.5u and 1u modifiers in the bottom row](images/board-tkl-tsangan.webp) |
| `tkl-wkl` | 84 | `tkl-base` and `tsangan` | ![A tenkeyless winkeyless board with a 7u spacebar and blocked Win keys](images/board-tkl-wkl.webp) |
| `1800-ansi` | 98 | `tkl-base`, `65` and `numpad` | ![A compact 1800 board with a numpad, dropped arrows and a 1u 0](images/board-1800-ansi.webp) |
| `full-ansi` | 104 | `tkl-base` and `numpad` | ![A full-size board with a numpad](images/board-full-ansi.webp) |
| `ortho-4x12` | 47 | `40` | ![A 40% board of twelve straight columns with a 2u spacebar](images/board-ortho-4x12.webp) |
| `40-staggered` | 43 | `40-staggered` | ![A 40% board with staggered rows and a 6.25u spacebar](images/board-40-staggered.webp) |
| `alice` | 65 | `tkl-base` and `alice` | ![An Alice, whose letters are in two blocks that lean away from each other, with a column at its left](images/board-alice.webp) |
| `alice-arrows` | 69 | `tkl-base` and `alice` | ![An Alice with arrows and a column at its right](images/board-alice-arrows.webp) |
| `alice-arrows-iso` | 70 | `iso` and `alice` | ![An Alice with arrows, an ISO Enter and a short left Shift](images/board-alice-arrows-iso.webp) |
| `split-3x6` | 42 | `40` and `split` | ![A split board with three rows of six keys and three thumb keys on each side, and a case round each half](images/board-split-3x6.webp) |

Which row the caps on thumb keys have is a choice, as there is no usual one. The split has R4 there.

There is one for each shape, plus `tkl-iso`, `tkl-tsangan`, `1800-ansi`, `alice-arrows-iso` and
the winkeyless variants `60-wkl`, `65-wkl`, `75-wkl` and `tkl-wkl`. For other variants, such as
`60_iso` or `60_ansi_tsangan`, [import a standard layout of QMK](#importing-from-qmk).
