# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 Fusio Contributors
"""Colour-true Cycles renders of a keyset, from the folder that `fusio export` writes.

It runs inside Blender, headless, and needs nothing but this file, `fusio_common.py` beside it, and
the export:

    blender -b --factory-startup --python-exit-code 1 -P fusio_cycles.py -- build EXPORT
    blender -b --factory-startup --python-exit-code 1 -P fusio_cycles.py -- render BLEND -o DIR

`build` reads EXPORT/manifest.json with the meshes and the legend atlas next to it. It writes
EXPORT/<slug>.blend, which holds all of it, and EXPORT/colour-report.txt, unless there is no kit
sheet to measure colours on or --no-colour-check skips that. `render` writes to DIR, for each
--camera NAME of the kit sheet, <slug>_<camera>_<preset>.png and, with only the shadows,
<slug>_<camera>_shadow_<preset>.png. For each --placement NAME it writes the picture of the
keyboard, <slug>_layout_<placement>_<preset>.png, or one from each of its cameras if it has several,
<slug>_layout_<placement>_<camera>_<preset>.png. Without either option it takes all pictures. The
preset is `preview` (8 bits, half size) or `final` (16 bits, full size); --samples N overrides its
own number of samples. Shadows take a quarter of them.

Both render on the graphics card if Cycles knows one. With --cpu they leave it alone, and use the
processor: that is slower, but keeps the card free for the screen and for other programs.

Blender prints as it likes, so what a caller should read are the lines of standard output that
start with `FUSIO `. The rest of such a line is a JSON object, and its `event` says what it is:

    ready                                         the script is loaded, its files are not needed any more
    progress  {task, done, of}                    samples of the picture being rendered
    warning   {code, message}
    error     {code, message}                     the last one; the exit code is 1
    colour    {mean, max, worst, rig_scale, probes, file}            the colour check: Delta E 2000 over all probes
    built     {file, caps, meshes, cameras, placements, seconds}
    rendered  {file, camera, pass, size_px, samples, seconds}

A `pass` is `beauty` or `shadow` for a camera of the kit sheet. For a keyboard it is `keyboard`,
and `camera` is the placement's name, with that of the camera after it if there are several.
"""

import importlib.util
import sys
import time
import zlib
from math import cos, pi, radians, sin
from pathlib import Path

import bpy
import numpy as np
from mathutils import Matrix, Vector


def _load_common():
    """Load `fusio_common.py` from beside this script without putting its folder on `sys.path`
    or reading `__pycache__` bytecode."""
    if "fusio_common" in sys.modules:
        return sys.modules["fusio_common"]
    path = Path(__file__).resolve().parent / "fusio_common.py"
    spec = importlib.util.spec_from_file_location("fusio_common", path)
    module = importlib.util.module_from_spec(spec)
    sys.modules["fusio_common"] = module
    try:
        exec(compile(path.read_bytes(), str(path), "exec"), module.__dict__)
    except BaseException:
        del sys.modules["fusio_common"]  # half a module is worse than none
        raise
    return module


_load_common()
from fusio_common import (
    CAMERA_HEIGHT_MM,
    FLAKE_GLINT_WIDTH,
    FLAKE_LIGHT,
    FLOW_LINES,
    INKS,
    INSIDE_FROM_U,
    PRESETS,
    RIG,
    SHEEN_ARCH,
    SHEEN_ARCH_WIDTH,
    SHEET_SIZE,
    Failure,
    RenderHooks,
    add_object,
    build_cli_parser,
    cameras_of,
    emit,
    existing,
    flow_properties,
    import_meshes as _import_meshes,
    keyboard_cameras,
    linear,
    measure_probes,
    new_collection,
    parse_sample_progress,
    read_manifest,
    run_calibration,
    run_render_pictures,
    save_blend_atomic,
    srgb,
    to_light,
    write_colour_report,
)

OLDEST_BLENDER = (5, 3)


# ------------------------------------------------------------------------------- shader graphs


def socket(node, side, identifier):
    """A node's socket by its identifier. Names repeat within a node, and positions change from
    one version of Blender to the next."""
    sockets = getattr(node, side)
    for candidate in sockets:
        if candidate.identifier == identifier:
            return candidate
    known = ", ".join(s.identifier for s in sockets)
    raise Failure(
        "missing-socket",
        f"{node.bl_idname} has no '{identifier}' among its {side} in Blender "
        f"{bpy.app.version_string} (there are: {known})",
    )


def arithmetic(operation, reverse=False):
    def method(wire, other):
        return wire.graph.math(operation, *((other, wire) if reverse else (wire, other)))

    return method


class Wire:
    """What a node puts out. Arithmetic on wires adds the nodes that do it."""

    def __init__(self, graph, source, column):
        self.graph, self.source, self.column = graph, source, column

    __add__ = __radd__ = arithmetic("ADD")
    __mul__ = __rmul__ = arithmetic("MULTIPLY")
    __sub__, __rsub__ = arithmetic("SUBTRACT"), arithmetic("SUBTRACT", reverse=True)
    __truediv__, __pow__ = arithmetic("DIVIDE"), arithmetic("POWER")


