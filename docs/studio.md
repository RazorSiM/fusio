# Fusio Studio

Fusio Studio is a window on a keyset project, for people who would rather see and drag than write
JSON. It works on the same files as the command line: whatever you do is saved by itself, and what
another program or an agent changes in the files shows at once.

<Film name="fusio-studio" title="Film, 82 seconds: a tour of Fusio Studio, from a new keyset to its render" />

[Install](install.md#download) has it for Linux, Windows and macOS. Name a project behind it to open
that: `fusio-studio my-keyset`. To build it, you need Rust 1.92 or newer and the tools of
[Install](install.md#build-it):

```sh
cargo run --release -p fusio-ui -- my-keyset
```

Without a project it begins with those that you had open. `Ctrl N` begins a new one, `Ctrl O`
opens another, and `Ctrl K` inside any project opens the command palette to find actions on the
current selection, views, keyboards, and docs (including everyday synonyms such as *korean*, *body*,
or *fill*). `Ctrl Z` takes back the last step, `Ctrl 1` to `Ctrl 4` show the four parts, and the
badge at the top lists all [problems](problems.md) and leads to them. Hovering *Undo* and *Redo*
shows the exact step label. On the Projects Hub, the *Local Toolchain* card opens Settings, valid
recent cards offer *Open folder* and *Forget ×*, and Settings includes a native *Browse…* picker and
*Auto (PATH)* reset for Blender. A project opens as you left it, in the same part and at the same
place. Fusio's cache folder has that, and your project does not. On a Mac, press `Cmd` wherever
these pages say `Ctrl`.

## Kits and colours

Select keys on the kit sheet, and see the keyboard below it wear them. The left side has the
colourways, the palette, the styles and the kits, and the right side has all that a selected key,
group, case, kit, colour, style or the keyset can be. The square before a kit hides it on the sheet,
to have the others for yourself. Nothing else changes.

- **Select and Arrange modes:** the kit sheet defaults to **Select** mode — dragging anywhere (even
  starting on a cap) draws a selection box picking caps whose centres lie inside, and arrow keys step
  selection to the nearest neighbour. Switch to **Arrange** mode to drag caps on the sheet (with
  optional grid snap) or nudge them with arrow keys. Kit headers and subtle frames remain visible
  even at Fit zoom, and sheet-only controls hide automatically in **Keyboard** view.
- **Group chips and `+ Cap`:** chips above the sheet (*Alphas*, *Numbers*, *Punctuation*,
  *Modifiers*, *Spacebars*, *F row*, *Numpad*, *All*) select functional groups by legend (`Shift` adds). Click
  *+ Cap* to add a cap from ranked missing-cap, international ISO legend, `key:` stacked/AltGr, or
  usual-size suggestions with `Enter`.
- **Click colour or style to apply:** when caps are selected, choose *Caps* or *Letters* above the
  palette and click a colour or style to apply it in one `Ctrl Z` step (hovering previews it live,
  matching styles are reused or split cleanly per colourway, unused styles are pruned, and *Edit*
  still opens the docked editor). Colour and Style editors always dock in the right inspector column
  with a live WCAG 2.1 legend contrast check and one-click high-contrast fix.
- **Prints, inline typing and 1-char-per-cap paste:** the Inspector's unified *Prints* block lets you
  switch selected caps (or a whole kit) between Latin, Hangul, Hiragana, Katakana, Cyrillic, Greek,
  modifier forms (*Word*, *Icon*, *Both*), *Your own*, or *Blank* — keeping Latin beside the script
  or replacing it — without breaking layout coverage. Double-click any cap on the sheet to type its
  legend inline (`Enter` commits, `Tab` jumps to the next cap, `Escape` cancels; bundled or project
  fonts covering the characters are chosen automatically). With multiple caps selected, *Your own*
  splits typed or pasted text one grapheme cluster per cap across the selection in reading order as
  one `Ctrl Z` step.
- **Right-click menu and keyboard preview:** right-click caps on the sheet (without dragging to pan)
  for *Print*, *Style*, *Keep Only*, *Select the Same*, *Move to Kit*, *Duplicate* and *Delete*.
  Click any cap on the Live Keyboard Preview to select its key on the sheet, or click the keyboard
  case (or *Case* pill) to open the Case Inspector and recolour the placement's case directly in
  `keyset.json` without copying built-in layouts.
- **Organising kits:** *+ Empty* adds an empty kit, and arrows beside each kit change kit priority.
  When caps are selected, drag or click any other kit row (or *+ Drop N caps here to create a new
  kit*), use the floating selection bar, or change *Belongs to Kit* in the Inspector to move them as
  one `Ctrl Z` step with automatic packing, optional source-row tidying, live per-board coverage
  impact, and automatic placement wiring.
- **Isolate by board:** when a keyset has multiple keyboards, chips in the toolbar (*All*, *Shared
  core*, `<board>-only`) isolate caps by board usage and dim the rest so board-exclusive caps can be
  extracted into an add-on kit in two clicks.
- **+ Add Kit (From Boards | Regional ISO | Presets):** click *+ Add Kit* (or *+ ISO*) beside the
  kits (or search `Ctrl K`) to open the unified three-tab kit builder:
  - *From Boards:* pick any mix of curated boards across 9 families with search, filter by functional
    category (*Alphas*, *Mods*, *Spacebars*, *Numpad*), toggle *Don't duplicate* vs *Duplicate*,
    optionally apply a style override or ISO locale, and choose whether to create a new kit or
    append into an existing one (with optional board placements).
  - *Regional ISO:* pick quick bundles (*NorDeUK*, *NorDe*, *Nordic*, *Euro*, *ISO Basics*),
    multi-select any of the 18 built-in European locales with live `+N / M shared` counts, or click
    *+ Custom Locale…* to map physical ISO seats (`R1`–`R4`) with built-in, `key:`, or `text:`
    legends saved to `locales/<name>.json`. Choose *Add-on kit* or *Full ISO board*, physical ISO
    modifiers (*None* / *Basic* / *Both*), destination (*New kit* or *Append into* an existing kit),
    and optional localized *TKL ISO* board placements in one `Ctrl Z` step.
  - *Presets:* add any of the 8 modular starter kits, defaulting to *Don't duplicate (only missing)*
    with a switch for *Duplicate (full standalone)* and the shared destination picker.

**Colourways** (always visible in the left sidebar and toolbar) shows
[colourways](format.md#colourways) beside each other. *Try Another* begins one that looks like the
one that shows, and from then on a colour that you change is changed there alone, with one-click
revert back to `default` per overridden colour, style or backdrop. *Use This One* makes its colours
the keyset's own. Those that it had stay as the colourway `earlier`.

## Boards and coverage

The left side has the keyboards of the keyset, the middle one of them with your caps on it, and the
right side what its [placement](layouts.md#placements) says.

**Another keyboard:** look for it by parts of its name, such as `65 ansi`; matching built-in
keyboards appear directly below the search box. All 64 curated
[example boards](layouts.md#the-example-boards) appear grouped into 9 families with no search needed.
A click adds one, with all kits in their order. *+ Import KLE* opens the
[import](#new-keysets-and-imports), which shows a KLE keyboard or kit before you take it.

**What a keyboard lacks:** when a newly added keyboard needs more caps, one decision card asks where
all of its unique missing caps should go — into a new add-on kit, packed into an existing kit, or
made up as preview fill — as a single `Ctrl Z` step, while showing the new caps dashed on the
keyboard beforehand. All missing caps of one keyboard count as one entry in the problems list and in
Render Studio (while `fusio validate` still reports each). Click *Choose for Each Cap* to inspect
seats individually: a line round a seat says that it does not have the cap that the keyboard was
designed with. How a seat fares is what [`fusio coverage`](layouts.md#coverage) says about it. The
interactive filter bar below the keyboard counts each status (*As designed*, *Could fit*, *Wrong
row*, *Missing*) — click any pill to highlight only those seats on the board (`Escape` clears) — and
offers *Fix all* to resolve lacking seats in one `Ctrl Z` step.

| Line | What it means |
| --- | --- |
| none | As designed, or made up in the style that the placement names. |
| blue | [Could fit](layouts.md#which-legends-could-fit): the cap has another legend than the keyboard. |
| orange | Wrong row: the right legend, sculpted for another row. It does not count. |
| red | Missing: no kit has a cap that could go there. |

A dashed line says that pictures have something else there, or nothing: they only take [legends that the
layout accepts](layouts.md#what-pictures-show), fill as many seats as they can with these, and follow the
swaps of the placement. It is green if the right cap is in the kits but not in pictures.

Click a seat with a line, or with a made-up cap, to see a three-row Seat Diff (*Seat needs*, *In
kits* / *Stand-in*, *In render*) and direct actions. *Add* puts the right cap into the target kit.
*Put the End There* has the layout accept that legend, if pictures show the cap then (saving a local
copy in `layouts/` for built-in keyboards). Missing caps can also be made up in a style, all at
once. A click on any other seat leads to its key. The pointer over a seat shows what it needs, what
fits it and what pictures show.

**What it is:** its name, its **Locale / Language** (any built-in ISO locale or project
`locales/*.json` file, immediately localizing coverage, live 2D previews, and one-click *Resolve
All…*), the cameras that take its pictures, the kits that dress it and which one is first, and caps
that are from another kit first. Click *Case Colour* on any keyboard — including built-in ones — to
pick a palette swatch for `Placement.case` directly in `keyset.json` without copying the layout. The
typing angle and split geometry live in the layout's file (*Copy to layouts/* creates a local copy of
a built-in keyboard). *Delete* sits at the bottom of the inspector away from the name field.

**Compatibility Audit** says [how many built-in curated keyboards the kits fit](layouts.md#all-built-in-keyboards),
offline and instantaneously, as designed or with other legends, for all of them and by kind of
keyboard. Use the filter strip at the top to toggle individual kits, switch between *Base only* and
*All* kits, or pick an *ISO LOCALE* (a single built-in locale, multi-region bundle, or custom
`locales/*.json`) to localize physical ISO boards synchronously. Click any bar in *By Kind of
Keyboard* to expand an inline family drilldown showing its top blocking cap, near-miss boards, and
passing samples. There are two lists of caps to add: *For More Keyboards to Fit* (step by step) and
*For More Keys as Designed* (legends most often replaced by stand-ins). Choose any existing kit or
*+ New kit* in *Caps go to* — a click adds the caps in one `Ctrl Z` step and recounts. Near-miss
pills at the bottom preview the exact missing cap(s) before you click to add the board (with its
matching locale when an ISO locale filter is active). *Export JSON Report* writes what
`fusio coverage --all --json` answers to `coverage.json`.

## Legends and art

**Typography & Scripts** shows every [script](surface.md#options-of-a-kit) and every form of the
modifiers beside the others, with your fonts and colours. The last rows of the second picture are the
chosen kit as it prints now.

- A click on a [font](surface.md#fonts) says what it is for: all legends, or some of the scripts.
  Scripts that a font has zero glyph coverage for are disabled so a Latin-only font cannot be
  assigned to Kana, Hangul or Cyrillic by mistake. *+ .ttf/.otf* copies one of yours into the
  project. If a file explicitly references a font lacking a character, the caps that need it stay
  blank, and the line below the pictures says so.
- *+ Rule* lets one modifier print [otherwise than the rest](surface.md#words-icons-or-a-mix). Keys
  that say it themselves are in the same list. A key that gets a legend without an icon says it no
  more.
- *+ SVG* gives a character or a built-in icon [another shape](surface.md#icons-and-glyphs).
- On the right are the script and modifier rules of the chosen kit.

**Custom Legends** opens a full-stage cap canvas for [legends of your own](surface.md#your-own-legends).
Drag text or icon items directly on the cap (snapped to 0.25 mm as one `Ctrl Z` step), click any of
the nine visual 3×3 anchor dots on the stage or in the inspector, apply the legend with the
searchable key picker, and expand *Advanced margins & font override* only when needed.

**Novelty SVG Studio** shows a [novelty](surface.md#novelties) on the cap that wears it. The dashed
line is the edge of the printed top. Drag the novelty to move it, use *Center* in the toolbar to
reset it to the middle (`[0, 0]`), click *Open SVG* to edit project artwork externally, or choose
where it hangs with the visual 3×3 anchor dots on the right — where you also see its inks, where
each colour is from, and what is wrong with the file. A searchable key picker applies the novelty to
any key in one `Ctrl Z` step. An SVG without layers for inks is an icon, which legends of yours can
print.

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
  [pictures](pictures.md#for-the-web). *Build WebP + AVIF Files* stays disabled until at least one
  **Final · 16-bit** kit sheet has been rendered (with a quick link to switch to Final quality). It
  reads the renders, so it waits while Blender takes some, and Blender waits for it.
- **Missing Blender & blockers:** when Blender is not configured, the viewer offers *Locate Blender…*
  (opening Settings) and *Export 2D Previews*. Missing caps and validation errors collapse into
  compact cards in the left queue linking straight to Boards & Coverage or Problems.

**Export** counts the caps of each kind and kit in a spaced BOM table with *Copy CSV* and *Save
bom.csv*, and writes files for other programs: what [another renderer](export.md) needs into
`export/`, flat [previews](pictures.md#previews) into `previews/`, and WebP/AVIF sheets once a Final
16-bit render exists.

## New keysets and imports

This film makes a keyset from the first click to the render, in seven steps. It is the beginning of
[Disc Two](https://disc2.raz.wtf), which has more kits and drawings by now.

<Film name="making-of" title="Film, 2 minutes: making the keyset Disc Two from scratch, in seven steps" />

*New Keyset Project* on the first screen defaults to **Pick Keyboards**: browse Featured boards,
filter by any of the 9 families, or search all 64 curated
[example boards](layouts.md#the-example-boards) your set should fit, optionally pick any **ISO /
Languages** bundles or locales (*NorDeUK*, *UK*, *DE*, *FR*, *IT*, …), and Fusio builds deduplicated
kits with zero duplicate alphas or modifiers — either as *One Base Kit* or *Base + add-on kits* —
with live delta cap counts and localized board previews. Switch to *Pick Raw Kit Presets* to choose
[ready-made kits](cli.md#fusio-kit-scaffold) directly. Whatever you choose, `fusio validate` finds
nothing wrong with the new project.

A line says how many built-in curated keyboards the kits fit, by the rules of
[`fusio coverage --all`](layouts.md#all-built-in-keyboards).

The project gets a folder of its own, called after the keyset. With *Git repository*, it is one, and
Git leaves `build/` and `renders/` alone. The first commit is yours. With *JSON Schema links*, the
project has the [schemas](format.md#rules-for-all-files), so that editors complete its files.

**Import from the first screen** (*Import KLE / KLE-NG*) asks where the import goes first: **A new
keyset** (selected by default), one of your recent projects, or *Another Folder…*. Toggle *Its caps,
as a kit*, *Its seats, as a keyboard*, or both together from one file. Cancelling leaves the first
screen untouched and creates no files.

**+ Import KLE** beside the keyboards, or `Ctrl I`, takes a keyboard, a kit, or both from a
downloaded KLE / KLE-NG file or the text of its Raw data tab into the project that is open, in one
`Ctrl Z` step. You can also drop the file on the window, but not on Wayland. See
[Importing from KLE](layouts.md#importing-from-kle).

Before anything changes, you see the keyboard with your caps on it, or the kit in its colours, and
[notes](problems.md#kle-import) say what was guessed or left out. A kit brings its colours and styles.
Those that the keyset has already are used, and one that only has the same name gets another, so
nothing that is there changes. The kit goes below the others on the sheet.

One step back takes all of an import away again, also the new file, unless somebody has changed that
since.
