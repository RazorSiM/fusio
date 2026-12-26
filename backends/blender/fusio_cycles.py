# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 Fusio Contributors
"""Colour-true Cycles renders of a keyset, from the folder that `fusio export` writes.

It runs inside Blender, headless, and needs nothing but this file and the export:

    blender -b --factory-startup --python-exit-code 1 -P fusio_cycles.py -- build EXPORT
    blender -b --factory-startup --python-exit-code 1 -P fusio_cycles.py -- render BLEND -o DIR

`build` reads EXPORT/manifest.json with the meshes and the legend atlas next to it. It writes
EXPORT/<slug>.blend, which holds all of it, and EXPORT/colour-report.txt, unless there is no kit
sheet to measure colours on or --no-colour-check skips that. `render` writes to DIR, for each
--camera NAME of the kit sheet, <slug>_<camera>_<preset>.png and, with only the shadows,
<slug>_<camera>_shadow_<preset>.png. For each --placement NAME it writes the picture of the
keyboard, <slug>_layout_<placement>_<preset>.png. Without either option it takes all pictures. The
preset is `preview` (8 bits, half size) or `final` (16 bits, full size); --samples N overrides its
own number of samples. Shadows take a quarter of them.

Both render on the graphics card if Cycles knows one. With --cpu they leave it alone, and use the
processor: that is slower, but keeps the card free for the screen and for other programs.

Blender prints as it likes, so what a caller should read are the lines of standard output that
start with `FUSIO `. The rest of such a line is a JSON object, and its `event` says what it is:

    progress  {task, done, of}                    samples of the picture being rendered
    warning   {code, message}
    error     {code, message}                     the last one; the exit code is 1
    colour    {mean, max, worst, file}            the colour check: Delta E 2000 over all probes
    built     {file, caps, meshes, cameras, placements, seconds}
    rendered  {file, camera, pass, size_px, samples, seconds}

A `pass` is `beauty` or `shadow` for a camera of the kit sheet. For a keyboard it is `keyboard`,
and `camera` is the placement's name.
"""

import argparse
import json
import re
import struct
import sys
import tempfile
import time
import unicodedata
import zlib
from math import cos, pi, radians, sin
from pathlib import Path

import bpy
import numpy as np
from mathutils import Matrix, Vector

OLDEST_BLENDER = (5, 3)
SCHEMA_VERSION = 1
PRESETS = {
    "preview": {"percentage": 50, "samples": 256, "depth": "8"},
    "final": {"percentage": 100, "samples": 1024, "depth": "16"},
}
# What a file's name cannot have, or be, on one system or another.
FORBIDDEN = '/\\:*?"<>|'
DEVICES = {"CON", "PRN", "AUX", "NUL"}
DEVICES |= {port + n for port in ("COM", "LPT") for n in "123456789¹²³"}


class Failure(Exception):
    """Something that the caller should hear about, with a stable code."""

    def __init__(self, code, message):
        super().__init__(message)
        self.code = code


def emit(event, **fields):
    print("FUSIO", json.dumps({"event": event, **fields}), flush=True)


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

    def noise(self, at, scale, detail, output="Fac", distortion=0.0):
        inputs = {"Vector": at, "Scale": scale, "Detail": detail, "Distortion": distortion}
        return self.node("ShaderNodeTexNoise", inputs)(output)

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

INKS = ("legend", "sub", "sub2")  # as the atlas's red, green and blue
ATLAS_PARTS = ("legend", "underside")  # what of a cap is in the atlas, each with a rectangle
INSIDE_FROM_U = 1.5  # between the UVs of a cap's top and those of its inside, which start at 2
INK_WINDOW = 0.1  # range of coverage over which an ink's edge turns from cap to ink
INK_WANDER = 10.0  # features per mm along an ink's edge
FLAKE_LIGHT = 1.0  # how strongly the kit sheet's key light shows in metallic flakes