class Graph:
    """A new material, and the nodes of its shader."""

    def __init__(self, name):
        self.material = bpy.data.materials.new(name)
        # What glows in it is to be seen, and not to be searched for as a light.
        self.material.cycles.emission_sampling = "NONE"
        self.tree = self.material.node_tree
        self.tree.nodes.clear()
        self.rows = {}

    def node(self, kind, inputs=None, **properties):
        """Adds a node. Its inputs, by identifier, are wires or plain values. Returns a function
        that gives the wire of an output."""
        node = self.tree.nodes.new(kind)
        for name, value in properties.items():
            setattr(node, name, value)
        column = 0
        for identifier, value in (inputs or {}).items():
            target = socket(node, "inputs", identifier)
            if not isinstance(value, Wire):
                target.default_value = value
                continue
            if not self.tree.links.new(value.source, target).is_valid:
                raise Failure("invalid-link", f"{kind} takes no link at '{identifier}'")
            column = max(column, value.column + 1)
        row = self.rows[column] = self.rows.get(column, 0) + 1
        node.location = (220 * column, -220 * row)
        return lambda output: Wire(self, socket(node, "outputs", output), column)

    def math(self, operation, *values, output=None, clamp=False):
        """Maths on numbers, or on vectors if one of the values is one. A number then counts for
        all three axes."""

        def is_vector(value):
            return isinstance(value, tuple) or (
                isinstance(value, Wire) and value.source.type in {"VECTOR", "RGBA"}
            )

        if any(map(is_vector, values)):
            kind, name, properties = "ShaderNodeVectorMath", "Vector", {}
            values = [v if isinstance(v, (Wire, tuple)) else (v, v, v) for v in values]
        else:
            kind, name, properties = "ShaderNodeMath", "Value", {"use_clamp": clamp}
        inputs = {f"{name}_{i:03}" if i else name: value for i, value in enumerate(values)}
        return self.node(kind, inputs, operation=operation, **properties)(output or name)

    def mix(self, share, a, b, kind="Float"):
        """`a` where the share is 0, `b` where it is 1. The kind is Float, Vector or Color."""
        inputs = {"Factor_Float": share, f"A_{kind}": a, f"B_{kind}": b}
        data_type = {"Float": "FLOAT", "Vector": "VECTOR", "Color": "RGBA"}[kind]
        return self.node("ShaderNodeMix", inputs, data_type=data_type)(f"Result_{kind}")

    def step(self, value, start, end):
        """A smooth step from 0 at `start` to 1 at `end`."""
        inputs = {"Value": value, "From Min": start, "From Max": end}
        return self.node("ShaderNodeMapRange", inputs, interpolation_type="SMOOTHSTEP")("Result")

    def split(self, vector):
        parts = self.node("ShaderNodeSeparateXYZ", {"Vector": vector})
        return [parts(axis) for axis in "XYZ"]

    def join(self, x, y, z):
        return self.node("ShaderNodeCombineXYZ", {"X": x, "Y": y, "Z": z})("Vector")

    def dot(self, a, b):
        return self.math("DOT_PRODUCT", a, b, output="Value")

    def noise(self, at, scale, detail, output="Fac", distortion=0.0):
        inputs = {"Vector": at, "Scale": scale, "Detail": detail, "Distortion": distortion}
        return self.node("ShaderNodeTexNoise", inputs)(output)

    def noise_along(self, at, detail):
        """Noise along a line: `at` is a number."""
        return self.node("ShaderNodeTexNoise", {"W": at, "Scale": 1.0, "Detail": detail}, noise_dimensions="1D")("Fac")

    def cells(self, at, scale, feature="F1"):
        inputs = {"Vector": at, "Scale": scale}
        return self.node("ShaderNodeTexVoronoi", inputs, feature=feature)

    def random(self, at):
        return self.node("ShaderNodeTexWhiteNoise", {"Vector": at})

    def property(self, name, output="Fac", of="OBJECT"):
        """A property of the cap being shaded (see `add_cap`), or of the VIEW_LAYER, which is to
        say of the scene (see `look_through`)."""
        inputs = {"attribute_type": of, "attribute_name": name}
        return self.node("ShaderNodeAttribute", **inputs)(output)

    def finish(self, shader):
        self.node("ShaderNodeOutputMaterial", {"Surface": shader})
        return self.material


# ----------------------------------------------------------------------------------- materials

ATLAS_PARTS = ("legend", "underside")  # what of a cap is in the atlas, each with a rectangle
INK_WINDOW = 0.1  # range of coverage over which an ink's edge turns from cap to ink
INK_WANDER = 10.0  # features per mm along an ink's edge
JOINT_READS = 6  # of the atlas, round a point, for the slopes of a doubleshot ink's joint


def ink_coverage(g, at, atlas, image, edge, has_joint):
    """How much of each ink covers a point: the atlas, read a little beside the point. A random
    distance softens the edge and a slow wander makes it uneven, both in micrometres on the cap,
    so the edge is the same at any resolution of the atlas.

    With `has_joint` there is a second set, which is as soft but not by chance: the mean of a ring
    of reads. A bump needs slopes, and random numbers have none.

    Inside a hollow cap, what covers a point is the plastic of an ink. The atlas has that too."""
    place = g.node("ShaderNodeTexCoord")("UV")
    inside = g.math("GREATER_THAN", g.split(place)[0], INSIDE_FROM_U)
    # Beyond the legend's rectangle this stays at its rim, which holds no ink.
    ends = {"From_Min": "cap_min", "From_Max": "cap_max"}
    ends |= {"To_Min": "atlas_min", "To_Max": "atlas_max"}
    inputs = {"Vector": place}
    for end, name in ends.items():
        on_top, below = (g.property(f"{part}_{name}", "Vector") for part in ATLAS_PARTS)
        inputs[f"{end}_FLOAT3"] = g.mix(inside, on_top, below, "Vector")
    uv = g.node("ShaderNodeMapRange", inputs, data_type="FLOAT_VECTOR", clamp=True)("Vector")

    blur = (g.random(at)("Color") + g.random(at + 17.3)("Color") - 1.0) * (edge["blur_um"] / 2)
    wander = (g.noise(at, INK_WANDER, 2.0, "Color") * 2.0 - 1.0) * edge["wobble_um"]
    width, height = atlas["size_px"]
    per_um = atlas["px_per_mm"] / 1000

    def read(beside_um):
        inputs = {"Vector": uv + beside_um * (per_um / width, per_um / height, 0.0)}
        return g.node("ShaderNodeTexImage", inputs, image=image, extension="CLIP")("Color")

    coverages = g.split(read(blur + wander))
    if not has_joint:
        return coverages, coverages
    ring = (0.0, 0.0, 0.0)
    for n in range(JOINT_READS):
        turn, reach = 2 * pi * n / JOINT_READS, edge["blur_um"] / 2
        ring = read(wander + (reach * cos(turn), reach * sin(turn), 0.0)) + ring
    return coverages, g.split(ring / JOINT_READS)


