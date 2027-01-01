# Legends, icons and novelties

Everything here goes on a cap's printed top. Lengths are millimetres, x to the right and y to the
front. Names are those that `fusio list legends`, `fusio list icons`, `fusio list scripts` and
`fusio list novelties` print. [The export](export.md#the-legend-atlas) has all legends in one image.

## What a key prints

A key's `legend` is one of these, looked for in this order:

1. A name under `legends` in `keyset.json`. See [your own legends](#your-own-legends).
2. A standard legend, such as `Q`, `1`, `Esc`, `Page Up`, `Num 5`, `JIS @`, `Ü`, `2 " @`, `E €`, or
   `Blank` (including European ISO national letters, stacked symbols and AltGr legends; see
   `fusio list legends`). Some have short names too, such as `PgUp`, `Del`, `Return` or `Control`.
3. A dynamic letter, stacked, or AltGr legend after `key:`, such as `key:Ă`, `key:ă Ă`, `key:é 2 ~`,
   or `key:C €`. Tokens are separated by spaces: a single alphabetic `key:<X>` prints at full letter
   size, `<UPPER> <altgr>` prints a full-size uppercase letter with a front-right AltGr legend, and
   `<base> <shifted> [altgr]` prints a stacked pair or triple, typeset cleanly for both Cherry and
   SA profiles. Prefix with `key:num:` or `key:punct:` to force number-row or punctuation sizing and
   placement — for example, `key:punct:<X>` prints a single character at punctuation size instead of
   full letter size, and `key:punct:´ '` or `key:num:7 / {` forces punctuation or number-row style.
4. Any text after `text:`, such as `text:Macro`. `\n` starts a new line.

Ink that would leave the printed top is the error `ink-overflow`. That includes the corner that an ISO
Enter and a Big Enter do not have. Words stand clear of it, where the standard Enter is.

### Where standard legends are

The [profile](profiles.md#profiles) of the caps says how standard legends look:

- **Cherry profile caps** have them at the back left, in Fusio Sans. Words are as people write them,
  such as `Shift`.
- **SA caps** have them in the middle, in Fusio Gorton. Words are in capitals, such as `SHIFT`, and
  shorter where a cap is narrow: `CAPS` over `LOCK`, `PGUP`, `DEL`. Small type is bolder, so all
  strokes are about as thick. With a script, the Latin legends move to the back left, and the
  script's are at the front right. With `script_only`, those are in the middle.

![Escape, digits, letters, modifiers and an Enter of SA caps, then keys with hiragana, katakana, hangul and Cyrillic](images/sa.webp)

A font of yours takes the same places and sizes, but its own weight.

### Options of a kit

`legends` in a kit says how its standard legends print. In `kits/base.json`:

```json kits/base.json
{
  "legends": {
    "icons": ["Tab"],
    "script": "hiragana",
    "small_kana": true
  }
}
```

- `mods`, `icons` and `both` choose [words or icons](#words-icons-or-a-mix) for the modifiers.
- `script` prints a script beside the Latin legends in the ink `sub`, and `script_only` instead of
  them. `small_kana` adds the kana that Shift types, for `hiragana` and `katakana`.

![Q to Y with hiragana, katakana, hangul, Cyrillic and Greek letters beside the Latin ones](images/scripts.webp)

### What a single cap prints

A key's `legend` says which key it is for [coverage](layouts.md#coverage) and layout matching. Add
`prints` to a key when that single cap should print something else than the kit's `legends` options
without changing which key it is:

- `script`, `script_only` and `small_kana` override the kit's script on that key alone (an empty
  `{}` overrides a kit's script back to plain Latin).
- `text` prints literal text instead of the standard legend, with an optional `family` naming a
  bundled font or one of `fonts.faces`.
- `blank` prints nothing on the cap while keeping `legend` as the key's identity.

`prints` cannot be combined with `art`, and `blank` cannot be combined with any other `prints`
field. `script_only` and `small_kana` cannot be combined with `text`. `family` cannot be used
without `text`, and `text` cannot be empty or whitespace only. `form` cannot be combined with
`prints.text` or `prints.blank`.

### Words, icons or a mix

Shift, Tab, Enter and the other modifiers can print as a word, as an icon, or as both:

![Tab, Caps Lock, Shift, Control, Alt, Backspace and Enter in three rows: as words, as icons, and with both](images/forms.webp)

They are words until something says otherwise. The later of these beats the earlier:

| Where | What it changes | Example |
| --- | --- | --- |
| `mods` in the kit's `legends` | all modifiers of the kit | `"mods": "icon"` |
| `icons` and `both` in the kit's `legends` | all keys with these legends | `"icons": ["Shift", "Enter"]` |
| `form` on a key | this key | `"form": "text"` |

`mods` and `form` are `text`, `icon` or `both`. `fusio list legends` says which legends have an icon.

This kit has words on most keys, icons on Enter and the left Shift, and both on Backspace. The right
Shift stays a word, because its `form` beats the list:

```json kits/mods.json
{
  "schema_version": 1,
  "name": "Mods",
  "legends": {
    "icons": ["Shift", "Enter"],
    "both": ["Backspace"]
  },
  "keys": [
    {"legend": "Tab", "x": 0, "y": 0, "w": 1.5, "row": "R2", "style": "mod"},
    {"legend": "Shift", "x": 1.5, "y": 0, "w": 2.25, "row": "R4", "style": "mod"},
    {"legend": "Ctrl", "x": 3.75, "y": 0, "w": 1.25, "row": "R4", "style": "mod"},
    {"legend": "Alt", "x": 5, "y": 0, "w": 1.25, "row": "R4", "style": "mod"},
    {"legend": "Shift", "form": "text", "x": 6.25, "y": 0, "w": 2.75, "row": "R4", "style": "mod"},
    {"legend": "Backspace", "x": 9, "y": 0, "w": 2, "row": "R1", "style": "mod"},
    {"legend": "Enter", "x": 11, "y": 0, "w": 2.25, "row": "R3", "style": "mod"}
  ]
}
```

Add the kit to `kits` in `keyset.json`, then `fusio preview . --kit mods` draws it:

```json keyset.json
{
  "kits": [{"kit": "mods", "at": [0, 3]}]
}
```

![Tab, Control, Alt and the right Shift as words, the left Shift and Enter as icons, and Backspace with both](images/mixed.webp)

For mostly icons, turn it round: `"mods": "icon"` for the kit, and `"form": "text"` on the keys that
stay words. To offer a set of words and a set of icons, make two kits with the same keys: each has
its own `legends`.

### Your own legends

`legends` in `keyset.json` adds legends, or replaces standard ones of the same name:

```json keyset.json
{
  "legends": {
    "Save": {"text": "Save", "at": "ml"},
    "Layer": {
      "items": [
        {"text": "FN", "at": "tl"},
        {"icon": "up", "at": "br", "ink": "sub", "size": 0.8}
      ],
      "inset": [1, 1.2]
    },
    "Esc": {"base": "Esc", "add": [{"text": "~", "at": "tr"}]}
  }
}
```

A legend is one item, a list of `items`, or a `base` with items to `add`. An item is a `text` or an
`icon`, and may have:

| Field | What it is | If left out |
| --- | --- | --- |
| `at` | where it hangs, see below | `tl` |
| `ink` | `legend`, `sub` or `sub2` | `legend` |
| `size` | how large it is, see below | as a modifier, or 1 for an icon |
| `dx`, `dy` | how far it is moved to the right and to the front, in millimetres | 0 |
| `centred` | whether a text hangs by its middle and not by its edge | `false` |
| `family` | the face of a text | the legend's, or the keyset's |

The whole legend can have a `family`, an `inset`, and `spacing`, more room between letters in
millimetres.

- `at` is the corner, edge or middle of the printed top that an item hangs from: `tl tc tr`, `ml mc
  mr` or `bl bc br` (top is the back of the cap).

  ![A cap with the nine names printed at their places](images/anchors.webp)

- `inset` is how far ink stays from the sides, and from the back and front.
- `size` of a text is its type size, not the height of its letters. Capitals of Fusio Sans are 0.729
  of it: 6.34 makes them as tall as the standard letters (4.62 mm), and 3.21 as the modifiers (2.34
  mm), which is the size of a text without one.
- `size` of an icon is a factor of its natural size.
- `base` is another legend, in the form the kit prints it, that the items in `add` go on top of.

Keys then use the names (`Port` is [further down](#icons-and-glyphs)):

```json kits/base.json
{
  "keys": [
    {"x": 8, "y": 0, "row": "R1", "style": "alpha", "legend": "Save"},
    {"x": 9, "y": 0, "row": "R1", "style": "alpha", "legend": "Layer"},
    {"x": 10, "y": 0, "row": "R1", "style": "mod", "legend": "Port"},
    {"x": 11, "y": 0, "row": "R4", "style": "mod", "legend": "text:Macro"}
  ]
}
```

With the icons and the artwork of the sections below, the kit then has these caps:

![Save, FN with an arrow, an anchor with a dot, Macro, and three caps with artwork](images/own-legends.webp)

## Fonts

Bundled are Fusio Sans (Latin, Cyrillic and Greek legends), Fusio Gorton (the same on SA caps), Noto
Sans JP (hiragana and Japanese words), Rounded Mplus 1c (katakana, and Japanese words on SA caps),
Rounded Mplus 1c Medium and Rounded Mplus 1c Regular (kana on SA caps, beside a letter and alone),
Noto Sans KR (hangul) and Jost (labels on kit sheets). Fonts of your own are files of the project:

```json
{
  "fonts": {
    "faces": {"Mine": {"file": "fonts/Mine.ttf", "weight": 600}},
    "default": "Mine",
    "scripts": {"katakana": "Mine"}
  }
}
```

`default` sets all legends without a script, `scripts` the sublegends of one script, and `family` on
a legend or an item just that one. `weight` is for variable fonts. Fusio never uses the system's
fonts, and never another font for a character that one lacks: that is the error `missing-glyph`.

## Icons and glyphs

An **icon** has one ink and a size in millimetres. The simplest is a file `icons/<name>.svg`, whose
`<svg>` has its size:

```svg icons/anchor.svg
<svg xmlns="http://www.w3.org/2000/svg" width="5mm" height="6mm" viewBox="0 0 5 6">
  <path d="M2.5 0.5V5.5M1.2 2H3.8M0.4 3.6Q0.6 5.5 2.5 5.5Q4.4 5.5 4.6 3.6"
        fill="none" stroke="black" stroke-width="0.6"/>
</svg>
```

Any legend can then have `{"icon": "anchor"}`. Colours in the file do not matter, only what is
filled or stroked. The same without a file is a path under `icons`, and `glyphs` changes the shape
of a character or of a built-in icon wherever it prints:

```json keyset.json
{
  "icons": {
    "dot": {"path": "M0 0H10V10H0Z", "view_box": [0, 0, 10, 10], "height_mm": 1.5}
  },
  "glyphs": {
    "0": {"path": "M0 0H60V100H0ZM15 15V85H45V15Z", "view_box": [-5, 0, 70, 100]},
    "super": {"path": "M50 0L100 50L50 100L0 50Z", "view_box": [0, 0, 100, 100]}
  },
  "legends": {
    "Port": {"items": [{"icon": "anchor", "at": "mc"}, {"icon": "dot", "at": "br"}]}
  }
}
```

A `path` is a filled outline as SVG path data, and `view_box` is its page: left, top, width and
height, y down. An icon also has `height_mm`, how tall that page prints. A glyph can be a `file`
instead, an SVG with a view box of its own.

A character's view box is its cell in a line of text: the height is that of a capital, the bottom
edge is the baseline, and the width is the room it takes.

## Novelties

A novelty is artwork instead of a legend, in up to three inks of its own colours. It is an SVG file
at its printed size.

![A dark cap with a thin cream stream and the orange ripples it makes](images/novelty.webp)

1. Get a template for the cap it goes on. The page is the printed top:

   ```sh
   fusio cap template "cherry R1 1u" -o novelties/wave.svg
   ```

2. Draw in the layers `legend`, `sub` and `sub2`, one for each ink. Text has to be turned into
   outlines. The layer `guide` shows the cap's edge and never prints:

   ![The empty template: the outline of the printed top with a cross in its middle](images/template.svg)

3. Give a key the file's name as its `art`. The legend stays, for matching the cap to a keyboard:

   ```json kits/base.json
   {
     "keys": [
       {"x": 8, "y": 1, "row": "R1", "style": "mod", "legend": "Esc", "art": "wave"},
       {"x": 9, "y": 1, "row": "R1", "style": "mod", "legend": "Esc", "art": "fusio/pour"},
       {"x": 10, "y": 1, "row": "R1", "style": "mod", "legend": "Tab",
        "art": {"name": "wave", "at": "tr", "offset": [0, 0.5]}}
     ]
   }
   ```

`art` is only a `name`, or that with a place: `at` is where it hangs, the middle if left out, and
`offset` moves it to the right and to the front, in millimetres.

What the file has to be, if you make it without a template:

```svg novelties/wave.svg
<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="5mm" viewBox="0 0 10 5">
  <g id="legend" data-colour="Fog">
    <path d="M1 1.5Q3 0 5 1.5T9 1.5V2.5Q7 4 5 2.5T1 2.5Z"/>
  </g>
  <g id="sub" fill="#6FA3B5">
    <circle cx="5" cy="4.2" r="0.5"/>
  </g>
</svg>
```

- `width` and `height` are in millimetres and are never scaled.
- Everything visible is in a top-level group, or Inkscape layer, named after an ink.
- Where inks overlap, `sub` prints over `legend`, and `sub2` over both, whatever their order in the
  file.
- An ink has one flat colour: the one it is drawn in, or with `data-colour` a colour of the palette.
  A palette colour can be metallic if the style says that the ink is
  [doubleshot](materials.md#inks).
- Gradients, pictures, clip paths, masks and filters are errors. They are never just left out.
