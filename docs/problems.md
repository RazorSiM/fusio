# Problems

Fusio checks a whole project at once and lists every problem that it finds:

```text
error: 2 problems
  kits/base.json: keys[1].style: unknown style 'alhpa': did you mean 'alpha'? [unknown-style]
  kits/base.json: keys[4].legend: there is no legend 'Spcae' (see `fusio list legends`; any text prints as 'text:Spcae'): did you mean 'Space'? [unknown-legend]
```

A line has the file, the place in it, what is wrong and a code. The place is empty if it is the
whole file. With `--json` they are the fields `file`, `path`, `message` and `code`, see [For
scripts](cli.md#for-scripts). Messages may change between versions, codes do not.

Problems of the input end a command with exit code 2, those at run time with 1.

- [Setting up](#setting-up)
- [Files and JSON](#files-and-json), [names](#names), [kits and caps](#kits-and-caps)
- [Legends](#legends), [fonts](#fonts), [icons and glyphs](#icons-and-glyphs), [SVG
  files](#svg-files), [novelties](#novelties)
- [Keyboards](#keyboards), [QMK import](#qmk-import), [KLE import](#kle-import)
- [Exports and kit sheets](#exports-and-kit-sheets), [Blender](#blender), [run time](#run-time)

## Setting up

- **The first build stops without a network.** It downloads the source of a C++ library, see
  [Install](install.md#the-c-library).
- **Something is not on the `PATH`.** Blender, `avifenc` and curl are optional, see
  [Install](install.md#optional-programs).

## Files and JSON

| Code | Meaning and remedy |
| --- | --- |
| `not-json` | The file is not JSON. The message has the line |
| `unsupported-version` | `schema_version` is not one that this Fusio reads |
| `missing-field` | A required field is not there |
| `unknown-field` | There is no such field. Look for a typing mistake |
| `invalid-value` | The value has the wrong type, or is not one of those allowed |
| `missing-file` | There is no file of this name |
| `unreadable-file` | The file is there but cannot be read |
| `path-outside-project` | A path leaves the project folder. Copy the file into it |
| `file-exists` | A command would write over a file that may be your work. Choose another name |

## Names

| Code | Meaning and remedy |
| --- | --- |
| `unknown-colour` `unknown-style` `unknown-kit` `unknown-layout` `unknown-camera` `unknown-placement` `unknown-colourway` | Nothing has this name. The message lists what there is |
| `not-enough-colourways` | `--compare` needs at least two colourways: add `colourways` in `keyset.json`, or pass at least two with `--colourway` |
| `unused-colour` | A colourway's palette has a colour that is not in the keyset's, and its own `styles` and `backdrop` do not use it. Look for a typing mistake, or take it out |
| `bad-colour-name` | A palette colour's name is empty or starts with `#` |
| `bad-kit-name` | A kit is named by its file in `kits/`, without a folder or `.json`, and the file's name has to be [fit for every system](#names-of-files) |
| `bad-name` | The name becomes part of a file's name, and it is [not fit for that](#names-of-files) |
| `duplicate-kit` | The same kit is listed twice |
| `duplicate-name` | Two pictures would have the same name |
| `empty-list` | A keyset needs at least one kit, and a layout one seat |

### Names of files

A project goes from one system to another, so a name in a file's name has to be fit for all of them.
It has none of `/ \ : * ? " < > |`, no spaces around it and no dot at its end, and it is not one that
Windows keeps for a device, such as `CON`, `NUL` or `COM1`.

## Kits and caps

| Code | Meaning and remedy |
| --- | --- |
| `overlapping-keys` | Two keys of a kit lie on each other |
| `overlapping-kits` | Two kits lie on each other on the kit sheet. Change an `at` |
| `cap-size-not-allowed` | The shape does not come in this size, see [Shapes](profiles.md#shapes) |
| `wrong-cap-row` | The shape only comes in another row |
| `mixed-profiles` | A kit names another [profile](profiles.md#profiles) than its keyset. Change one of the two, or make a keyset of its own for the kit |
| `row-not-in-profile` | The [profile](profiles.md#rows) does not have this row, such as `R0` in SA |
| `homing-not-allowed` | The shape cannot have this homing |
| `window-not-allowed` | The shape cannot have a window |
| `incomplete-cap` | A cap's text needs a profile, a row and a size, such as `cherry R3 1u` |
| `unknown-cap-word` | A word in a cap's text is none of its options |
| `repeated-cap-word` | A cap has at most one shape, one homing and one window |
| `bad-cap-size` | A size is written `1.75u`, or `1x2u` for width by height |
| `unknown-mesh-format` | A mesh file ends in `.glb`, `.obj` or `.stl` |

## Legends

| Code | Meaning and remedy |
| --- | --- |
| `unknown-legend` | No legend has this name. Any text prints as `text:Macro` |
| `unknown-base` | A legend's `base` is not there, or the kit's options leave it out |
| `legend-cycle` | Legends are built on each other in a circle |
| `ink-overflow` | The legend or novelty is not all on the printed top. The message says where it leaves it. Make it smaller, or [move it](surface.md#your-own-legends) |
| `no-icon-form` | The legend has no icon. The message lists those that have |
| `conflicting-forms` | A legend is in both `icons` and `both` of a kit |
| `form-with-art` | A novelty prints instead of the legend, so `form` says nothing |
| `form-with-prints` | Custom `prints` (`text` or `blank`) prints instead of the modifier legend, so `form` says nothing |
| `prints-with-art` | A novelty prints instead of the legend, so `prints` says nothing |
| `prints-conflict` | A key's `prints` asks for more than one of a script, `text` and `blank` |
| `family-without-text` | `prints.family` only applies when `prints.text` is set |
| `empty-text` | `prints.text` cannot be empty or whitespace only |
| `small-kana-without-kana` | `small_kana` needs the script `hiragana` or `katakana` |
| `script-only-without-script` | `script_only` needs a `script` |

## Fonts

| Code | Meaning and remedy |
| --- | --- |
| `unknown-font` | No face has this name. Bundled ones and those under `faces` do |
| `unreadable-font` | The file is no `.ttf` or `.otf` font |
| `duplicate-font` | A face of yours has the name of another |
| `fixed-font-weight` | The font has one weight only. Leave out `weight` |
| `font-weight-out-of-range` | The variable font does not go this far |
| `missing-glyph` | The font lacks a character. Choose another `family`, or draw it under `glyphs` |

## Icons and glyphs

| Code | Meaning and remedy |
| --- | --- |
| `unknown-icon` | No icon has this name. See `fusio list icons` |
| `duplicate-icon` | The name is both under `icons` and a file in `icons/` |
| `bad-icon-name` | Names have letters, digits, `-` and `_`, and start with a letter or digit |
| `reserved-icon-name` | A built-in icon has the name. To replace that one, use `glyphs` |
| `bad-icon-size` | The size is missing or not a positive length |
| `unknown-glyph` | A glyph's name is one character or a built-in icon |
| `missing-view-box` | A glyph's file needs a `viewBox` |
| `icon-has-text` | Turn text into outlines |

## SVG files

| Code | Meaning and remedy |
| --- | --- |
| `bad-svg` | The file is not a readable SVG |
| `bad-path` | The path data is not valid. The message says where |
| `unsupported-svg` | Something in it cannot be printed, such as a gradient, a picture or a mask |
| `empty-drawing` | Nothing in it would print |

## Novelties

| Code | Meaning and remedy |
| --- | --- |
| `unknown-novelty` | Fusio has no novelty of this name. One of yours goes without `fusio/` |
| `bad-novelty-name` | `<name>` stands for `novelties/<name>.svg`, without a folder, and has to be [fit for every system](#names-of-files) |
| `bad-novelty-size` | `width` and `height` of the page have to be in millimetres |
| `novelty-has-text` | Turn text into outlines |
| `missing-ink-group` | Nothing is in a group named `legend`, `sub` or `sub2` |
| `unknown-ink-group` | Something visible is in none of these groups. Move it, or hide it |
| `duplicate-ink-group` | Two groups have the same ink's name |
| `several-colours` | An ink has one flat colour. A shape without a fill is black |
| `bad-colour` | A colour in the file cannot be read |
| `misplaced-data-colour` | `data-colour` belongs on the ink's group, not on a shape |

## Keyboards

| Code | Meaning and remedy |
| --- | --- |
| `angle-out-of-range` | A keyboard leans from -45 to 45 degrees |
| `duplicate-seat` | Two seats have the same `id` |
| `overlapping-seats` | Two seats lie on each other, so that less than half a millimetre would be between their caps |
| `wrong-case-angle` | The file asks for a [case](layouts.md#cases), and a case leans from 0 to 15 degrees. Change the angle, or leave out `case` |
| `halves-too-close` | The file asks for a case round each half, and there is no room for two, or there are no two halves. Move the halves apart by as much as the message says |
| `missing-cap` | No kit of a placement has a cap for a seat. Add one, or set `fill`. The seat of a knob needs none: take it out of the layout. If the message names caps that are left over, one of these can go there once the seat [accepts its legend](layouts.md#what-pictures-show). A board built into Fusio needs a layout file of your own for that |

## QMK import

| Code | Meaning and remedy |
| --- | --- |
| `unknown-board` | QMK has no keyboard and no standard layout of this name. The message has up to five close ones. Or its revisions have different layouts, and the message lists them: add the revision, as in `maker/board/rev2` |
| `several-layouts` | The board has more than one layout. The message lists them with the number of their keys. Choose one with `--layout` |
| `unknown-board-layout` | The board has no layout of this name. The message lists those that it has |
| `no-keys` | No cap fits any of its keys |
| `unreadable-board` | QMK's own file about this board is broken, or has no layout in it. Nothing is wrong with what you typed, so the exit code is 1. Try another revision |
| `missing-curl` | There is no `curl` on the `PATH` to fetch QMK's repository with. Install it, or download the file yourself: the message has the address and where to save it |
| `download-failed` | curl could not fetch the repository, or sent more than 100 MB. The message has the reason. An older file stays as it was |
| `bad-archive` | The file in the [cache folder](install.md#optional-programs) is not whole, is something else, or has more in it than it should. With `--refresh` it is fetched again |

These come with a finished import, as `notes`. They say what to look at:

| Code | What was done |
| --- | --- |
| `rows-inferred` | QMK has no sculpt rows, so they go by where the keys are |
| `legend-by-place` | Neither the default keymap nor a label has a legend for these keys. Their form and place are enough for an ISO Enter, a 2.25u Enter after the `'`, a 2u Backspace after the `=`, and a numpad's tall `+` and Enter. A wide key in the last row became a Space, and all others blanks. Write the right ones into `accepted_legends` |
| `guessed-space` | One of those Spaces is short, so it may be another key |
| `angles-lost` | The board is an Alice, or has its rows or its thumb keys drawn in steps, so these keys are probably turned. QMK draws them straight, and so has the layout. For an Alice, take one of those among the [example boards](layouts.md#the-example-boards). For any other board, set `rotation_deg` yourself, or see whether KLE has it |
| `halves-moved` | QMK draws the halves of a split close to each other. The right one has moved, so that there is room for a case round each |
| `no-cap-fits` | A key is smaller or larger than any cap, and was left out |
| `overlapping-keys` | Two keys lie on each other. Fusio does not load such a file: choose another layout of the board, or move or delete one of the two |

## KLE import

| Code | Meaning and remedy |
| --- | --- |
| `not-kle` | The file is neither a download of the editor nor the text of its Raw data tab |
| `no-keys` | It has no keys |
| `misplaced-rotation` | Only the first key of a row can start a rotation |
| `unknown-cap-shape` | A key has an outline that no cap has |
| `mixed-profiles` | The file has Cherry and SA caps. Import them from a file each |
| `angle-on-kit` | A kit has no typing angle. Leave out `--angle` |

These come with a finished import, as `notes`. They say what to look at:

| Code | What was done |
| --- | --- |
| `rows-inferred` | The file names no sculpt rows, so they go by where the keys are |
| `other-profile` | The file is for a profile that Fusio does not have |
| `no-label` `guessed-space` | A key without a label became a blank, or a Space if it is wide and in the last row |
| `literal-label` | A label is no standard legend and stays as text |
| `label-dropped` `script-dropped` `homing-dropped` | Part of a key could not be kept |
| `guessed-step` | A stepped key does not say where its step is |
| `ghost-key` | A ghost key was left out |
| `overlapping-keys` | Two keys lie on each other. Fusio does not load such a file: move or delete one |

## Exports and kit sheets

| Code | Meaning and remedy |
| --- | --- |
| `no-placements` | `--target layout` needs a placement in `keyset.json` |
| `atlas-too-large` | The legends do not fit into one image. Use fewer or smaller ones |
| `missing-build` | Run `fusio blender build` first |
| `path-outside-export` | `build/manifest.json` names a file that is not in its folder. Fusio writes no such thing: build the project again |
| `missing-kit-sheet` | The build has no kits in it. Build the whole project again |
| `missing-render` | A camera has no picture yet. The message has the command |
| `missing-sheet` | `fusio web` needs the final kit sheet. The message has the commands |
| `wrong-proportions` | A picture or an edited overlay has another shape than the camera |
| `unsupported-text` | An edited overlay has text in a way that Fusio does not draw. Turn it into paths |

## Blender

| Code | Meaning and remedy |
| --- | --- |
| `missing-blender` | There is no `blender` on the `PATH` |
| `old-blender` | It is older than 5.3, or than 5.0 with `--octane` |
| `blender-crashed` | Blender itself crashed. Try `--cpu` to see whether it is the graphics card's driver |
| `render-failed` | Cycles could not render the picture, not even on the processor, or OctaneRender could not |
| `missing-octane` | The OctaneRender add-on is not turned on in Blender's preferences, or they were not saved, see [OctaneRender](pictures.md#octanerender) |
| `octane-server-down` | OctaneServer is not running, or went away during the run. Start it, and run the command again |
| `osl-compile-failed` | Octane did not take one of Fusio's shaders. OctaneServer and the add-on have to be of the same version |
| `unfinished` | Blender ended without the file it should have made |
| `export-changed` | Another program wrote to `build/` while Blender was reading it. Run the command again |
| `missing-socket` `invalid-link` | This version of Blender has changed something that the script uses, see [Upgrading Blender](blender.md#upgrading-blender) |
| `unreadable-manifest` `unknown-schema-version` `nothing-to-show` `missing-mesh` | The script got an export that it cannot use. Export again with the version of Fusio that the script is from |
| `unsafe-name` `path-outside-export` | A name or a path in the export, or in its `.blend` file, leads out of the folder that it belongs in. Fusio writes no such thing: export and build again |
| `bad-mesh-file` | A mesh file is not a whole `.glb`, or keeps a part of itself in another file. Export again |
| `internal` | The script failed. The message has the last lines that Blender printed |

Warnings, with which the command goes on:

| Code | Meaning and remedy |
| --- | --- |
| `gpu-failed` | The graphics card gave up, so the processor did the rest. Close other programs that use the card |
| `colours-off` | The rendered colours are further from the palette than they should be, see `build/colour-report.txt`, or `build/colour-report-octane.txt` with `--octane` |
| `no-probes` | No picture shows a colour that could be measured |

If the screen freezes while the graphics card renders, its driver has stopped. That can happen if
the same card drives the screen. Update the driver, close other programs that use the card, and
render one project at a time. `--cpu` avoids the card.

## Run time

| Code | Meaning and remedy |
| --- | --- |
| `io` | A file could not be read or written. The message has the reason of the system |
| `runtime` | Another failure, such as a missing `avifenc`. The message says what to do |