def packed_domes(g, at, grain):
    """The relief of the grain, in micrometres: domes of a few sizes, each size packed so that its
    domes meet in creases. What a pixel cannot show of a size is left out."""
    shown = g.split(g.property("grain_bump_scale", "Vector", of="VIEW_LAYER"))
    fall = 0.0
    for layer, (spacing, share) in enumerate(zip(grain["dome_spacing_um"], shown)):
        elsewhere = tuple(layer * offset for offset in (37.1, -37.1, 18.5))
        away = g.cells(at + elsewhere, 1000 / spacing)("Distance")
        fall = away * away * share * spacing + fall
    return fall * -grain["dome_height_ratio"]


def keycap_material(manifest, image, metallic):
    """The plastic of all caps, with their inks. What differs from cap to cap is in properties of
    the objects. Only the `metallic` one has flakes and a sheen, as they take long to render."""
    materials = manifest["materials"]
    plastic, printed_ink = materials["textured_abs"], materials["uv_print"]
    grain, seam = plastic["grain"], materials["doubleshot"]
    g = Graph("Keycap metallic" if metallic else "Keycap")

    # Millimetres in the cap's frame, elsewhere in the textures for each cap.
    place = g.node("ShaderNodeTexCoord")
    at = place("Object") * 1000.0 + g.property("seed")
    on_top = g.step(
        g.split(place("Normal"))[2], plastic["wall_max_normal_z"], plastic["top_min_normal_z"]
    )

    # The relief, in micrometres.
    height = g.mix(on_top, grain["wall_share"], 1.0)
    relief = packed_domes(g, at, grain) * height

    # The inks, each over the one before.
    colour = g.property("cap_colour", "Color")
    metal = g.property("cap_metallic")
    film, groove = 0.0, 0.0
    printed = g.split(g.property("inks_printed", "Vector"))
    ink_metallic = g.split(g.property("inks_metallic", "Vector"))
    has_joint = seam["seam_depth_um"] > 0
    inks = ink_coverage(g, at, manifest["atlas"], image, materials["ink_edge"], has_joint)
    for ink, coverage, smooth, is_printed, is_metallic in zip(INKS, *inks, printed, ink_metallic):
        inked = g.step(coverage, 0.5 - INK_WINDOW / 2, 0.5 + INK_WINDOW / 2)
        colour = g.mix(inked, colour, g.property(f"{ink}_colour", "Color"), "Color")
        metal = g.mix(inked, metal, is_metallic)
        film = g.math("MAXIMUM", film, inked * is_printed)
        if has_joint:
            across = g.math(
                "ADD", (smooth - 0.5) / seam["seam_coverage_width"], 0.5, clamp=True
            )
            notch = across * (1.0 - across) * 4.0 * (1.0 - is_printed)
            groove = g.math("MAXIMUM", groove, notch)
    relief = relief * (1.0 - film * printed_ink["texture_fill"]) + film * printed_ink["height_um"]
    relief = relief - groove * seam["seam_depth_um"]

    # What a pixel cannot show of the grain's slopes is roughness.
    roughness = g.mix(on_top, plastic["wall_roughness"], plastic["top_roughness"])
    lost = g.property("grain_added_roughness", of="VIEW_LAYER")
    roughness = (roughness**4.0 + lost**4.0 * height**2.0) ** 0.25
    roughness = g.mix(film, g.math("MINIMUM", roughness, 1.0), printed_ink["roughness"])

    grained = g.node("ShaderNodeBump", {"Distance": 1e-6, "Height": relief})("Normal")
    sheen = None
    if metallic:
        colour, sheen = metallic_abs(g, at, colour, metal, grained, materials["metallic_abs"])
    surface = {
        "Base Color": colour,
        "Roughness": roughness,
        "IOR": plastic["index_of_refraction"],
        "Normal": grained,
        # Light gets the further inside the plastic, the less of it the pigment takes.
        "Subsurface Weight": plastic["subsurface_weight"],
        "Subsurface Radius": colour,
        "Subsurface Scale": plastic["subsurface_radius_mm"] / 1000,
    }
    # Blender's default method for that light, a random walk, darkens the palette.
    shader = g.node("ShaderNodeBsdfPrincipled", surface, subsurface_method="BURLEY")("BSDF")
    if sheen:
        shader = g.node("ShaderNodeAddShader", {"Shader": shader, "Shader_001": sheen})("Shader")
    return g.finish(shader)


