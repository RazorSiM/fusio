# Fusio Studio

Fusio Studio is a window on a keyset project, for people who would rather see and drag than write
JSON. It works on the same files as the command line: whatever you do is saved by itself, and what
another program or an agent changes in the files shows at once.

It is new, and there is no download yet. With the tools of [Install](install.md#build-it), run
it from this repository:

```sh
cargo run --release -p fusio-ui -- my-keyset
```

Without a project it begins with those that you had open. `Ctrl Z` takes back the last step,
`Ctrl 1` to `Ctrl 4` show the four parts, and the badge at the top lists all
[problems](problems.md) and leads to them.

## Kits and colours

Drag keys on the kit sheet, and see the keyboard below it wear them. The left side has the colours,
the styles and the kits, and the right side has all that a selected key, a kit or the keyset can be.

**Compare** shows [colourways](format.md#colourways) beside each other. *Try Another* begins one that
looks like the one that shows, and from then on a colour that you change is changed there alone. *Use
This One* makes its colours the keyset's own. Those that it had stay as the colourway `earlier`.

## Boards and coverage

The left side has the keyboards of the keyset, the middle one of them with your caps on it, and the
right side what its [placement](layouts.md#placements) says.

**Another keyboard:** look for it by parts of its name, such as `65 ansi`. Fusio's own
[example boards](layouts.md#the-example-boards) come first, then all that
[QMK](layouts.md#importing-from-qmk) knows. A click adds it, with all kits in their order. One of
QMK's becomes a file in `layouts/`, and the right side says what had to be guessed about it. QMK's
keyboards are fetched only when you ask for that.

**What a keyboard lacks:** a seat without a cap has a red line, and one with a cap of another row an
orange one. The pointer over a seat shows what it needs and has. Click one of these to add the cap to
a kit, or to have all missing ones made up in a style. A click on any other seat leads to its key.

**What it is:** its name, the cameras that take its pictures, the kits that dress it and which one is
first, and caps that are from another kit first. The angle and the [case](layouts.md#cases) are in
the layout's file. A built-in keyboard has none: *Copy to layouts/* makes one.

**QMK Audit** says [how many of QMK's keyboards the kits cover](layouts.md#all-keyboards-of-qmk), by
kind of keyboard, and which few caps would win the most. *Add* puts all caps of a step into a kit, and
it is counted again. The keyboards at the bottom lack next to nothing: click one to have it among
yours. *Export JSON Report* writes what `fusio coverage --qmk --json` answers to `coverage.json`.

## Legends and art

**Typography & Scripts** shows every [script](surface.md#options-of-a-kit) and every form of the
modifiers beside the others, with your fonts and colours. The last rows of the second picture are the
chosen kit as it prints now.

- A click on a [font](surface.md#fonts) says what it is for: all legends, or some of the scripts.
  *+ .ttf/.otf* copies one of yours into the project. If a font lacks a character, the caps that need
  it stay blank, and the line below the pictures says so.
- *+ Rule* lets one modifier print [otherwise than the rest](surface.md#words-icons-or-a-mix). Keys
  that say it themselves are in the same list.
- *+ SVG* gives a character or a built-in icon [another shape](surface.md#icons-and-glyphs).
- On the right are the script of the kit and [legends of your own](surface.md#your-own-legends), with
  a cap that shows the one you are working on.

**Novelty SVG Studio** shows a [novelty](surface.md#novelties) on the cap that wears it. The dashed
line is the edge of the printed top. Drag the novelty to move it, or choose where it hangs on the
right, where you also see its inks, where each colour is from, and what is wrong with the file. An
SVG without layers for inks is an icon, which legends of yours can print.

*Export 1:1 Template SVG* saves a file to draw in, for the cap that shows. Keep it in `novelties/`:
each time you save it in Inkscape or another program, the cap follows.

Files that you add are copies, and never replace another one: a name that is taken gets a number.
`Ctrl Z` takes back what a step changed in the keyset, and leaves those files where they are.

## Render studio

[Blender](install.md#optional-programs) takes the pictures. The left side lists what there is to
render, the kit sheet's [cameras](format.md#cameras) and the keyboards, and says of each whether its
picture is up to date. *Render Outdated* takes those that are not, *Render This* only one. You can go
on working meanwhile, and *Stop* ends it at any time: pictures that are done stay.

A kit sheet is seen with its labels, as Blender made it, or as its shadow alone. The wheel leads from
all of a picture to every pixel of it, and back. *Edit Labels* opens the labels in your program for SVG
files, and they show when you come back.

- **Preview** has half the size and is quick. **Final** has the size of the sheet and 16 bits, and takes
  minutes.
- **Colour Check** says how far each plastic is from the colour that you wrote down, as a CIEDE2000
  difference. Below 1 nobody sees it.
- **For the Web** writes the final kit sheets as WebP and AVIF, see
  [pictures](pictures.md#for-the-web).

**Export** counts the caps of each kind and kit, and writes files for other programs: what [another
renderer](export.md) needs into `export/`, and flat [previews](pictures.md#previews) into `previews/`.

## New keysets and imports