def ink_coverage(g, at, atlas, image, edge):
    """How much of each ink covers a point: the atlas, read a little beside the point. A random
    distance softens the edge and a slow wander makes it uneven, both in micrometres on the cap,
    so the edge is the same at any resolution of the atlas.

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
    beside = (blur + wander) * (per_um / width, per_um / height, 0.0)
    texture = g.node(
        "ShaderNodeTexImage", {"Vector": uv + beside}, image=image, extension="CLIP"
    )
    return g.split(texture("Color"))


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
    the objects. Only the `metallic` one has flakes, as they take long to render."""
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
    coverages = ink_coverage(g, at, manifest["atlas"], image, materials["ink_edge"])
    for ink, coverage, is_printed, is_metallic in zip(INKS, coverages, printed, ink_metallic):
        inked = g.step(coverage, 0.5 - INK_WINDOW / 2, 0.5 + INK_WINDOW / 2)
        colour = g.mix(inked, colour, g.property(f"{ink}_colour", "Color"), "Color")
        metal = g.mix(inked, metal, is_metallic)
        film = g.math("MAXIMUM", film, inked * is_printed)
        if seam["seam_depth_um"] > 0:
            across = g.math(
                "ADD", (coverage - 0.5) / seam["seam_coverage_width"], 0.5, clamp=True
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

    flakes = None
    if metallic:
        colour, flakes = metallic_abs(g, at, colour, metal, materials["metallic_abs"])
    surface = {
        "Base Color": colour,
        "Roughness": roughness,
        "IOR": plastic["index_of_refraction"],
        "Normal": g.node("ShaderNodeBump", {"Distance": 1e-6, "Height": relief})("Normal"),
        # Light gets the further inside the plastic, the less of it the pigment takes.
        "Subsurface Weight": plastic["subsurface_weight"],
        "Subsurface Radius": colour,
        "Subsurface Scale": plastic["subsurface_radius_mm"] / 1000,
    }
    # Blender's default method for that light, a random walk, darkens the palette.
    shader = g.node("ShaderNodeBsdfPrincipled", surface, subsurface_method="BURLEY")("BSDF")
    if flakes:
        shader = g.node("ShaderNodeAddShader", {"Shader": shader, "Shader_001": flakes})("Shader")
    return g.finish(shader)


def metallic_abs(g, at, colour, metal, numbers):
    """What aluminium flakes add where the plastic is metallic: the body's colour, darker along the
    weld lines, and the shader of the flakes' own reflections."""
    flakes, marbling, welds = numbers["flakes"], numbers["marbling"], numbers["weld_lines"]

    # Weld lines: the borders of large cells, warped, on each cap as strong as chance has it.
    warped = at + g.noise(at, 0.4, 2.0, "Color") * 1.5
    border = g.cells(warped, 1000 / welds["cell_size_um"], "DISTANCE_TO_EDGE")("Distance")
    line = 1.0 - g.step(border, 0.0, welds["width_um"] / welds["cell_size_um"])
    seed = g.property("seed")
    chance = g.node("ShaderNodeTexWhiteNoise", {"W": seed}, noise_dimensions="1D")("Value")
    weld = line * chance**3.0 * metal
    body = colour * (1.0 - weld * welds["darkening"])

    # Each flake leans its own way, and with those around it as the melt flowed.
    cells = g.cells(at, 1000 / flakes["spacing_um"])
    flow = g.noise(at, 1000 / marbling["patch_size_um"], 4.0, "Color", distortion=1.5)
    lean = (cells("Color") * 2.0 - 1.0) * flakes["max_tilt_slope"]
    lean = lean + (flow * 2.0 - 1.0) * marbling["max_tilt_slope"]
    spaces = {"vector_type": "VECTOR", "convert_from": "OBJECT", "convert_to": "WORLD"}
    lean = g.node("ShaderNodeVectorTransform", {"Vector": lean}, **spaces)("Vector")
    surface = g.node("ShaderNodeNewGeometry")
    normal = surface("Normal")
    lean = lean - normal * g.math("DOT_PRODUCT", lean, normal, output="Value")
    normal = g.math("NORMALIZE", normal + lean)

    # Some lie too deep to glint, the others are the brighter the higher they lie.
    dice = g.random(cells("Position"))
    glints = g.math("LESS_THAN", dice("Value"), flakes["visible_share"])
    brightness = g.split(dice("Color"))[0] * 0.7 + 0.3
    strength = glints * brightness * metal * (1.0 - weld) * flakes["reflectance"]
    red, green, blue = g.split(colour)
    brightest = g.math("MAXIMUM", g.math("MAXIMUM", red, green), g.math("MAXIMUM", blue, 1e-4))
    tint = g.mix(flakes["tint"], (1.0, 1.0, 1.0, 1.0), colour / brightest, "Color") * strength
    inputs = {"Color": tint, "Roughness": flakes["roughness"], "Normal": normal}
    mirror = g.node("ShaderNodeBsdfGlossy", inputs, distribution="MULTI_GGX")("BSDF")

    # The kit sheet's key light is off for reflections (see `RIG`), but flakes live off it. So its
    # image in them is worked out here: a lobe as wide as their roughness.
    towards = to_light(*KEY_LIGHT)
    away = surface("Incoming") * -1.0
    aligned = g.math(
        "DOT_PRODUCT", g.math("REFLECT", away, normal), tuple(towards), output="Value"
    )
    lobe = g.math("MAXIMUM", aligned, 0.0) ** (2 / flakes["roughness"] ** 2)
    inputs = {"Color": tint, "Strength": lobe * g.property("flake_light", of="VIEW_LAYER")}
    glint = g.node("ShaderNodeEmission", inputs)("Emission")
    return body, g.node("ShaderNodeAddShader", {"Shader": mirror, "Shader_001": glint})("Shader")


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


def existing(file):
    if not file.is_file():
        raise Failure("missing-file", f"{file} is not there")
    return file


def check_name(name, source):
    """A name that becomes part of a file's name must not lead to another folder, and has to do on
    every system."""
    is_fit = (
        isinstance(name, str)
        and name == name.strip()
        and name != ""
        and not name.endswith(".")
        and not any(c in FORBIDDEN or unicodedata.category(c) == "Cc" for c in name)
        and name.split(".")[0].rstrip().upper() not in DEVICES
    )
    if not is_fit:
        raise Failure("unsafe-name", f"{source}: {name!r} cannot be part of a file's name")


def check_path(name, folder):
    """A file that the manifest names has to be in its folder, also if it is a link. `folder` is
    resolved."""
    is_inside = (
        isinstance(name, str)
        and not any(c in "\\:\0" for c in name)
        and not name.startswith("/")
        and ".." not in name.split("/")
        and (folder / name).resolve().is_relative_to(folder)
    )
    if not is_inside:
        message = f"{folder / 'manifest.json'}: {name!r} is not a file in the export's folder"
        raise Failure("path-outside-export", message)


def read_manifest(folder):
    """The manifest in a resolved folder. Its paths stay in there, and its names can name files."""
    file = existing(folder / "manifest.json")
    try:
        manifest = json.loads(file.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise Failure("unreadable-manifest", f"{file}: {error}") from error
    version = manifest.get("schema_version")
    if version != SCHEMA_VERSION:
        message = f"{file} has schema version {version}, and this script reads {SCHEMA_VERSION}"
        raise Failure("unknown-schema-version", message)
    cameras = (manifest.get("kit_sheet") or {"cameras": []})["cameras"]
    if not cameras and not manifest["placements"]:
        raise Failure("nothing-to-show", f"{file} has neither a kit sheet nor a placement")
    for name in (manifest["slug"], *(e["name"] for e in cameras + manifest["placements"])):
        check_name(name, file)
    cases = (placed["case"] for placed in manifest["placements"] if placed.get("case"))
    for entry in (*manifest["meshes"].values(), *cases):
        check_path(entry["file"], folder)
    check_path(manifest["atlas"]["image"], folder)
    return manifest


def new_collection(name, parent):
    collection = bpy.data.collections.new(name)
    parent.children.link(collection)
    return collection


def add_object(name, data, matrix, collection):
    """A new object where a matrix of the manifest has it, which is in millimetres."""
    item = bpy.data.objects.new(name, data)
    collection.objects.link(item)
    matrix = Matrix(matrix)
    matrix.translation /= 1000
    item.matrix_world = matrix
    return item


def check_mesh_file(file):
    """A mesh file has to be a GLB with everything in it. With a `uri` in its JSON, or as a .gltf,
    it could have Blender read any other file."""

    def without_uri(entry):
        if "uri" in entry:
            raise ValueError(f"it has something in another file, {entry['uri']!r}")
        return entry

    data = file.read_bytes()
    try:
        magic, version, size, length, kind = struct.unpack_from("<4sIII4s", data)
        if (magic, version, size, kind) != (b"glTF", 2, len(data), b"JSON"):
            raise ValueError("it is not a whole GLB file")
        json.loads(str(data[20 : 20 + length], "utf-8"), object_hook=without_uri)
    except (struct.error, ValueError) as error:
        raise Failure("bad-mesh-file", f"{file} cannot be used: {error}") from error


def import_nodes(file):
    """The meshes of a glTF file, by their nodes' names. Blender turns glTF's y up into z up and
    its UVs' v upwards, and glTF is in metres as a scene is."""
    check_mesh_file(existing(file))
    bpy.ops.import_scene.gltf(filepath=str(file))
    nodes = {}
    for imported in list(bpy.context.scene.objects):
        nodes[imported.name] = imported.data
        bpy.data.objects.remove(imported)
    return nodes


def node_of(nodes, entry):
    mesh = nodes[entry["file"]].get(entry["node"])
    if mesh is None:
        raise Failure("missing-mesh", f"{entry['file']} has no node '{entry['node']}'")
    return mesh


def import_meshes(folder, manifest):
    """The caps' meshes by their id, and with their slots emptied for the caps' own materials. And
    the keyboards' cases by their placement's name, with the materials that they come in."""
    entries = manifest["meshes"]
    cases = {p["name"]: p["case"] for p in manifest["placements"] if p.get("case")}
    files = dict.fromkeys(entry["file"] for entry in (*entries.values(), *cases.values()))
    nodes = {file: import_nodes(folder / file) for file in files}
    meshes = {name: node_of(nodes, entry) for name, entry in entries.items()}
    for name, mesh in meshes.items():
        mesh.name = name
        for slot in range(len(mesh.materials)):
            mesh.materials[slot] = None
    return meshes, {name: node_of(nodes, entry) for name, entry in cases.items()}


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

# The suns: azimuth (0 from the back, 90 from the right) and elevation in degrees,
# share of the light on a flat top, angular size in degrees, and whether surfaces mirror it. The
# first two light the plastic's own colour only, as through crossed polarisers, because colours are
# measured without gloss. The last is so low that the tops mirror it away from the camera: it
# draws the edges.
KEY_LIGHT = (-40, 64)
RIG = {
    "Key": (*KEY_LIGHT, 0.58, 20, False),
    "Fill": (145, 60, 0.30, 40, False),
    "Rim": (60, 20, 0.12, 6, True),
}
RIG_SCALE = 1.03  # near what the calibration finds, as the plastic's gloss takes some light
CAMERA_HEIGHT_MM = 1000
SHEET_SIZE = 10.0  # m


def to_light(azimuth, elevation):
    """The direction a light comes from."""
    level = cos(radians(elevation))
    turn = radians(azimuth)
    return Vector((sin(turn) * level, cos(turn) * level, sin(radians(elevation))))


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
    entry = placed["camera"]
    camera = add_camera(placed["name"], entry, entry["matrix"], studio)
    camera.data.lens, camera.data.sensor_width = entry["lens_mm"], entry["sensor_width_mm"]
    return scene


def new_scene(name, manifest):
    """A scene for Cycles, with a view that shows a material's colour as the same on screen."""
    scene = bpy.data.scenes.new(name)
    scene["slug"], scene["flake_light"] = manifest["slug"], FLAKE_LIGHT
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


def cameras_of(scene):
    return [item for item in scene.objects if item.type == "CAMERA"]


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
        sample = re.search(r"Sample (\d+)/(\d+)", stats)
        if sample and time.monotonic() - last > 1:
            last = time.monotonic()
            emit("progress", task=task, done=int(sample[1]), of=int(sample[2]))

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

PROBE_PIXEL_MM = 0.3
PROBE_REACH = 2  # pixels on each side of a probe that count as well
PROBE_SAMPLES = 256
MEAN_LIMIT, MAX_LIMIT = 0.6, 1.0  # of all differences: under 1, nobody sees them side by side


def srgb(colour):
    """`#RRGGBB` as gamma-encoded numbers, 0 to 1."""
    return np.array([int(colour[i : i + 2], 16) for i in (1, 3, 5)]) / 255


def linear(encoded):
    return np.where(encoded <= 0.04045, encoded / 12.92, ((encoded + 0.055) / 1.055) ** 2.4)


def lab(light):
    """CIE Lab (D65) of linear light with sRGB primaries."""
    to_xyz = [
        [0.4124564, 0.3575761, 0.1804375],
        [0.2126729, 0.7151522, 0.0721750],
        [0.0193339, 0.1191920, 0.9503041],
    ]
    share = light @ np.transpose(to_xyz) / (0.95047, 1.0, 1.08883)
    x, y, z = np.moveaxis(
        np.where(share > 216 / 24389, np.cbrt(share), (24389 / 27 * share + 16) / 116), -1, 0
    )
    return 116 * y - 16, 500 * (x - y), 200 * (y - z)


def delta_e(first, second):
    """The CIEDE2000 difference of two colours, or of two arrays of them, in Lab."""

    def saturation(chroma):
        return np.sqrt(chroma**7 / (chroma**7 + 25.0**7))

    (l1, a1, b1), (l2, a2, b2) = first, second
    stretch = 1.5 - 0.5 * saturation((np.hypot(a1, b1) + np.hypot(a2, b2)) / 2)
    c1, c2 = np.hypot(a1 * stretch, b1), np.hypot(a2 * stretch, b2)
    h1 = np.degrees(np.arctan2(b1, a1 * stretch)) % 360
    h2 = np.degrees(np.arctan2(b2, a2 * stretch)) % 360
    turn = np.where(np.abs(h2 - h1) > 180, h2 - h1 - 360 * np.sign(h2 - h1), h2 - h1)
    grey = c1 * c2 == 0
    turn = np.where(grey, 0, turn)
    hue = np.where(grey, h1 + h2, (h1 + turn / 2) % 360)
    light, chroma = (l1 + l2) / 2 - 50, (c1 + c2) / 2

    def wave(times, phase):
        return np.cos(np.radians(times * hue + phase))

    weight = 1 - 0.17 * wave(1, -30) + 0.24 * wave(2, 0) + 0.32 * wave(3, 6) - 0.20 * wave(4, -63)
    dl = (l2 - l1) / (1 + 0.015 * light**2 / np.sqrt(20 + light**2))
    dc = (c2 - c1) / (1 + 0.045 * chroma)
    dh = 2 * np.sqrt(c1 * c2) * np.sin(np.radians(turn / 2)) / (1 + 0.015 * chroma * weight)
    blue = np.radians(60 * np.exp(-(((hue - 275) / 25) ** 2)))
    return np.sqrt(dl**2 + dc**2 + dh**2 - 2 * saturation(chroma) * np.sin(blue) * dc * dh)


def measure(scene, camera, probes):
    """The sRGB colours that a camera sees at some probes: the median of each one's patch."""
    look_through(scene, camera)
    low, high = np.array(camera["lo_mm"]), np.array(camera["hi_mm"])
    size = np.ceil((high - low) / PROBE_PIXEL_MM).astype(int)
    scene.render.resolution_x, scene.render.resolution_y = size.tolist()
    with tempfile.TemporaryDirectory() as folder:
        file = Path(folder) / "probes.png"
        render(scene, file, "16", PROBE_SAMPLES, "colour check")
        image = bpy.data.images.load(str(file))
        # The numbers of the file, which are what a viewer gets to see.
        image.colorspace_settings.name = "Non-Color"
        width, height = image.size
        pixels = np.empty(width * height * image.channels, np.float32)
        image.pixels.foreach_get(pixels)
        bpy.data.images.remove(image)
    pixels = pixels.reshape(height, width, -1)[..., :3]
    points = np.array([probe["point_mm"][:2] for probe in probes])
    columns, rows = ((points - low) / (high - low) * (width, height)).astype(int).T
    reach = PROBE_REACH
    patches = [
        pixels[y - reach : y + reach + 1, x - reach : x + reach + 1].reshape(-1, 3)
        for x, y in zip(columns, rows)
    ]
    return np.array([np.median(patch, axis=0) for patch in patches], np.float64)


def who_sees(probes, scene):
    """Cameras, each with the probes to measure in its picture. As few as see all that any does."""
    kits = {item["cap"]: item["kit"] for item in scene.objects if "cap" in item}
    plan = []
    for camera in sorted(cameras_of(scene), key=lambda camera: -len(camera["kits"])):
        seen = [probe for probe in probes if kits[probe["cap"]] in list(camera["kits"])]
        probes = [probe for probe in probes if probe not in seen]
        if seen:
            plan.append((camera, seen))
    return plan


def calibrate(scene, plan):
    """Set the rig so that the probes' colours come out closest to what they should be. Returns
    the scale it found and, for each probe: its cap, the colour wanted, the colour rendered, the
    CIEDE2000 difference and, on metallic plastic, the difference with the flakes' glints."""
    caps = {item["cap"]: item for item in scene.objects if "cap" in item}
    names = [probe["cap"] for _, seen in plan for probe in seen]
    wanted = [probe["reference"] for _, seen in plan for probe in seen]
    metallic = [bool(caps[name]["cap_metallic"]) for name in names]
    wanted_lab = lab(linear(np.array([srgb(colour) for colour in wanted])))

    def rendered(flake_light):
        scene["flake_light"] = flake_light
        return np.concatenate([measure(scene, camera, seen) for camera, seen in plan])

    # A picture is as bright as its lights, so one tells how all others would come out.
    factors = np.linspace(0.8, 1.25, 4501)
    light = np.clip(linear(rendered(0.0)) * factors[:, None, None], 0, 1)
    scale = RIG_SCALE * factors[np.argmin(delta_e(wanted_lab, lab(light)).mean(axis=1))]
    set_rig(scale)
    # The palette has the colour of the plastic itself, so that is what counts: without glints.
    plain = rendered(0.0)
    glinting = rendered(FLAKE_LIGHT) if any(metallic) else plain
    scene["flake_light"] = FLAKE_LIGHT
    off, off_glinting = (delta_e(wanted_lab, lab(linear(c))).tolist() for c in (plain, glinting))
    with_glints = [d if m else None for d, m in zip(off_glinting, metallic)]
    return scale, list(zip(names, wanted, plain, off, with_glints, strict=True))


def write_colour_report(file, name, scale, results):
    """Every probe, the worst first."""
    results = sorted(results, key=lambda result: -result[3])
    off = [result[3] for result in results]
    mean, worst = sum(off) / len(off), off[0]
    lines = [
        f"{name}: rendered cap tops against their palette colours, CIEDE2000",
        f"mean {mean:.2f}, max {worst:.2f} over {len(off)} caps, rig at {scale:.4f}",
    ]
    glints = [result[4] for result in results if result[4] is not None]
    if glints:
        average = sum(glints) / len(glints)
        lines += [
            f"The metallic ones ({len(glints)}) are measured without the glints of their flakes.",
            f"Pictures show them, which lightens: mean {average:.2f}, max {max(glints):.2f}.",
        ]
    width = max(len(result[0]) for result in results)
    lines += ["", f"{'cap':{width}}  wanted   rendered    dE" + "  with glints" * bool(glints)]
    for cap, wanted, got, difference, glinting in results:
        shown = "#" + "".join(f"{round(255 * channel):02X}" for channel in got)
        line = f"{cap:{width}}  {wanted}  {shown}  {difference:5.2f}"
        lines.append(line + (f"  {glinting:11.2f}" if glinting is not None else ""))
    file.write_text("\n".join(lines) + "\n", encoding="utf-8")
    emit("colour", mean=round(mean, 3), max=round(worst, 3), worst=results[0][0], file=str(file))
    if mean > MEAN_LIMIT or worst > MAX_LIMIT:
        message = f"the limits are a mean of {MEAN_LIMIT} and a maximum of {MAX_LIMIT}"
        emit("warning", code="colours-off", message=message)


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
            write_colour_report(report, manifest["name"], *calibrate(scenes[0], plan))
        else:
            emit("warning", code="no-probes", message="no picture shows a colour to measure")

    # As it should open: each scene ready to render the picture with most in it.
    for scene in scenes:
        look_through(scene, max(cameras_of(scene), key=lambda camera: len(camera.get("kits", ""))))
    bpy.context.window.scene = scenes[0]
    bpy.data.scenes.remove(staging)
    bpy.context.preferences.filepaths.save_version = 0
    file = folder / f"{manifest['slug']}.blend"
    bpy.ops.wm.save_as_mainfile(filepath=str(file), compress=True)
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


def choose(kind, names, known):
    for name in names:
        if name not in known:
            message = f"there is no {kind} '{name}' (there are: {', '.join(known) or 'none'})"
            raise Failure(f"unknown-{kind}", message)
    return [known[name] for name in names]


def render_pictures(blend, folder, cameras, placements, preset, samples, cpu):
    bpy.ops.wm.open_mainfile(filepath=str(existing(blend.resolve())))
    choose_device(cpu)
    folder = folder.resolve()
    folder.mkdir(parents=True, exist_ok=True)
    settings = PRESETS[preset]
    samples = samples or settings["samples"]

    def take(camera, shown, name, samples):
        started = time.monotonic()
        scene = camera.users_scene[0]
        look_through(scene, camera, settings["percentage"])
        file = folder / f"{scene['slug']}_{name}_{preset}.png"
        render(scene, file, settings["depth"], samples, f"{camera['name']} {shown}")
        fields = {
            "camera": camera["name"],
            "pass": shown,
            "size_px": [side * settings["percentage"] // 100 for side in camera["size_px"]],
            "samples": samples,
            "seconds": round(time.monotonic() - started, 1),
        }
        emit("rendered", file=str(file), **fields)

    found = [camera for scene in bpy.data.scenes for camera in cameras_of(scene)]
    for camera in found:
        # Anybody may have changed them since `build`.
        for name in (camera.users_scene[0].get("slug"), camera.get("name")):
            check_name(name, blend)
    of_kits = {camera["name"]: camera for camera in found if "kits" in camera}
    of_keyboards = {camera["name"]: camera for camera in found if "kits" not in camera}
    if not cameras and not placements:
        cameras, placements = of_kits, of_keyboards
    of_kits = choose("camera", cameras, of_kits)
    of_keyboards = choose("placement", placements, of_keyboards)
    for camera in of_kits:
        take(camera, "beauty", camera["name"], samples)
    for camera in of_keyboards:
        take(camera, "keyboard", f"layout_{camera['name']}", samples)
    for scene in {camera.users_scene[0] for camera in of_kits}:
        cast_shadows(scene)
    for camera in of_kits:
        # Shadows are smooth, and soon free of noise.
        take(camera, "shadow", f"{camera['name']}_shadow", max(samples // 4, 1))


def main(arguments):
    parser = argparse.ArgumentParser(prog="fusio_cycles.py", description=__doc__.split("\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    command = commands.add_parser("build", help="make a .blend file of an export")
    command.add_argument("export", type=Path, help="the folder with manifest.json")
    command.add_argument("--no-colour-check", action="store_true", help="do not calibrate")
    command = commands.add_parser("render", help="render the pictures of a .blend file")
    command.add_argument("blend", type=Path)
    command.add_argument("-o", "--output", type=Path, required=True, metavar="DIR")
    command.add_argument("--camera", action="append", default=[], metavar="NAME")
    command.add_argument("--placement", action="append", default=[], metavar="NAME")
    command.add_argument("--preset", choices=PRESETS, default="preview")
    command.add_argument("--samples", type=int, metavar="N", help="instead of the preset's own")
    for command in commands.choices.values():
        command.add_argument("--cpu", action="store_true", help="leave the graphics card alone")
    options = parser.parse_args(arguments)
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