def melt_flow(g, folds, swirls, lines):
    """What the melt left where it flowed: how much brighter or darker the sheen is by its folds and
    swirls, how dark the lines are where it met, which way the flakes lean by folds and lines, in the
    cap's frame, and how far a point is on a side wall."""
    place, seed = g.node("ShaderNodeTexCoord"), g.property("seed")
    x, y, z = g.split(place("Object") * 1000.0)
    facing_x, facing_y, facing_z = g.split(place("Normal"))
    on_side = g.step(g.math("ABSOLUTE", facing_x), 0.5, 0.8)
    on_front = g.step(facing_y * -1.0, 0.5, 0.8)
    on_wall = 1.0 - g.step(facing_z, 0.45, 0.8)
    along = y * -1.0 - z  # to the front on a top, and on down the front wall

    def folded(across, down, numbers, edge, offset):
        """A saw across the flow, with an edge on one side, and where on the cap there is one."""
        width, length = numbers["patch_mm"]
        where = g.join(across / width, down / length, seed + offset)
        wander = g.noise(where, 1.0, 1.0) * numbers["wander"]
        saw = g.math("FRACT", across / numbers["spacing_mm"] + wander + seed + offset)
        here = g.step(g.noise(where + 31.7, 0.8, 1.0), 0.45, 0.70)
        return g.step(saw, 0.0, edge) * (1.0 - saw), here

    # Folds, on all of the cap.
    slant = folds["side_wall_slant"]
    upright = (1.0 - slant * slant) ** 0.5
    across = g.mix(on_side, x, y * upright - z * slant)
    down = g.mix(on_side, along, y * -slant - z * upright)
    fold, here = folded(across, down, folds, 0.1, 0.0)
    fold = (fold * 2.0 - 0.9) * here
    contrast = g.mix(on_wall, folds["top_contrast"], folds["front_wall_contrast"])
    contrast = g.mix(on_side, contrast, folds["side_wall_contrast"])
    lean = fold * g.mix(on_side, folds["top_lean_slope"], folds["side_wall_lean_slope"])
    even = 1.0 + fold * contrast

    # Lines and arcs: a dark core, and flakes that lean away from it on either side.
    dark, beside, wake = 0.0, 0.0, 0.0

    def mark(away, width_um, strength):
        nonlocal dark, beside
        core, soft = away / (width_um / 1000), away / lines["fold_width_mm"]
        dark = g.math("MAXIMUM", dark, g.math("EXPONENT", core * core * -1.0) * strength)
        return soft * g.math("EXPONENT", soft * soft * -1.0) * strength

    for i in range(FLOW_LINES):
        from_x, from_y, strength = g.split(g.property(f"flow_line_{i}_from", "Vector"))
        to_x, to_y, end_y = g.split(g.property(f"flow_line_{i}_to", "Vector"))
        swing = g.noise_along(along / lines["wander_length_mm"] + from_x * 7.7 + seed, 0.9)
        way = g.mix(g.step(y * -1.0, from_y * -1.0, to_y * -1.0), from_x, to_x)
        way = way + (swing - 0.5) * (2 * lines["wander_mm"])
        there = g.math("LESS_THAN", y, from_y) * g.math("GREATER_THAN", y, end_y) * (1.0 - on_side)
        there = there * g.step(g.noise_along(along * 0.35 + from_x * 3.1 + seed, 1.0), 0.25, 0.5)
        beside = beside + mark(x - way, lines["line_width_um"], strength * there)
        # The melt is stirred on either side of where it met.
        reach = (x - way) / swirls["wake_width_mm"]
        reach = g.math("EXPONENT", reach * reach * -1.0) * g.math("GREATER_THAN", strength, 0.0)
        in_front = g.step(from_y - y, -1.0, 1.0)
        wake = g.math("MAXIMUM", wake, reach * in_front)
    top = lines["arc_height_mm"]
    for side in ("left", "right"):
        foot, slope, strength = g.split(g.property(f"flow_arc_{side}", "Vector"))
        outwards = g.math("SIGN", slope)
        bend = (g.noise_along(z * 0.5 + foot * 5.3 + seed, 1.0) - 0.5) * 1.2
        away = (x - foot) * outwards - z * slope * outwards - z * z * 0.06 - bend
        there = on_front * g.step(z, top, top * 0.4)
        there = there * g.math("GREATER_THAN", (x - foot) * outwards, -1.0)
        strength = strength * there * lines["arc_share"]
        beside = beside + mark(away * 0.7, lines["arc_width_um"], strength) * outwards

    # Swirls, most of them in front of the legend.
    swirl, here = folded(x, along, swirls, 0.3, 50.0)
    swirl = swirl * here * g.mix(wake, swirls["elsewhere_share"], 1.0) * (1.0 - on_wall)
    even = even * (1.0 - swirl * swirls["contrast"])
    lean = lean + beside * lines["fold_lean_slope"]
    return even, dark, g.join(lean * (1.0 - on_side), lean * on_side, 0.0), on_side


