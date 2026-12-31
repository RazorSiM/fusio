# Your first keyset

From an empty folder to a keyset with your own colours, two kits and a keyboard that wears it. You
need the [`fusio` program](install.md), and no Blender.

## Start a project

```sh
fusio init my-keyset
fusio preview my-keyset -o my-keyset/previews
```

`my-keyset` now has a `keyset.json` with colours and styles, and a `kits/base.json` with the keys of
one kit. Open `my-keyset/previews/kit_base.png` and keep it open: most viewers show the new picture
when you preview again.

![A kit for a 60% keyboard with cream letters and blue-green modifiers](images/step-1.webp)

`fusio init my-keyset --template tkl` would start with a tenkeyless kit and a numpad instead.

## Change the colours

`palette` in `keyset.json` names the colours, and `styles` says which of them a cap and its legends
have. Give `Lagoon`, the colour of the modifiers, another value:

```json my-keyset/keyset.json
{
  "palette": {"Lagoon": "#6B4A5E"}
}
```

Here and below, a snippet shows only what changes in a file. The rest stays as it is. Look at it
again:

```sh
fusio preview my-keyset -o my-keyset/previews
```

![The kit with plum modifiers](images/step-2.webp)

## Find mistakes

Every command checks the whole project first and lists all problems at once. `fusio validate` does
nothing else:

```sh
fusio validate my-keyset
```

With `"style": "alhpa"` on a key it would say:

```text
error: 1 problem
  kits/base.json: keys[1].style: unknown style 'alhpa': did you mean 'alpha'? [unknown-style]
```

[Problems](problems.md) has all the codes and what to do about them.

## Print icons

A kit says how its standard legends print. This gives all modifiers their icons:

```json my-keyset/kits/base.json
{
  "legends": {"mods": "icon"}
}
```

```sh
fusio preview my-keyset -o my-keyset/previews
```

![The same kit with icons on its modifiers](images/step-3.webp)

A kit can also [mix words and icons](surface.md#words-icons-or-a-mix).

Scripts such as hiragana, your own legends, fonts and artwork are in
[Legends, icons and novelties](surface.md).

## Add a kit

`fusio kit scaffold` writes ready-made kits. Get a numpad:

```sh
fusio kit scaffold numpad -o my-keyset/kits/numpad.json
```

A kit is part of the keyset once `keyset.json` lists it. `at` is where its top left corner goes on
the kit sheet, in units: here half a unit to the right of the base kit, which is 15 units wide. Add
it after the entry of `base`:

```json my-keyset/keyset.json
{
  "kits": [{"kit": "numpad", "at": [15.5, 0]}]
}
```

```sh
fusio preview my-keyset -o my-keyset/previews
```

Now there is also a `kits.png` with both kits:

![The base kit with the numpad to its right](images/step-4.webp)

## Put it on a keyboard

Does the keyset have the right cap for every switch of a keyboard?

```sh
fusio coverage my-keyset --layout example:hhkb-7u
```

```text
HHKB 7u: all 60 seats as designed.
```

`example:hhkb-7u` is one of the [boards built into Fusio](layouts.md#the-example-boards). Any other
keyboard needs a layout file. If QMK knows the board, `fusio import qmk` writes one by its name, and
[Keyboards](layouts.md) has the other ways. `fusio coverage my-keyset --qmk` says [how many of all
keyboards that QMK knows](layouts.md#all-keyboards-of-qmk) the kits fit, and which caps would win the
most.

A placement makes a keyboard part of the keyset, so that previews and exports have it too:

```json my-keyset/keyset.json
{
  "placements": {
    "desk": {"layout": "example:hhkb-7u", "kits": ["base"]}
  }
}
```

```sh
fusio preview my-keyset -o my-keyset/previews
```

That adds `layout_desk.png`:

![The keyboard wearing the caps of the base kit](images/step-5.webp)

## Take it further

```sh
fusio export my-keyset -o my-keyset/build
```

This writes the meshes, a picture of all legends and a manifest, for [any renderer](export.md). With
Blender installed, two commands get you finished [pictures](pictures.md):

```sh
fusio blender render my-keyset --preset final
fusio sheet my-keyset
```

`examples/demo` in the repository is a larger keyset to learn from. It has six kits, Japanese
sublegends, a novelty, a metallic colour and a keyboard.
