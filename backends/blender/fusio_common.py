# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 Fusio Contributors
"""Shared validation, colour math, mesh import, and scene helpers for Fusio's Blender backends.

Imported by `fusio_cycles.py` and `fusio_octane.py` from their own directory; depends only on
Python's standard library, `bpy`, `numpy`, and `mathutils`.
"""

import argparse
from dataclasses import dataclass
import json
import os
import re
import shutil
import struct
import tempfile
import time
import unicodedata
from contextlib import contextmanager
from math import cos, radians, sin
from pathlib import Path

import bpy
import numpy as np
from mathutils import Matrix, Vector

SCHEMA_VERSION = 1
PRESETS = {
    "preview": {"percentage": 50, "samples": 256, "depth": "8"},
    "final": {"percentage": 100, "samples": 1024, "depth": "16"},
}
# What a file's name cannot have, or be, on one system or another.
FORBIDDEN = '/\\:*?"<>|'
DEVICES = {"CON", "PRN", "AUX", "NUL"}
DEVICES |= {port + n for port in ("COM", "LPT") for n in "123456789¹²³"}

INKS = ("legend", "sub", "sub2")  # as the atlas's red, green and blue
INSIDE_FROM_U = 1.5  # between the UVs of a cap's top and those of its inside, which start at 2
FLAKE_LIGHT = 1.0  # how strongly metallic plastic mirrors the light that is for it alone
FLOW_LINES = 4  # that a cap can have behind its legend

# The suns: azimuth (0 from the back, 90 from the right) and elevation in degrees,
# share of the light on a flat top, angular size in degrees, and whether surfaces mirror it. The
# first two light the plastic's own colour only, as through crossed polarisers, because colours are
# measured without gloss. The last is so low that the tops mirror it away from the camera: it
# draws the edges.
RIG = {
    "Key": (-40, 64, 0.58, 20, False),
    "Fill": (145, 60, 0.30, 40, False),
    "Rim": (60, 20, 0.12, 6, True),
}
# The suns that light a plastic's colour cannot be seen in it, and metal without something to mirror
# is black. So metallic plastic has a light of its own, which its shader works out: an arch on the
# left, from low up to overhead. No front wall mirrors it, so those go dark, as they do in photographs.
# Its azimuths and elevations, how wide it is in degrees, and how wide its bright middle, which is
# what the flakes glint in.
SHEEN_ARCH = ((-55, 28), (-55, 58), (-55, 86))
SHEEN_ARCH_WIDTH, FLAKE_GLINT_WIDTH = 70, 26
CAMERA_HEIGHT_MM = 1000
SHEET_SIZE = 10.0  # m

PROBE_PIXEL_MM = 0.3
PROBE_REACH = 2  # pixels on each side of a probe that count as well
MEAN_LIMIT, MAX_LIMIT = 0.6, 1.0  # of all differences: under 1, nobody sees them side by side


class Failure(Exception):
    """Something that the caller should hear about, with a stable code."""

    def __init__(self, code, message):
        super().__init__(message)
        self.code = code


def emit(event, **fields):
    print("FUSIO", json.dumps({"event": event, **fields}), flush=True)


# --------------------------------------------------------------------------------- validation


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
    of_keyboards = [entry for placed in manifest["placements"] for entry in placed.get("cameras", [])]
    named = cameras + manifest["placements"] + of_keyboards
    for name in (manifest.get("slug"), *(entry.get("name") for entry in named)):
        check_name(name, file)
    cases = (placed["case"] for placed in manifest["placements"] if placed.get("case"))
    for entry in (*manifest["meshes"].values(), *cases):
        check_path(entry["file"], folder)
    check_path(manifest["atlas"]["image"], folder)
    return manifest


def check_mesh_file(file):
    """A mesh file has to be a GLB v2 with everything in it. With a `uri` in its JSON, or as a
    .gltf, it could have Blender read any other file."""

    def without_uri(entry):
        if "uri" in entry:
            raise ValueError(f"it has something in another file, {entry['uri']!r}")
        return entry

    data = file.read_bytes()
    try:
        magic, version, size, length, kind = struct.unpack_from("<4sIII4s", data)
        if (
            (magic, version, size, kind) != (b"glTF", 2, len(data), b"JSON")
            or 20 + length > len(data)
        ):
            raise ValueError("it is not a whole GLB file")
        json.loads(str(data[20 : 20 + length], "utf-8"), object_hook=without_uri)
    except (struct.error, ValueError, RecursionError) as error:
        raise Failure("bad-mesh-file", f"{file} cannot be used: {error}") from error