def metallic_abs(g, at, colour, metal, grained, numbers):
    """The body's colour where the plastic is metallic, which is what the sheen and the flakes leave
    of the palette's, and the shader of these two. `grained` is the normal of the grain."""
    sheen, flakes, lines = numbers["sheen"], numbers["flakes"], numbers["flow_lines"]
    metal = metal * g.property("sheen", of="VIEW_LAYER")
    even, dark, flow, on_side = melt_flow(g, numbers["folds"], numbers["swirls"], lines)
    surface = g.node("ShaderNodeNewGeometry")

    # Each flake leans its own way, and with those around it as the melt flowed.
    cells = g.cells(at, 1000 / flakes["spacing_um"])
    own = cells("Color") * 2.0 - 1.0
    dice = g.random(cells("Position"))
    # Its red is the same number as its value.
    chosen, _, bright = dice("Value"), *g.split(dice("Color"))[:2]
    base = g.mix(sheen["grain_share"], surface("Normal"), grained, "Vector")

    def leaning(lean):
        spaces = {"vector_type": "VECTOR", "convert_from": "OBJECT", "convert_to": "WORLD"}
        lean = g.node("ShaderNodeVectorTransform", {"Vector": lean}, **spaces)("Vector")
        return g.math("NORMALIZE", base + lean - base * g.dot(lean, base))

    flat = leaning(flow + own * sheen["max_tilt_slope"])
    tilted = leaning(flow + own * flakes["max_tilt_slope"])

    # The tight lobe is paler than the palette and the broad one deeper, by as much in all.
    grey = g.dot(colour, (0.2126, 0.7152, 0.0722))
    grey = g.join(grey, grey, grey)
    tight, tint = sheen["tight_share"], sheen["tight_tint"]
    pale = grey + (colour - grey) * tint
    deep = grey + (colour - grey) * ((1.0 - tight * tint) / (1.0 - tight))
    deep = g.math("MAXIMUM", deep, 0.0)
    red, green, blue = g.split(colour)
    brightest = g.math("MAXIMUM", g.math("MAXIMUM", red, green), g.math("MAXIMUM", blue, 1e-4))
    glint = g.mix(flakes["tint"], (1.0, 1.0, 1.0, 1.0), colour / brightest, "Color")
    # A dark pigment dims a flake, as light has to pass it twice.
    glint = glint * g.math("SQRT", g.split(grey)[0]) * flakes["reflectance"]
    taken = (pale * tight + deep * (1.0 - tight)) * sheen["share"] + glint * flakes["mean_share"]
    body = g.math("MAXIMUM", colour - taken * metal, 0.0)
    body = body * (1.0 - dark * metal * lines["darkening"])

    kept = metal * (1.0 - dark * lines["sheen_loss"])
    share = even * kept * sheen["share"]
    glint = glint * kept * g.math("LESS_THAN", chosen, flakes["tilted_share"])
    glint = glint * bright ** flakes["rarity"] * g.mix(on_side, 1.0, flakes["side_wall_share"])
    lobes = [
        (deep * share * (1.0 - tight), sheen["roughness"], flat),
        (pale * share * tight, sheen["tight_roughness"], flat),
        (glint, flakes["roughness"], tilted),
    ]
    shader = arch_in(g, surface, lobes)
    for tone, roughness, normal in lobes:
        inputs = {"Color": tone, "Roughness": roughness, "Normal": normal}
        mirror = g.node("ShaderNodeBsdfGlossy", inputs, distribution="MULTI_GGX")("BSDF")
        shader = g.node("ShaderNodeAddShader", {"Shader": shader, "Shader_001": mirror})("Shader")
    return body, shader


def arch_in(g, surface, lobes):
    """The image of `SHEEN_ARCH` in some lobes, the last of which is that of the flakes: a colour, a
    roughness and a normal each. It is what they mirror over what a level top does from the same
    side, so tops are as bright from every camera."""
    view, glow = surface("Incoming"), (0.0, 0.0, 0.0)
    beams = []
    for lamp in SHEEN_ARCH:
        light = tuple(to_light(*lamp))
        half = g.math("NORMALIZE", view + light)
        beams.append((light, half, g.dot(half, light)))

    def mirrored(normal, roughness, width):
        """By GGX, with a lobe as much wider as the lamps are."""
        spread, total = roughness**4 + (radians(width) / 4) ** 2, 0.0
        for light, half, steepness in beams:
            aligned = g.math("MAXIMUM", g.dot(normal, half), 0.0)
            lit = g.math("MAXIMUM", g.dot(normal, light), 0.0)
            below = (aligned * aligned * (spread - 1.0) + 1.0) * steepness
            total = lit * (spread / (4 * pi)) / (below * below) + total
        return total

    level = None
    for tone, roughness, normal in lobes:
        is_flakes = normal is lobes[-1][2]
        width, most = (FLAKE_GLINT_WIDTH, 40.0) if is_flakes else (SHEEN_ARCH_WIDTH, 3.0)
        if not is_flakes:
            level = g.math("MAXIMUM", mirrored((0.0, 0.0, 1.0), roughness, width), 1e-4)
        glow = tone * g.math("MINIMUM", mirrored(normal, roughness, width) / level, most) + glow

    # From a camera, or from a cap that mirrors this one from about there. A level top is no measure
    # for light that leaves to the side: that would glow.
    ray = g.node("ShaderNodeLightPath")
    from_above = g.step(g.split(view)[2], 0.05, 0.35) * 0.6
    seen = g.math("MAXIMUM", ray("Is Camera Ray"), ray("Is Glossy Ray") * from_above)
    near = {"Distance": 0.012, "Normal": surface("Normal")}
    is_open = g.node("ShaderNodeAmbientOcclusion", near, samples=4)("AO")
    strength = g.property("flake_light", of="VIEW_LAYER") * is_open * seen
    return g.node("ShaderNodeEmission", {"Color": glow, "Strength": strength})("Emission")


def clear_material(numbers):
    """Clear plastic. What is under it is lit through it: Cycles would need caustics to find the
    lights beyond a refracting surface, so for that light it is a plain filter."""
    g = Graph("Clear")
    tint = (*linear(srgb(numbers["tint"])), 1.0)
    inputs = {
        "Base Color": tint,
        "Roughness": numbers["roughness"],
        "IOR": numbers["index_of_refraction"],
        "Transmission Weight": 1.0,
    }
    refracting = g.node("ShaderNodeBsdfPrincipled", inputs)("BSDF")
    plain = g.node("ShaderNodeBsdfTransparent", {"Color": tint})("BSDF")
    ray = g.node("ShaderNodeLightPath")
    lighting = g.math("MAXIMUM", ray("Is Shadow Ray"), ray("Is Diffuse Ray"))
    inputs = {"Fac": lighting, "Shader": refracting, "Shader_001": plain}
    return g.finish(g.node("ShaderNodeMixShader", inputs)("Shader"))


