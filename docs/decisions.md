# Design decisions

Why Fusio is the way it is. If you want to change one of these, start by changing this page.

## What it is for

Fusio is for designing keysets: to see them early, to know which keyboards they fit, and to hand
them on to any renderer. Two kinds of users count the same: people at a terminal, and programs or AI
agents that write the files and read the answers.

## The project is text

A keyset is a folder of JSON and SVG files, not a database or a document of some program. Text can
be compared, reviewed, generated and kept in git.

The JSON formats are Fusio's own, and are generated as JSON Schemas from the Rust types that read
them, so the two cannot differ. An unknown field is an error. Otherwise a typing mistake would only
show in a finished picture.

Files of keyboard-layout-editor and boards of QMK can be imported, but are not formats to work in:
they have no place for styles, kits, inks or sculpt rows.

## A window is optional, and works on the same files

Fusio Studio is a window for people who would rather see and drag than write JSON. It opens the same
folder, uses the same library, and saves nothing that `fusio` cannot read. So an agent and a person
can work on one project at the same time, and nobody has to choose a side.

`fusio` stays a program without a window. Everything that a keyset can have can be written by hand
and checked at a terminal, and the Studio is never needed for it. It is a program of its own, so that
nobody who wants only the commands has to install what a window takes.

It is for keysets. Deskmats, cables and whole desks are not, and there is no format for them.

## All problems at once, with codes

A check that stops at the first mistake makes people and agents go in circles. So Fusio reads on
after a problem and lists all of them, each with its file, place, a code that never changes and a
message for people. Exit codes tell a wrong input (2) from a failure at run time (1).

## One program, and fast

Fusio is one program in Rust, without a runtime, a server or system fonts. A check takes
milliseconds and a preview less than a second, because a design is tried many times. The same input
gives the same bytes on any number of processor cores, so results can be compared and cached.

## The guide is in the program

An agent often has the program and nothing else, so `fusio guide` prints the documents. They are the
files in `docs/`, built in, so they are always those of its version. The skill in `skills/fusio/`
only says when to run it: a skill with a guide of its own would be out of date after the next
release.

There is no MCP server, because every agent can run a program and read JSON. Fusio does not install
the skill by itself either. The folders of other programs are theirs, and they change.

## Previews without a renderer

`fusio preview` draws caps from their real outlines in 2D. Most questions about a keyset, such as
colours, legends and coverage, do not need a rendered picture, and should not need Blender.

## Caps are made from numbers

