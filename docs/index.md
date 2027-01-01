---
layout: home
title: Design keycaps in plain text
markdownStyles: false
---

<Desk />

<section class="show">
<div>

## Or see it and drag it

Fusio Studio is a window on the same files, for Linux, Windows and macOS. Drag a colour, and every
cap follows. Look for a keyboard, and add the caps that it lacks with a click.

[Fusio Studio, with two films](studio.md)

</div>
<div class="pictures">

<Loop title="Fusio Studio: a colour is dragged through the rainbow while the caps follow, then the keyboard is rendered" />

</div>
</section>

<section class="show">
<div>

## It says what is missing

Give Fusio the layout of a keyboard, and it tells which caps your kits lack, by row and size. Boards
of nineteen common shapes are built in. Others come from QMK by their name, from KLE downloads or a
short file of your own.

[How coverage works](layouts.md#coverage) and [the boards that are built in](layouts.md#the-example-boards)

</div>
<div class="pictures">

![A keyboard with letters and a few modifiers. The empty seats name the legend and the cap they need](images/coverage.webp)

</div>
</section>

<section class="show">
<div>

## Print what you like

Latin, Cyrillic, Greek, hiragana, katakana and hangul are built in, with icons for the modifiers.
Your own words, fonts and drawings go on a cap in up to three inks.

[Legends, icons and novelties](surface.md)

</div>
<div class="pictures">

![Q to Y with hiragana, katakana, hangul, Cyrillic and Greek letters beside the Latin ones](images/scripts.webp)

![Tab, Caps Lock, Shift, Control, Alt, Backspace and Enter in three rows: as words, as icons, and with both](images/forms.webp)

</div>
</section>

<section class="show">
<div>

## Real caps, not boxes

Every cap has the sculpted rows of the Cherry or the SA profile, with spacebars, stepped caps, ISO
Enters and homing marks. Take the meshes as `.glb`, `.obj` or `.stl`.

[Profiles, caps and meshes](profiles.md)

</div>
<div class="pictures">

![Ten caps with their names on them: plain, convex, stepped, relegendable, ISO Enter and Big Enter, then a bar, a nub, a scoop and a window](images/shapes.webp)

![Five caps: solid cream, metallic copper, metallic blue, one with a doubleshot legend and one with a UV printed legend](images/plastics.webp)

</div>
</section>

<section class="show wide">
<div>

## From the first sketch to the kit sheet

Previews take less than a second, so you can design with them. When you are happy, Blender renders
the same files with measured colours, and Fusio finishes them as a labelled kit sheet.

[All about pictures](pictures.md)

</div>
<div class="pictures">

![The kit sheet of the demo keyset, with the rows and sizes of its caps](images/kit-sheet.webp)

</div>
</section>

<section class="show">
<div>

## Start with four lines

Fusio is free software under the Apache License 2.0: one program, and a library for Rust.
[Install it](install.md), then follow [Your first keyset](getting-started.md).

</div>
<div>

```sh
fusio init my-keyset
fusio validate my-keyset
fusio preview my-keyset -o my-keyset/previews
fusio coverage my-keyset --layout example:hhkb-7u
```

</div>
</section>