def desk_material(colour):
    """A matte sheet, which comes out in its colour where nothing keeps the light from it."""
    g = Graph("Desk")
    return g.finish(
        g.node("ShaderNodeBsdfDiffuse", {"Color": (*colour["linear_rgb"], 1.0)})("BSDF")
    )


def backdrop_material(colour):
    """A sheet that glows evenly in its colour, just as bright as a lit one: no light or shadow of
    the caps shows on it, while it throws its own light on their walls."""
    g = Graph("Backdrop")
    return g.finish(
        g.node("ShaderNodeEmission", {"Color": (*colour["linear_rgb"], 1.0)})("Emission")
    )


# ---------------------------------------------------------------------------------------- caps


def import_meshes(folder, manifest):
    """The caps' meshes by their id, and with their slots emptied for the caps' own materials. And
    the keyboards' cases by their placement's name, with the materials that they come in."""
    meshes, cases = _import_meshes(folder, manifest)
    for name, mesh in meshes.items():
        mesh.name = name
        for slot in range(len(mesh.materials)):
            mesh.materials[slot] = None
    return meshes, cases


def add_cap(cap, manifest, meshes, materials, collection):
    """A cap where the manifest has it. What the shared materials read is in its properties."""
    style = manifest["styles"][cap["style"]]
    inks = cap.get("inks") or style["inks"]
    metallic = [inks[ink]["colour"]["finish"] == "metallic" for ink in INKS]
    printed = [inks[ink]["process"] == "uv-print" for ink in INKS]
    metallic = [m and not p for m, p in zip(metallic, printed)]
    cap_metallic = style["cap"]["finish"] == "metallic"

    item = add_object(cap["name"], meshes[cap["mesh"]], cap["matrix"], collection)
    item["cap"], item["kit"] = cap["name"], cap.get("kit") or ""
    item["seed"] = 100.0 * zlib.crc32(cap["name"].encode()) / 2**32
    item["cap_colour"] = style["cap"]["linear_rgb"]
    item["cap_metallic"] = float(cap_metallic)
    for ink in INKS:
        item[f"{ink}_colour"] = inks[ink]["colour"]["linear_rgb"]
    for name, numbers in flow_properties(cap).items():
        item[name] = numbers
    item["inks_metallic"] = [float(m) for m in metallic]
    item["inks_printed"] = [float(p) for p in printed]
    for part in ATLAS_PARTS:
        # A blank cap reads its ink outside of the atlas, where there is none.
        uvs = cap.get(f"{part}_uv") or {"cap": [0, 0, 1, 1], "atlas": [2, 2, 2, 2]}
        for frame, rectangle in uvs.items():
            item[f"{part}_{frame}_min"] = [float(v) for v in rectangle[:2]]
            item[f"{part}_{frame}_max"] = [float(v) for v in rectangle[2:]]

    keycap = "metallic" if cap_metallic or any(metallic) else "solid"
    slots = manifest["meshes"][cap["mesh"]]["material_slots"]
    for place, slot in zip(item.material_slots, slots, strict=True):
        place.link = "OBJECT"
        place.material = materials[keycap if slot == "keycap" else slot]
    return item


# -------------------------------------------------------------------------------------- studio

RIG_SCALE = 1.03  # near what the calibration finds, as the plastic's gloss takes some light


def set_rig(scale):
    """Set how strong the suns are. At a scale of 1 a flat, matte, white top would come out white:
    its light is pi, and it scatters 1/pi of that to the camera."""
    for name, (_, elevation, share, _, _) in RIG.items():
        bpy.data.lights[name].energy = scale * pi * share / sin(radians(elevation))


def add_suns(studio, receivers=None):
    """The rig for a scene, to light one collection or everything. All scenes share its lights."""
    for name, (azimuth, elevation, _, angle, mirrored) in RIG.items():
        light = bpy.data.lights.get(name) or bpy.data.lights.new(name, "SUN")
        light.angle = radians(angle)
        sun = bpy.data.objects.new(name, light)
        studio.objects.link(sun)
        sun.location = to_light(azimuth, elevation)
        sun.rotation_euler = sun.location.to_track_quat("Z", "Y").to_euler()
        sun.light_linking.receiver_collection = receivers
        # Clear plastic would show it as well, past the first surface.
        sun.visible_glossy = sun.visible_transmission = mirrored


def add_sheet(name, material, studio):
    """A level sheet at z = 0, wider than any picture."""
    bpy.ops.mesh.primitive_plane_add(size=SHEET_SIZE)
    sheet = bpy.context.object
    sheet.name = name
    sheet.data.materials.append(material)
    studio.objects.link(sheet)
    bpy.context.scene.collection.objects.unlink(sheet)


def add_camera(name, entry, matrix, studio):
    """A camera, with what `look_through` reads in its properties."""
    camera = add_object(name, bpy.data.cameras.new(name), matrix, studio)
    camera.data.sensor_fit = "HORIZONTAL"
    camera.data.clip_start, camera.data.clip_end = 0.01, SHEET_SIZE
    camera["name"], camera["size_px"] = name, entry["size_px"]
    grain = entry["grain_filter"]
    camera["grain_bump_scale"] = [float(share) for share in grain["bump_scale"]]
    camera["grain_added_roughness"] = float(grain["added_roughness"])
    return camera