# ---------------------------------------------------------------------------- scene & meshes


def new_collection(name, parent=None):
    collection = bpy.data.collections.new(name)
    if parent is not None:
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


def import_nodes(file):
    """The meshes of a glTF file, by their nodes' names. Blender turns glTF's y up into z up and
    its UVs' v upwards, and glTF is in metres as a scene is."""
    check_mesh_file(existing(file))
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(file))
    imported = set(bpy.data.objects) - before
    nodes = {}
    for item in imported:
        if item.type == "MESH":
            nodes[item.name] = item.data
        bpy.data.objects.remove(item, do_unlink=True)
    return nodes


def node_of(nodes, entry):
    mesh = nodes[entry["file"]].get(entry["node"])
    if mesh is None:
        raise Failure("missing-mesh", f"{entry['file']} has no node '{entry['node']}'")
    return mesh


def import_meshes(folder, manifest):
    """The caps' meshes by their id, and the keyboards' cases by their placement's name."""
    entries = manifest["meshes"]
    cases = {p["name"]: p["case"] for p in manifest["placements"] if p.get("case")}
    files = dict.fromkeys(entry["file"] for entry in (*entries.values(), *cases.values()))
    nodes = {file: import_nodes(folder / file) for file in files}
    meshes = {name: node_of(nodes, entry) for name, entry in entries.items()}
    return meshes, {name: node_of(nodes, entry) for name, entry in cases.items()}


def to_light(azimuth, elevation):
    """The direction a light comes from."""
    level = cos(radians(elevation))
    turn = radians(azimuth)
    return Vector((sin(turn) * level, cos(turn) * level, sin(radians(elevation))))


def keyboard_cameras(placed):
    """The cameras of a placement by the names of their pictures: its own name, or, if there are
    several, with the camera's after it."""
    several = placed.get("cameras")
    if not several:
        return {placed["name"]: placed["camera"]}
    return {f"{placed['name']}_{entry['name']}": entry["camera"] for entry in several}


def flow_properties(cap):
    """The flow marks of a cap of the manifest as properties of its object, three numbers in each. A
    line that it does not have has no strength."""
    marks = cap.get("flow_marks") or {"lines": [], "arcs": []}
    found = {f"flow_line_{i}_{end}": [0.0] * 3 for i in range(FLOW_LINES) for end in ("from", "to")}
    found |= {f"flow_arc_{side}": [0.0] * 3 for side in ("left", "right")}
    for i, line in enumerate(marks["lines"][:FLOW_LINES]):
        found[f"flow_line_{i}_from"] = [*map(float, line["from_mm"]), float(line["strength"])]
        found[f"flow_line_{i}_to"] = [*map(float, line["to_mm"]), float(line.get("end_y_mm", -1000))]
    for side, arc in zip(("left", "right"), marks["arcs"]):
        found[f"flow_arc_{side}"] = [float(arc[k]) for k in ("foot_x_mm", "lean", "strength")]
    return found


def cameras_of(scene):
    return [item for item in scene.objects if item.type == "CAMERA"]


def choose(kind, names, known):
    for name in names:
        if name not in known:
            message = f"there is no {kind} '{name}' (there are: {', '.join(known) or 'none'})"
            raise Failure(f"unknown-{kind}", message)
    return [known[name] for name in names]


def load_pixels(path):
    """Load an image file as a raw Non-Color (height, width, channels) float32 array."""
    image = bpy.data.images.load(str(path))
    try:
        image.colorspace_settings.name = "Non-Color"
        width, height = image.size
        pixels = np.empty(width * height * image.channels, np.float32)
        image.pixels.foreach_get(pixels)
        return pixels.reshape(height, width, -1)
    finally:
        bpy.data.images.remove(image)


_temporary_folders = set()


@contextmanager
def temporary_folder():
    """A folder for as long as it is needed. `remove_temporary_folders` is for a script that ends
    without coming back here."""
    with tempfile.TemporaryDirectory() as name:
        folder = Path(name)
        _temporary_folders.add(folder)
        try:
            yield folder
        finally:
            _temporary_folders.discard(folder)


def remove_temporary_folders():
    for folder in _temporary_folders:
        shutil.rmtree(folder, ignore_errors=True)