A profile is a table of design numbers and rules, and every cap is computed from them. There are no
mesh files to keep, any width works, and a cap can be exact: normals and texture coordinates come
from the formula and not from the triangles. Caps of several parts are joined by
[Manifold](https://github.com/elalish/manifold), whose results are always closed solids.

A dish is a polynomial across a cylindrical top, or a true sphere. A tilted sphere is the same sphere
moved, so one radius makes all rows of the SA profile. On a longer cap that sphere is stretched to the
top and not enlarged, because photographs show wide caps that are no deeper than narrow ones.

SA's rows, walls, edges and spacebar are measured from the maker's drawing of the family, which is to
scale, and the sizes of its legends from photographs of caps. A test compares the caps with the
drawing. It has no ledge, window, homing mark, Big-Ass Enter or relegendable cap to measure, so those
are Fusio's own design.

The caps are for pictures and animations, not for making them. By default they have a flat
underside, because no picture of Fusio's shows one. Whoever turns caps over asks for `--underside`
and gets a hollow with stems and ribs:

- **It is made and not cut.** The builder of the outside also makes the inside, so a cap of quads
  stays one, and its outside does not change. Cutting would leave several times the faces, and
  slivers among them. Only caps that are cut anyway, such as one with a window, are cut inside too.
- **Stems and ribs are solids of their own** that reach into the cap. Nobody sees the joint, and
  fusing them would cost the quads.
- **The plastics inside are a mask in the legend atlas** and not parts of the mesh. A style can
  change without a new mesh, and a renderer that prints legends has nearly all it needs.

## A profile is more than a shape

Caps of a profile look right only with the legends and the rows that people know on them. So the
profile also says where standard legends are, in which face, which homing F and J have, and that the
bottom row of SA is usually an R3. A keyset that wants something else says so itself.

All kits of a keyset have its profile. SA caps are much taller than Cherry ones, so nobody puts both on
one keyboard, and a kit of the other profile is far more likely a mistake.

Makers do not agree on that row, so a keyset has a setting for it. It is not in the layout, because a
keyboard is the same whatever caps are on it. Fusio finds the bottom row by where the keys are, and so
a layout that was written for other caps is good as well.

A row that a profile does not have is an error. The nearest one would fit, but nobody would notice
that it is not what was asked for.

## Legends are drawn from fonts when they are needed

There are no ready-made legend pictures in the repository that could get out of date. Fusio reads
the outlines from the fonts itself and draws all legends into one image, in milliseconds. A font of
yours, another shape for one character or artwork in three inks go the same way.

A character that a font lacks is an error. A font that quietly stands in for another is a mistake
that nobody sees before the caps are made.

A key's `legend` stays its identity for coverage even when `prints` changes what is printed on the
cap (a different script or literal text with its own `family`). That way decorative or multi-script
caps still cover their keyboard seats without lying about which key they are.

## Colours are what you would measure

A palette colour is what a cap's top measures under white light, not a value to try out in a shader.
The Blender backends check this: they measure each render against the palette and calibrate their
lights. The differences have to stay within a mean of 0.6 and a maximum of 1.0 (CIEDE2000), where
people begin to see them.

## Cameras of a keyboard have names

A placement chooses one or several of a few cameras, not two angles. The lights do not move with the camera, so
an angle can put a glare on the caps or hide their legends. Each of the named ones was looked at in
a render first. `right` stays the usual one, so that pictures of older keysets do not change.

## The grain is the shape of the real one

The grain is domes of three sizes that meet in creases, with no flat ground between them, because
that is what a macro photograph of moulded caps shows. Single bumps on flat ground shade the other
way round. The top's numbers are fitted to photographs of one set in low sun; the walls are judged
by eye. Light travels inside the plastic, because legends looked as rough as the caps round them
without it. The Cycles script uses Burley's method for that, because Blender's default one darkens
the palette; the Octane script wires the subsurface inputs and leaves their weight at zero until
its random-walk scatter is calibrated.

Each profile has numbers of its own, because their moulds differ: with Cherry's grain, SA caps looked
like sandpaper in a hard light. The gloss of SA's tops comes from photographs. Its dish is a sphere of
a known radius, so the width of a lamp's highlight in it says how rough the plastic is, and a render
measured the same way has to agree. The size of its grain is measured too, while its depth, the walls
and the joint round the legends are judged by eye. A keyset cannot choose another plastic than its
profile's: it says which caps they are, not how to render them.

## Any renderer, and thin backends for Blender

The core knows no renderer. It exports standard `.glb` files, an image and a manifest with
everything resolved. The Blender backends (`fusio_cycles.py` and `fusio_octane.py`, sharing
`fusio_common.py`) read only these files, import nothing of Fusio and add no cap geometry (Octane
copies each cap's mesh only to attach its UV layers). There is no Blender add-on, because those
break with every new version of its interface.

## Metallic plastic has a light of its own

Metal shows what it mirrors. The suns of Fusio's normal light cannot be seen in any plastic, because
colours are measured without gloss, so metal would have nothing to mirror and look like grey stone.
More lamps would wash out the solid caps beside it. So the shader of metallic plastic works out the
image of an arch of light on its left, which only that plastic mirrors. No front wall mirrors the
arch, so front walls go dark, as they do in photographs.

What the arch does in a top is divided by what it does in a level one seen from the same side. So tops
are as bright from every camera of a keyboard, and the palette's colour is that of the top with its
sheen. The colour check measures metallic caps without their sheen first, like solid ones, and then
with it.

The numbers of the plastic were found by rebuilding photographs of grey and of gold caps: their
cameras from the corners of the caps, and their light from what the caps show. The photographs do not
settle how much of the light is sheen, as anything from three quarters up fits.

Flow lines come from the core and not from the shader, because they depend on the legend: the melt
parts round it. A cap's name decides for the chance in them, so a cap looks the same on the kit sheet
and on a keyboard.

Octane has no properties of objects, so its script writes the marks of all caps of a style into the
code of their shader. Its sheen needs a constant more to be as bright as in Cycles. There, a cap's
neighbours shade the arch and mirror its sheen, and in Octane they do not: seen from the left, side
walls are brighter in it.

## Bring your own keyboard

Keyboards are files of yours or imports. The examples in the repository are standard layouts, one for
each common shape, so that a first look needs no file and no network. A longer list would only repeat
what the import from QMK has.

All that a file has to say is where the keys are, and every keyboard gets a case made round them.
People judge a keyset on a keyboard, and caps that hang in the air look like none. Nobody should
have to draw a case for that, so there is one without asking, and `"case": false` for those who want
none.

The case is an original design made from numbers in the code. Models of other people's keyboards
would bring their licences and mistakes with them.

## Keyboards by name come from QMK

Most people know what their keyboard is called and have no drawing of it. QMK's repository has the
layouts of some 3,000 boards, and default keymaps that tell what the keys are.

- **Nothing of QMK is in Fusio's repository or program.** It is under the GPL, and Fusio is not. It
  also changes every week. So whoever wants a board gets it from QMK, and the answer says of which
  day it is.
- **The whole archive is fetched, once.** It is one file of about 15 MB. What a board is stands in
  several files in several folders, close names can only be found among all of them, and `fusio
  coverage --qmk` looks at all boards at once. With the archive that takes no more requests, works
  without a network, and does not hang on a service that may change or go away. It is kept as it
  came, and is never unpacked to disk.
- **curl fetches it.** Fusio needs the network for this one file only. A client of its own would
  bring a TLS library, certificates and proxies into a program that otherwise never speaks to
  anybody. curl is there on nearly every system and knows its proxies, and without it the file can
  be downloaded by hand.
- **It is somebody else's data.** Keymaps are programs in C. Fusio reads them as text and runs
  nothing.

## Neutral words

Profiles, plastics and rows have neutral names: Cherry profile, SA profile, textured ABS, `R1` to
`R4`. The
[glossary](glossary.md) has the words that code, files and documents use.

## Licences

The code is under the Apache License 2.0. It is a free licence with a grant of patents, keeps the
name Fusio out of the grant, asks others to pass on the [NOTICE](../NOTICE), and goes together with
version 3 of the GPL, which matters for a script that runs in Blender. The bundled fonts are under
the SIL Open Font License 1.1 or the MIT License, both of which allow building them into a program.
Everything in the repository is original or under a free licence.

## One file to download

A release has each of the two programs for Linux, Windows and macOS as one file with everything in
it, because a designer should not need a compiler. The Linux ones are built against an old glibc, the
Windows ones have Microsoft's libraries inside, and the Mac ones are built for macOS 14, so all run
on systems that are not up to date. Macs with an Intel processor have none: Apple makes no more of
them. The fonts are plain files in the repository and not in Git LFS. GitHub leaves LFS files out of
the archives that Nix downloads, and 31 MB are little enough.

## Left out on purpose

- **Bindings for Python or the web.** Any language can run a program and read JSON. They can be
  added if somebody needs them.
- **Staged photographs**, with desk mats, dust, or film grain. Renders are to show the caps.
- **Caps for manufacture.** See above.
