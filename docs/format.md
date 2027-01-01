# Project files

A keyset project is a folder:

| Path | What it is | Written by |
| --- | --- | --- |
| `keyset.json` | colours, styles, legends, the list of kits, cameras, keyboards | you |
| `kits/<kit>.json` | the keys of one kit | you, `fusio kit scaffold`, `fusio kit iso`, `fusio import kle` |
| `layouts/<layout>.json` | the seats of a keyboard, see [layouts](layouts.md) | you, `fusio import qmk`, `fusio import kle` |
| `locales/<locale>.json` | a custom ISO national layout, see [`locales/<name>.json`](#localesnamejson) | you, Fusio Studio |
| `icons/<name>.svg`, `novelties/<name>.svg` | artwork, see [surface](surface.md) | you, `fusio cap template` |
| `build/` | an [export](export.md) and Blender's files | `fusio blender build` |
| `renders/` | [pictures](pictures.md#files-in-renders) | `fusio blender render`, `fusio sheet`, `fusio web` |

`fusio init` starts one, and [Your first keyset](getting-started.md) walks through it. You can
delete `build/` and `renders/` at any time, unless you edited an `overlay_*.svg` in `renders/`.

## An example

`keyset.json`:

```json keyset.json
{
  "schema_version": 1,
  "name": "Harbour",
  "palette": {
    "Fog": "#D9DDD8",
    "Slate": "#3C4650",
    "Buoy": "#D8502F"
  },
  "styles": {
    "alpha": {"cap": "Fog", "legend": "Slate", "sub": "Buoy"},
    "mod": {"cap": "Slate", "legend": "Fog"}
  },
  "kits": [
    {"kit": "base", "at": [0, 0]}
  ],
  "backdrop": "#9FAAB0"
}
```

`kits/base.json`:

```json kits/base.json
{
  "schema_version": 1,
  "name": "Base",
  "keys": [
    {"x": 0, "y": 0, "row": "R1", "style": "mod", "legend": "Esc"},
    {"x": 1, "y": 0, "row": "R1", "style": "alpha", "legend": "1"},
    {"x": 0, "y": 1, "w": 1.5, "row": "R2", "style": "mod", "legend": "Tab"},
    {"x": 1.5, "y": 1, "row": "R2", "style": "alpha", "legend": "Q"},
    {"x": 0, "y": 2, "w": 2, "row": "R4", "style": "alpha", "legend": "Space"}
  ]
}
```

Snippets in other documents add to this project, unless they name another folder.

`x` and `y` are the left and back edge of a cap, in units:

![The five caps of the example with their places in units along the edges](images/places.webp)

## Rules for all files

- An unknown field is an error, so a typing mistake is never ignored.
- **Places** are in units of 19.05 mm, x to the right and y down.
- Names of closed sets, such as rows, shapes or icons, come from `fusio list` and are written
  exactly as listed.
- Paths are relative to the project folder and cannot leave it.
- `schema_version` is 1. A later format will have another number.
- For completion in an editor, run `fusio schema --write schema` in the project and give each file a
  `$schema`: `"schema/keyset.schema.json"` in `keyset.json`, `"../schema/kit.schema.json"` in a kit.
  The schemas are also in `schema/`.

## `keyset.json`

| Field | What it is | If left out |
| --- | --- | --- |
| `schema_version`, `name` | the version of the format, and the keyset's name | required |
| `palette` | colours by name | required |
| `styles` | styles by name | required |
| `colourways` | [other colour schemes](#colourways) for the same kits, by name | none |
| `kits` | the kits, each with its file name `kit` and its place `at` on the kit sheet | required |
| `profile` | the [profile](profiles.md) of its caps | `cherry` |
| `bottom_row` | the row of the caps in [the bottom row](profiles.md#the-bottom-row) | `R4` for `cherry`, `R3` for `sa` |
| `legends` | [legends of your own](surface.md#your-own-legends) | only the standard ones |
| `fonts` | the [faces](surface.md#fonts) legends are set in | the bundled ones |
| `icons`, `glyphs` | [icons, and other shapes for characters](surface.md#icons-and-glyphs) | the built-in ones |
| `placements` | [keyboards](layouts.md#placements) that wear the caps | none |
| `cameras`, `size`, `margin` | the [pictures](#cameras) of the kit sheet | see there |
| `backdrop` | the colour behind the caps: a palette colour or `#RRGGBB` | black |

A **palette** colour is `"#RRGGBB"`, what the cap's top should measure. To choose its plastic as
well, write `{"hex": "#RRGGBB", "finish": "metallic"}`: `hex` is the colour, and `finish` the
[plastic](materials.md#finishes). There `ref` can name the physical swatch that you compare it with,
such as `"ref": "RAL 9001"`. It is a note for people, and Fusio calculates nothing from it.

A **style** names palette colours for a cap and its inks:

| Field | What it is | If left out |
| --- | --- | --- |
| `cap` | the cap's colour | required |
| `legend` | the colour of the main legend | required |
| `sub`, `sub2` | the colours of the first and second sublegend | the legend's |
| `process` | how each ink [gets on the cap](materials.md#inks) | the usual way |

### Colourways

A keyset's own `palette`, `styles` and `backdrop` form the `default` colourway. Under `colourways`,
each named entry can define a whole different colour scheme (its own `palette`, `styles` and
`backdrop`) or override just one or two colours from the base `palette`:

```json keyset.json
{
  "colourways": {
    "night": {
      "palette": {
        "Charcoal": "#2B3038",
        "Midnight": "#1D2127",
        "Cream": "#E6E1D6",
        "Amber": "#E8963A"
      },
      "styles": {
        "alpha": {"cap": "Charcoal", "legend": "Cream", "sub": "Amber"},
        "mod": {"cap": "Midnight", "legend": "Cream"}
      },
      "backdrop": "#14171B"
    },
    "rust": {
      "palette": {"Buoy": "#A83B24"}
    }
  }
}
```

- `palette` adds new colours (when used by the colourway's `styles` or `backdrop`) or overrides
  base `palette` colours by name.
- `styles` replaces base styles by name, using the same fields as top-level `styles`. Styles left
  out keep their base definition, resolved against the colourway's merged palette.
- `backdrop` overrides the keyset's `backdrop`. Left out, the base `backdrop` is resolved against
  the colourway's merged palette.
- Colourways are for previews. An [export](export.md), and every render made from it, has the
  `default` one.
- Colourway names become folder names in [previews](pictures.md#previews), so they must be fit for
  every system, unique regardless of case, and not `default`.

### Cameras

A camera is a picture of some kits from above. Without `cameras` there is one for each kit, under
the kit's name, and `Overview` with all of them if there are several. Your own replace those:

```json keyset.json
{
  "cameras": {"Hero": ["base"]},
  "size": [3200, 2000],
  "margin": 0.75
}
```

`size` is width and height in pixels, 4000 by 3000 if left out. A picture has these proportions, so
there is more backdrop where the kits do not fill it. `margin` is the least backdrop round the kits
in units, 0.5 if left out.

## `kits/<kit>.json`

| Field | What it is | If left out |
| --- | --- | --- |
| `schema_version`, `name` | the version of the format, and the kit's name | required |
| `keys` | its keys | required |
| `profile` | the profile of its caps, which is always the keyset's | the keyset's |
| `legends` | [how it prints the standard legends](surface.md#options-of-a-kit) | as words, without a script |

A key is one cap:

| Field | What it is | If left out |
| --- | --- | --- |
| `x`, `y` | its left and back edge, from the kit's own origin | required |
| `row` | the cap's [row](profiles.md#rows) | required |
| `style` | one of the keyset's styles | required |
| `legend` | [what it prints](surface.md#what-a-key-prints) | required |
| `w`, `h` | its width and height in units | 1 |
| `rotation_deg` | how far it is turned about its middle, clockwise | 0 |
| `shape` | its [shape](profiles.md#shapes) | `convex` for a Space, else `plain` |
| `homing` | `bar`, `nub`, `scoop` or `none` | the legend's own |
| `window` | whether it has a clear indicator window | `false` |
| `form` | whether a modifier prints as [`text`, `icon` or `both`](surface.md#words-icons-or-a-mix) | as the kit says |
| `prints` | [what the cap prints](surface.md#what-a-single-cap-prints) apart from its key identity `legend` | as the kit says |
| `art` | a [novelty](surface.md#novelties) to print instead of the legend | none |

Keys of a kit must not overlap, nor kits on the kit sheet.

## `locales/<name>.json`

A custom ISO locale file defines any national or alternative ISO layout by starting from a built-in
ISO locale and overriding only the physical ISO seats whose legends differ:

```json
{
  "schema_version": 1,
  "name": "Romanian",
  "base": "iso",
  "keys": {
    "[": "key:ă Ă",
    "]": "key:î Î",
    ";": "text:Ș",
    "'": "text:Ț"
  }
}
```

| Field | What it is | If left out |
| --- | --- | --- |
| `schema_version`, `name` | the version of the format, and the locale's display name | required |
| `base` | the built-in ISO locale to inherit from (`fusio list locales`) | `iso` (US-ISO baseline) |
| `keys` | map of physical ISO seat names (`` ` ``, `1`..`=`, `Q`..`]`, `A`..`'`, `ISO #`, `ISO \`, `Z`..`/`) to legends (built-in, `key:`, or `text:`) | none |

Use a locale file with [`fusio kit iso --locale-file`](cli.md#fusio-kit-iso),
[`fusio coverage --locale`](cli.md#fusio-coverage), [`fusio preview --locale`](cli.md#fusio-preview),
a placement's [`locale`](layouts.md#placements), or Fusio Studio's ISO Kit Builder and Custom Locale
editor.

## Other files

- `layouts/<layout>.json`: [Keyboards](layouts.md#a-layout-file)
- `icons/<name>.svg`: [Icons and glyphs](surface.md#icons-and-glyphs)
- `novelties/<name>.svg`: [Novelties](surface.md#novelties)
- Fonts can be anywhere in the project: [Fonts](surface.md#fonts)