def save_blend_atomic(file):
    """Write a compressed .blend file via a sibling temporary file and atomic rename."""
    bpy.context.preferences.filepaths.save_version = 0
    tmp_file = file.parent / f".{file.name}.{os.getpid()}.tmp"
    try:
        bpy.ops.wm.save_as_mainfile(filepath=str(tmp_file), compress=True)
        tmp_file.replace(file)
    except Exception:
        tmp_file.unlink(missing_ok=True)
        raise


def parse_sample_progress(stats):
    """Extract (done, of) sample counts from Blender Cycles or Octane render_stats strings."""
    match = re.search(r"Sample:? (\d+)/(\d+)", stats)
    return (int(match[1]), int(match[2])) if match else None


# ---------------------------------------------------------------------------------- colour math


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


def format_hex(rgb):
    return "#" + "".join(f"{round(255 * min(max(channel, 0.0), 1.0)):02X}" for channel in rgb)


def measure_probes(scene, camera, probes, samples, look_through_fn, render_fn):
    """The sRGB colours that a camera sees at some probes: the median of each one's patch."""
    look_through_fn(scene, camera)
    low, high = np.array(camera["lo_mm"]), np.array(camera["hi_mm"])
    size = np.ceil((high - low) / PROBE_PIXEL_MM).astype(int)
    scene.render.resolution_x, scene.render.resolution_y = size.tolist()
    with temporary_folder() as folder:
        file = folder / "probes.png"
        render_fn(scene, file, "16", samples, "colour check")
        pixels = load_pixels(file)[..., :3]
    height, width = pixels.shape[:2]
    points = np.array([probe["point_mm"][:2] for probe in probes])
    columns, rows = ((points - low) / (high - low) * (width, height)).astype(int).T
    reach = PROBE_REACH
    patches = [
        pixels[y - reach : y + reach + 1, x - reach : x + reach + 1].reshape(-1, 3)
        for x, y in zip(columns, rows)
    ]
    return np.array([np.median(patch, axis=0) for patch in patches], np.float64)


def run_calibration(caps, plan, rig_scale, factors, set_rig_fn, set_flake_light_fn, measure_fn):
    """Calibrate rig scale over `(scene, camera, probes)` tuples and return `(scale, results)`."""
    names = [probe["cap"] for _, _, seen in plan for probe in seen]
    wanted = [probe["reference"] for _, _, seen in plan for probe in seen]
    metallic = [bool(caps[name]["cap_metallic"]) for name in names]
    wanted_lab = lab(linear(np.array([srgb(colour) for colour in wanted])))

    def rendered(flake_light):
        set_flake_light_fn(flake_light)
        return np.concatenate([measure_fn(scene, camera, seen) for scene, camera, seen in plan])

    try:
        light = np.clip(linear(rendered(0.0)) * factors[:, None, None], 0, 1)
        scale = rig_scale * factors[np.argmin(delta_e(wanted_lab, lab(light)).mean(axis=1))]
        set_rig_fn(scale)
        plain = rendered(0.0)
        glinting = rendered(FLAKE_LIGHT) if any(metallic) else plain
    finally:
        set_flake_light_fn(FLAKE_LIGHT)
    off, off_glinting = (delta_e(wanted_lab, lab(linear(c))).tolist() for c in (plain, glinting))
    with_glints = [d if m else None for d, m in zip(off_glinting, metallic)]
    return scale, list(zip(names, wanted, plain, off, with_glints, strict=True))