def add_kit_sheet(manifest, meshes, materials):
    """The kits side by side, straight from above. The suns light the caps alone."""
    sheet = manifest["kit_sheet"]
    scene = new_scene("Kit sheet", manifest)
    caps, studio = (new_collection(name, scene.collection) for name in ("Caps", "Studio"))
    kits = {}
    for cap in sheet["caps"]:
        if cap["kit"] not in kits:
            kits[cap["kit"]] = new_collection(cap["kit"], caps)
        add_cap(cap, manifest, meshes, materials, kits[cap["kit"]])
    add_suns(studio, caps)
    add_sheet("Backdrop", backdrop_material(manifest["backdrop"]), studio)
    for entry in sheet["cameras"]:
        low, high = Vector(entry["lo_mm"]), Vector(entry["hi_mm"])
        above = Matrix.Translation((*(low + high) / 2, CAMERA_HEIGHT_MM))
        camera = add_camera(entry["name"], entry, above, studio)
        camera.data.type, camera.data.ortho_scale = "ORTHO", (high.x - low.x) / 1000
        for name in ("kits", "lo_mm", "hi_mm"):
            camera[name] = entry[name]
    return scene


def add_keyboard(placed, manifest, meshes, case, materials):
    """A keyboard on a desk in the backdrop's colour. The same suns light it as the kit sheet."""
    scene = new_scene(placed["name"], manifest)
    caps, studio = (new_collection(name, scene.collection) for name in ("Caps", "Studio"))
    for cap in placed["caps"]:
        add_cap(cap, manifest, meshes, materials, caps)
    if case:
        add_object("Case", case, placed["case"]["matrix"], scene.collection)
    add_suns(studio)
    add_sheet("Desk", desk_material(manifest["backdrop"]), studio)
    for name, entry in keyboard_cameras(placed).items():
        camera = add_camera(name, entry, entry["matrix"], studio)
        camera["placement"] = placed["name"]
        camera.data.lens, camera.data.sensor_width = entry["lens_mm"], entry["sensor_width_mm"]
    return scene


def new_scene(name, manifest):
    """A scene for Cycles, with a view that shows a material's colour as the same on screen."""
    scene = bpy.data.scenes.new(name)
    scene["slug"], scene["flake_light"], scene["sheen"] = manifest["slug"], FLAKE_LIGHT, 1.0
    scene.unit_settings.length_unit = "MILLIMETERS"
    scene.render.engine = "CYCLES"
    scene.display_settings.display_device = "sRGB"
    view = scene.view_settings
    view.view_transform, view.look, view.exposure, view.gamma = "Standard", "None", 0.0, 1.0
    scene.render.use_compositing = scene.render.use_sequencer = False
    # Smaller copies of the atlas would mix neighbouring legends.
    scene.render.use_texture_cache = False
    cycles = scene.cycles
    cycles.samples = PRESETS["final"]["samples"]
    cycles.adaptive_threshold, cycles.adaptive_min_samples = 0.004, 64
    cycles.use_denoising, cycles.denoiser = True, "OPENIMAGEDENOISE"
    cycles.max_bounces, cycles.diffuse_bounces, cycles.glossy_bounces = 8, 4, 4
    cycles.sample_clamp_indirect = 8.0
    cycles.caustics_reflective = cycles.caustics_refractive = False
    return scene


def look_through(scene, camera, percentage=100):
    """Get ready to take a camera's picture: its size, its grain and, on the kit sheet, its own
    kits alone."""
    scene.camera = camera
    scene.render.resolution_x, scene.render.resolution_y = camera["size_px"]
    scene.render.resolution_percentage = percentage
    for name in ("grain_bump_scale", "grain_added_roughness"):
        scene[name] = camera[name]
    for item in scene.objects:
        if "kit" in item and "kits" in camera:
            item.hide_render = item["kit"] not in list(camera["kits"])
    scene.update_tag()


def choose_device(cpu):
    """Render all scenes on the graphics card, if Cycles knows one. With `cpu`, do not even look for
    one, and use the processor."""
    settings = bpy.context.preferences.addons["cycles"].preferences
    found = "CPU"
    for backend in () if cpu else ("OPTIX", "CUDA", "HIP", "ONEAPI", "METAL"):
        try:
            settings.compute_device_type = backend
        except TypeError:
            continue  # not on this system
        settings.refresh_devices()
        if any(device.type == backend for device in settings.devices):
            for device in settings.devices:
                device.use = device.type == backend
            found = "GPU"
            break
    for scene in bpy.data.scenes:
        scene.cycles.device = found
        scene.cycles.denoising_use_gpu = found == "GPU"


def render(scene, file, depth, samples, task):
    """Render to a PNG. A graphics card that runs out of memory first hands over the denoising,
    then everything."""
    last = 0.0

    def progress(stats, *_):
        nonlocal last
        sample = parse_sample_progress(stats)
        if sample and time.monotonic() - last > 1:
            last = time.monotonic()
            emit("progress", task=task, done=sample[0], of=sample[1])

    cycles, image = scene.cycles, scene.render.image_settings
    cycles.samples = samples
    image.file_format, image.color_depth = "PNG", depth
    image.color_mode = "RGBA" if scene.render.film_transparent else "RGB"
    scene.render.filepath = str(file)
    bpy.app.handlers.render_stats.append(progress)
    try:
        while True:
            try:
                bpy.ops.render.render(write_still=True, scene=scene.name)
                return
            except RuntimeError as error:
                if cycles.device == "CPU":
                    raise Failure("render-failed", str(error)) from error
                if cycles.denoising_use_gpu:
                    cycles.denoising_use_gpu, instead = False, "denoising on the processor"
                else:
                    cycles.device, instead = "CPU", "rendering on the processor"
                emit("warning", code="gpu-failed", message=f"{str(error).strip()}: {instead}")
    finally:
        bpy.app.handlers.render_stats.remove(progress)


# ---------------------------------------------------------------------------------- calibration

PROBE_SAMPLES = 256


