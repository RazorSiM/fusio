# For AI agents

How to design a keyset with Fusio for somebody. `fusio guide` prints this page, and with a name one
of the [others](#the-other-pages): for a link to `surface.md`, run `fusio guide surface`.

A keyset is a folder of JSON and SVG files. You write them, and Fusio checks and draws them.

## Settle first

Ask for these, or choose and say what you chose:

- **The keyboard**, because it decides which caps there are. The best answer is its name, if
  [QMK](layouts.md#importing-from-qmk) knows it, or a download from keyboard-layout-editor.com. ISO
  and ANSI boards need different kits.
- **The colours** of letters, modifiers and accents, as `#RRGGBB`. Take a colour that you are given
  as it is: it is what the [cap measures](materials.md#colour).
- **What the caps print**: words or icons on the modifiers, and a script beside the letters or not.

## The steps

```sh
fusio init lantern
fusio kit scaffold iso -o lantern/kits/iso.json
fusio import qmk 60_ansi_tsangan -o lantern/layouts/60.json
fusio import kle board.json --as layout -o lantern/layouts/board.json
fusio validate lantern
fusio preview lantern -o lantern/previews
```

1. **Read** `fusio guide format`, and `fusio guide surface` for all that is printed on caps. They
   have every field with examples, and are shorter than the output of `fusio schema`.
2. **Start from ready-made kits.** `fusio init` makes a project, and `fusio kit scaffold` more kits.
   They have the right sizes, rows and places. List each in `keyset.json` and take out those that
   you do not need. Then change styles and legends.
3. **Add the keyboard as a [placement](layouts.md#placements)** early. From then on `fusio validate`
   also lists the caps that it lacks, and `fusio preview` draws it. If the kits are to fit several
   keyboards, make a placement for each. What it lacks is then the list of keys for an extra kit.
   If they are to fit as many as possible, `fusio coverage lantern --qmk` says [which caps win the
   most](layouts.md#all-keyboards-of-qmk).
   Read the `notes` of an import: they say which legends and rows are a guess.
4. **Validate** until there are no problems. All are listed at once, so fix all before you run it
   again. If a message is not enough, look up its code in `fusio guide problems`.
5. **Preview, and look at the pictures.** Open the PNG files, first `layout_<placement>.png`. Compare
   them with every point of the request and with the [list below](#what-only-the-picture-shows).
   Change the files and go back to step 4 until all of it is right.
6. **Hand over** the folder and the pictures. Say what you chose yourself, and what you did not
   check. A preview is a drawing, and Fusio does not know what a factory can make.

`fusio blender` is only for when somebody asks for renders: it needs Blender, and keeps the graphics
card busy for minutes.

## What only the picture shows

A project can be valid and still be wrong. Look for

- **words among the icons.** With `"mods": "icon"`, a modifier without a built-in icon stays a word,
  such as Home, Delete, Menu or Fn. `fusio list legends` says which have one. For the others, draw
  [an icon](surface.md#icons-and-glyphs) and use it in [a legend](surface.md#your-own-legends) of
  the same name.
- **legends that are hard to read** on their cap, and caps that vanish into the `backdrop`.
- **sublegends of the wrong size.** Those of a kit's `script` have a fixed size. For another one,
  leave out `script` and write [legends](surface.md#your-own-legends) with `base` and `add`. The
  text needs a `family` that has the script, such as `Noto Sans JP`.
- **a homing bar through a sublegend.** On Cherry profile caps, only a kit with a `script` gets
  [scoops](profiles.md#shapes) by itself. With sublegends of your own, set `"homing": "scoop"` on F and J.
- **the same sublegend twice.** With hiragana or katakana, the legends `` ` `` and `ISO \` both print
  ろ or ロ.
- **amber dots and dashed outlines** on a keyboard: a cap from [another row](layouts.md#coverage),
  and a seat without a cap.

## Short answers

- `fusio import qmk` with a board that has several layouts lists them. Take the one that the
  keyboard has, and not `LAYOUT_all`, which has all options at once. If `loads` is `false` in the
  answer, take one of its `layouts_that_load`.
- `fusio coverage` without `--json` lists only what is not as the keyboard was designed. With it,
  every seat is listed. With `--qmk --json` it is over a megabyte, with every keyboard: take the
  fields that you need.
- `fusio list legends` has some 200 lines. Search it for the key that you need.
- `fusio cap template` writes an SVG that explains in a comment how to draw on it.

## The other pages

| Page | What is in it |
| --- | --- |
| [Project files](format.md) | the folder, and every field of `keyset.json` and the kits |
| [Legends, icons and novelties](surface.md) | what a cap prints: scripts, fonts, your own artwork |
| [Keyboards](layouts.md) | layout files, imports from QMK and KLE, coverage, placements, cases |
| [Profiles, caps and meshes](profiles.md) | rows, sizes, shapes, homing marks, mesh files |
| [Materials and colour](materials.md) | metallic plastics, inks, what each output shows |
| [Problems](problems.md) | every code, and what to do about it |
| [Command line](cli.md) | every option, exit codes, what `--json` answers |
| [Pictures](pictures.md) | previews, renders with Blender, kit sheets, files for the web |
| [Your first keyset](getting-started.md) | the same way in small steps, for people |
| [The export](export.md) | meshes, legend atlas and manifest for any renderer |
| [The Blender scripts](blender.md) | the Cycles and OctaneRender scripts on their own |
| [The Rust library](library.md) | examples for `fusio-core` |
| [Install](install.md) | downloads, Nix, building it, and the optional programs |
| [Glossary](glossary.md) | what the words mean |