def write_colour_report(file, name, scale, results, label="", emit_fn=emit):
    """Write colour calibration results (worst first) and emit colour/warning events."""
    results = sorted(results, key=lambda result: -result[3])
    off = [result[3] for result in results]
    mean, worst = sum(off) / len(off), off[0]
    suffix = f" ({label})" if label else ""
    lines = [
        f"{name}: rendered cap tops against their palette colours, CIEDE2000{suffix}",
        f"mean {mean:.2f}, max {worst:.2f} over {len(off)} caps, rig at {scale:.4f}",
    ]
    glints = [result[4] for result in results if result[4] is not None]
    if glints:
        average = sum(glints) / len(glints)
        lines += [
            f"The metallic ones ({len(glints)}) are measured without their sheen, as plain plastic.",
            f"It runs from bright to dark across a top. At these places: mean {average:.2f}, max "
            f"{max(glints):.2f}.",
        ]
    width = max(len(result[0]) for result in results)
    lines += ["", f"{'cap':{width}}  wanted   rendered    dE" + "  with sheen" * bool(glints)]
    for cap, wanted, got, difference, glinting in results:
        shown = format_hex(got)
        line = f"{cap:{width}}  {wanted}  {shown}  {difference:5.2f}"
        lines.append(line + (f"  {glinting:10.2f}" if glinting is not None else ""))
    file.write_text("\n".join(lines) + "\n", encoding="utf-8")
    probes = []
    for cap, wanted, got, difference, glinting in results:
        probe = {"cap": cap, "wanted": wanted, "rendered": format_hex(got), "delta_e": round(difference, 3)}
        probes.append(probe if glinting is None else {**probe, "with_glints": round(glinting, 3)})
    summary = {"mean": round(mean, 3), "max": round(worst, 3), "worst": results[0][0]}
    emit_fn("colour", **summary, rig_scale=round(float(scale), 6), probes=probes, file=str(file))
    if mean > MEAN_LIMIT or worst > MAX_LIMIT:
        message = f"the limits are a mean of {MEAN_LIMIT} and a maximum of {MAX_LIMIT}"
        emit_fn("warning", code="colours-off", message=message)


# ----------------------------------------------------------------------- render & CLI helpers


@dataclass
class RenderHooks:
    """Backend-specific callbacks for `run_render_pictures`."""

    look_through: object
    render: object
    prepare_shadows: object
    after_open: object = None
    before_render: object = None
    emit: object = emit


def run_render_pictures(blend, folder, cameras, placements, preset, samples, hooks):
    """Open `blend`, validate scene/camera names, and render kit beauty, keyboard, and shadow passes."""
    blend = existing(blend.resolve())
    bpy.ops.wm.open_mainfile(filepath=str(blend))
    if hooks.after_open is not None:
        hooks.after_open()
    folder = folder.resolve()
    folder.mkdir(parents=True, exist_ok=True)
    settings = PRESETS[preset]
    samples = samples or settings["samples"]

    def take(camera, shown, name, n_samples):
        started = time.monotonic()
        scene = camera.users_scene[0]
        hooks.look_through(scene, camera, settings["percentage"])
        file = folder / f"{scene['slug']}_{name}_{preset}.png"
        hooks.render(scene, file, settings["depth"], n_samples, f"{camera['name']} {shown}")
        fields = {
            "camera": camera["name"],
            "pass": shown,
            "size_px": [side * settings["percentage"] // 100 for side in camera["size_px"]],
            "samples": n_samples,
            "seconds": round(time.monotonic() - started, 1),
        }
        hooks.emit("rendered", file=str(file), **fields)

    found = [camera for scene in bpy.data.scenes for camera in cameras_of(scene)]
    for camera in found:
        # Anybody may have changed them since `build`.
        placement = camera.get("placement", camera.get("name"))
        for name in (camera.users_scene[0].get("slug"), camera.get("name"), placement):
            check_name(name, blend)
    of_kits = {camera["name"]: camera for camera in found if "kits" in camera}
    of_keyboards = {}
    for camera in (camera for camera in found if "kits" not in camera):
        of_keyboards.setdefault(camera.get("placement", camera["name"]), []).append(camera)
    if not cameras and not placements:
        cameras, placements = of_kits, of_keyboards
    of_kits = choose("camera", cameras, of_kits)
    of_keyboards = choose("placement", placements, of_keyboards)
    if hooks.before_render is not None:
        hooks.before_render()
    for camera in of_kits:
        take(camera, "beauty", camera["name"], samples)
    for camera in (camera for cameras in of_keyboards for camera in cameras):
        take(camera, "keyboard", f"layout_{camera['name']}", samples)
    if of_kits:
        hooks.prepare_shadows({camera.users_scene[0] for camera in of_kits})
        for camera in of_kits:
            # Shadows are smooth, and soon free of noise.
            take(camera, "shadow", f"{camera['name']}_shadow", max(samples // 4, 1))


def build_cli_parser(prog, description, add_common_args=None):
    """Shared `build` / `render` argument parser for Fusio's Blender backend scripts."""
    parser = argparse.ArgumentParser(prog=prog, description=description)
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
    if add_common_args is not None:
        for sub in commands.choices.values():
            add_common_args(sub)
    return parser