def who_sees(probes, scene):
    """Cameras, each with the probes to measure in its picture. As few as see all that any does."""
    kits = {item["cap"]: item["kit"] for item in scene.objects if "cap" in item}
    plan = []
    for camera in sorted(cameras_of(scene), key=lambda camera: -len(camera["kits"])):
        seen = [probe for probe in probes if kits[probe["cap"]] in list(camera["kits"])]
        probes = [probe for probe in probes if probe not in seen]
        if seen:
            plan.append((scene, camera, seen))
    return plan


def calibrate(scene, plan):
    """Set the rig so that the probes' colours come out closest to what they should be. Returns
    the scale it found and, for each probe: its cap, the colour wanted, the colour rendered, the
    CIEDE2000 difference and, on metallic plastic, the difference with its sheen."""

    def set_sheen(light):
        scene["flake_light"], scene["sheen"] = light, float(light > 0.0)

    caps = {item["cap"]: item for item in scene.objects if "cap" in item}
    # A picture is as bright as its lights, so one tells how all others would come out.
    return run_calibration(
        caps,
        plan,
        RIG_SCALE,
        np.linspace(0.8, 1.25, 4501),
        set_rig,
        set_sheen,
        lambda s, cam, seen: measure_probes(s, cam, seen, PROBE_SAMPLES, look_through, render),
    )


# ------------------------------------------------------------------------------------ commands


def build(folder, colour_check, cpu):
    started = time.monotonic()
    folder = folder.resolve()
    manifest = read_manifest(folder)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    staging = bpy.context.scene  # where Blender's operators put what they make
    meshes, cases = import_meshes(folder, manifest)
    image = bpy.data.images.load(str(existing(folder / manifest["atlas"]["image"])))
    # Its channels are amounts of ink, not colours. The .blend file keeps a copy.
    image.colorspace_settings.name = "Non-Color"
    image.pack()
    materials = {
        "solid": keycap_material(manifest, image, metallic=False),
        "metallic": keycap_material(manifest, image, metallic=True),
        "clear": clear_material(manifest["materials"]["clear"]),
    }

    report = folder / "colour-report.txt"
    report.unlink(missing_ok=True)  # one of an earlier export would be wrong
    scenes = []
    if manifest.get("kit_sheet"):
        scenes.append(add_kit_sheet(manifest, meshes, materials))
    for placed in manifest["placements"]:
        case = cases.get(placed["name"])
        scenes.append(add_keyboard(placed, manifest, meshes, case, materials))
    choose_device(cpu)
    set_rig(RIG_SCALE)
    if colour_check and manifest.get("kit_sheet"):
        plan = who_sees(manifest["kit_sheet"]["probes"], scenes[0])
        if plan:
            write_colour_report(report, manifest["name"], *calibrate(scenes[0], plan), emit_fn=emit)
        else:
            emit("warning", code="no-probes", message="no picture shows a colour to measure")

    # As it should open: each scene ready to render the picture with most in it at final samples.
    for scene in scenes:
        scene.cycles.samples = PRESETS["final"]["samples"]
        look_through(scene, max(cameras_of(scene), key=lambda camera: len(camera.get("kits", ""))))
    bpy.context.window.scene = scenes[0]
    bpy.data.scenes.remove(staging)
    file = folder / f"{manifest['slug']}.blend"
    save_blend_atomic(file)
    emit(
        "built",
        file=str(file),
        caps=sum("kit" in item for item in bpy.data.objects),
        meshes=len(meshes),
        cameras=[entry["name"] for entry in (manifest.get("kit_sheet") or {}).get("cameras", [])],
        placements=[placed["name"] for placed in manifest["placements"]],
        seconds=round(time.monotonic() - started, 1),
    )


def cast_shadows(scene):
    """Change the scene to show only the shadows that the caps would cast on the backdrop: black,
    and as opaque as they are dark."""
    scene.render.film_transparent = True
    scene.cycles.max_bounces = 0  # or light caps would brighten their own shadows
    for item in scene.objects:
        if item.type == "LIGHT":
            item.light_linking.receiver_collection = None
        item.is_holdout = "kit" in item
        # A light needs it as well, or it casts no shadows on what catches them.
        item.is_shadow_catcher = item.name == "Backdrop" or item.type == "LIGHT"
    scene.objects["Backdrop"].data.materials.clear()


def render_pictures(blend, folder, cameras, placements, preset, samples, cpu):
    hooks = RenderHooks(
        look_through=look_through,
        render=render,
        prepare_shadows=lambda scenes: [cast_shadows(scene) for scene in scenes],
        after_open=lambda: choose_device(cpu),
        emit=emit,
    )
    run_render_pictures(blend, folder, cameras, placements, preset, samples, hooks)


def main(arguments):
    parser = build_cli_parser(
        "fusio_cycles.py",
        __doc__.split("\n")[0],
        lambda cmd: cmd.add_argument("--cpu", action="store_true", help="leave the graphics card alone"),
    )
    options = parser.parse_args(arguments)
    emit("ready")
    try:
        if bpy.app.version < OLDEST_BLENDER:
            oldest = ".".join(map(str, OLDEST_BLENDER))
            message = f"this is Blender {bpy.app.version_string}, and {oldest} is needed"
            raise Failure("old-blender", message)
        if options.command == "build":
            build(options.export, not options.no_colour_check, options.cpu)
        else:
            chosen = (options.camera, options.placement, options.preset, options.samples)
            render_pictures(options.blend, options.output, *chosen, options.cpu)
    except Failure as failure:
        emit("error", code=failure.code, message=str(failure))
        sys.exit(1)
    except Exception as error:
        emit("error", code="internal", message=repr(error))
        raise


if __name__ == "__main__":
    main(sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else [])
