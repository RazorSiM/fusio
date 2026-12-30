# Glossary

Canonical terms used across code, JSON schemas, CLI flags, and documentation.

## Kitting & Products

- **Keyset:** One complete keycap product (`keyset.json`): its profile, colour palette, finishes,
  styles, fonts/overrides, kits, cameras, and optional placements. *(Avoid: set alone, project)*
- **Kit:** A group of keycaps offered together (`kits/<name>.json`), laid out on its own kit
  sheet. *(Avoid: pack, bundle)*
- **Kitting:** The selection of kits in a keyset and which caps belong to each kit. *(Avoid: kit
  list)*
- **Base kit:** The primary kit covering standard boards up to TKL (alphas, modifiers, and
  accents). *(Avoid: main kit, core kit)*
- **Colourway:** A named colour scheme for a keyset (`colourways` in `keyset.json`), or an
  assignment of palette colours to styles by mixing kits. *(Avoid: theme, variant)*
- **Inverted kit:** A kit repeating one style's caps in another style's cap colour (e.g. inverted
  mods or inverted alphas), legends unchanged. *(Avoid: alt kit, reverse kit)*
- **Accent:** A cap in a highlight colour (e.g. Esc, Enter), shared across colourways.
- **Coverage:** Whether a keyset's kits supply a cap that fits every seat of a target keyboard layout,
  in the seat's row. A seat is *as designed* with the keyboard's own legend. With another legend, a cap
  *could fit*.
- **Stand-in:** A cap that could fit: another legend goes there than the keyboard has, such as an Fn in
  place of Lower.

## Cap Geometry & Profiles

- **Profile:** A parametric family of keycap shapes (`cherry` / `CHE`, or `sa`), defined by design
  numbers rather than a static mesh table.
- **Sculpt row (R-row):** Row contour height and top tilt: `R1` (function/number), `R2` (QWERTY),
  `R3` (home), `R4` (bottom/modifiers), plus tall extras `R0` and `R5`. In SA there are only `R1` to
  `R4`, and the bottom row is `R3`.
- **Dish:** The hollow of a cap's top: that of a cylinder (Cherry profile) or of a sphere (SA).
- **Bulge:** How far a wall is out from a straight one half way up. SA caps have it.
- **CapSpec:** Canonical identity of a cap's geometry:
  `<profile> <row> <width>[x<height>]u [shape] [homing] [window]`.
- **Shape:** `plain`, `convex` (spacebars), `stepped` (Caps Lock), `iso` (ISO Enter),
  `big-enter` (Big-Ass Enter), or `releg` (relegendable base + clear snap-on lid).
- **Homing:** Tactile home-key feature: `bar`, `nub`, or `scoop`.
- **Window:** Clear indicator insert set into a slot on the front wall of any cap (material
  slot `1`).
- **Underside:** What a cap is like from below. It is flat and closed, or with `--underside` hollow,
  with stems and ribs.
- **Stem:** The post with a cross in it that holds a cap on its switch. Long caps have two more, for a
  stabiliser.
- **Lining:** The plastic of a doubleshot legend inside a hollow cap, where it covers the walls and
  shows in stripes on the roof.
- **Printed top (`top_rect`):** The printable region of a cap's top dish in millimetres, mapped
  to `[0, 1]²` in canonical UV space.

## Surface, Legends & Materials

- **Legend:** The artwork rendered on a cap's printed top: one or more positioned items (text,
  built-in icon, custom icon, programmatic glyph path, or novelty art).
- **Ink:** One of up to three legend channels (`legend`, `sub`, `sub2`) packed into RGB channels
  of the legend atlas.
- **Process:** How an ink is manufactured and shaded: `doubleshot` (moulded plastic, flush
  with the cap) or `uv-print` (surface ink, matte finish).
- **Finish:** The plastic surface finish of a palette colour: `solid` (textured ABS) or `metallic`
  (ABS with aluminium flakes: a satin sheen, glints and flow lines). Its grain and gloss are those
  of the keyset's profile.
- **Novelty:** Custom 1:1 mm artwork (`novelties/<name>.svg`) with up to three ink layers carrying
  their own hex colours or palette bindings (`data-colour`). *(Avoid: artisan)*
- **Custom icon:** A single-colour vector icon (`icons/<name>.svg` or inline SVG path) tinted by
  the key's style.
- **Atlas (`legends.png`):** Shelf-packed coverage texture containing every unique legend used in a
  build. The manifest says where on it each cap finds its legend.

## Layouts, Placement & Rendering

- **Layout (`layout.json`):** A keyboard's physical key seats: grid coordinates, sizes, rows,
  rotations, and typing angle. Can be written natively, or imported from QMK or KLE JSON.
- **Seat:** One switch position in a keyboard layout waiting to receive a matching cap from a kit.
- **Body:** The solid round a keyboard's keys, which holds their switches and stands on the desk. It
  is made from the layout: what is no key is body. The JSON files and the export call it `case`.
- **Half:** One of the two parts of a split keyboard. Each can have a body of its own.
- **Opening:** A place in a body that is open for keys, down to the plate.
- **Wedge:** What is between keys that are turned and those beside them. Where it is narrow, it is
  part of an opening, and where it is wide, of the body.
- **Island:** A piece of body in an opening, with keys all round, such as the gap of a quarter unit
  between a row and the key beside it.
- **Placement:** A keyboard of the keyset: a layout, and the kits whose caps go on its seats. Also
  the matching of the caps to the seats.
- **Manifest (`manifest.json`):** The resolved, renderer-agnostic handoff file emitted by
  `fusio export` (meshes, transforms, UV rects, material descriptors, cameras, calibration probes).
