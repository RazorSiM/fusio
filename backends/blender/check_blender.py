# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 Fusio Contributors
"""Does this version of Blender still do what fusio_cycles.py needs? To find out takes seconds:

    blender -b --factory-startup --python-exit-code 1 -P backends/blender/check_blender.py

It makes a tiny export of its own, with two caps and a keyboard, has fusio_cycles.py build and
render that as it would a real one, and looks at the pictures. The last line it prints says `ok`, or
in plain words what is broken, and then the exit code is 1.
"""

import json
import struct
import sys
import tempfile
import time
import traceback
import zlib
from contextlib import contextmanager
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import bpy
import fusio_cycles as cycles
import numpy as np

ORANGE, DARK, BLUE, LIGHT, GREY = "#D9773F", "#3A3340", "#5B7F9C", "#E3DED2", "#9C9088"
SAMPLES = 32  # of the pictures that are looked at
PX = 2  # pixels per mm in them
# Where the caps stand and where things are on them, in mm from left to right and front to back.
# The first ink is at the back left of a cap, the second at the back right.
SOLID, METALLIC = (-12, 0), (12, 0)
FIRST_INK, SECOND_INK, BARE = (-4.5, 4.5), (4.5, 4.5), (0, -4.5)
SIDE, HEIGHT = 18, 8  # of a cap
INSIDE, PATCH = (-24, -14), 8  # a piece whose top is the inside of a cap, and its side
LINING, UNLINED = (-2, 0), (2, 0)  # on it: the plastic of the first ink, and the cap's own
FRAME = (60, 40)  # what the camera of the kit sheet sees, the origin in the middle

MATERIALS = {
    "textured_abs": {
        "index_of_refraction": 1.54,
        "wall_max_normal_z": 0.45,
        "top_min_normal_z": 0.8,
        "top_roughness": 0.17,
        "wall_roughness": 0.45,
        "grain": {
            "dome_spacing_um": [50, 100, 200],
            "dome_height_ratio": 0.14,
            "wall_share": 0.5,
        },
        "subsurface_weight": 1,
        "subsurface_radius_mm": 1,
    },
    "metallic_abs": {
        "flakes": {
            "spacing_um": 20,
            "visible_share": 0.9,
            "max_tilt_slope": 0.2,
            "roughness": 0.3,
            "reflectance": 0.7,
            "tint": 0.8,
        },
        "marbling": {"patch_size_um": 2000, "max_tilt_slope": 0.22},
        "weld_lines": {"cell_size_um": 9000, "width_um": 25, "darkening": 0.3},
    },
    "ink_edge": {"blur_um": 70, "wobble_um": 15},
    "doubleshot": {"seam_coverage_width": 0.35, "seam_depth_um": 1},
    "uv_print": {"roughness": 0.5, "height_um": 2, "texture_fill": 0.1},
    "clear": {"tint": "#FFFFFF", "roughness": 0.03, "index_of_refraction": 1.49},
}

# Where a manifest has names of files, and names that become part of one.
PATHS = [("meshes", "cap", "file"), ("placements", 0, "case", "file"), ("atlas", "image")]
NAMES = [("slug",), ("kit_sheet", "cameras", 0, "name"), ("placements", 0, "name")]
GOOD_NAMES = ["Base (v2)", "Größe", "かな", "v1.2", "Console", "COM10"]
BAD_NAMES = ["../up", "/up", "in\\up", "C:up", "..", ".", "", "end.", " up", "a\nb", "a?"]
BAD_NAMES += ["nul.txt", "Com1", "lpt²", 7]


class Broken(Exception):
    """What does not work any more, in plain words."""


@contextmanager
def step(what):
    """A part of the check. Any error in it is about what it does."""
    try:
        yield
    except cycles.Failure as failure:
        raise Broken(f"{what} fails: {failure}") from failure
    except (Exception, SystemExit) as error:
        if isinstance(error, Broken):
            raise
        traceback.print_exc()
        raise Broken(f"{what} fails: {type(error).__name__}: {error}") from error


def expect(condition, message):
    if not condition:
        raise Broken(message)


# ---------------------------------------------------------------------------------- the export


def png(pixels):
    """The bytes of an 8-bit RGB image, its first row at the top."""
    height, width, _ = pixels.shape
    rows = b"".join(b"\0" + row.tobytes() for row in pixels.astype(np.uint8))
    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    chunks = [(b"IHDR", header), (b"IDAT", zlib.compress(rows)), (b"IEND", b"")]
    data = b"\x89PNG\r\n\x1a\n"
    for kind, body in chunks:
        checksum = zlib.crc32(kind + body)
        data += struct.pack(">I", len(body)) + kind + body + struct.pack(">I", checksum)
    return data


def box(low, high, first_u=0):
    """The faces of a box in mm: each has its normal, corners and UVs. The UVs of its top run from
    (0, 0) at the front left to (1, 1) at the back right, or from another u on, and the sides have
    none of them."""
    low, high = np.array(low, float), np.array(high, float)
    faces = []
    for axis in range(3):
        across, up = (axis + 1) % 3, (axis + 2) % 3
        for side in (-1, 1):
            uvs = [(0, 0), (1, 0), (1, 1), (0, 1)][::side]
            corners = np.empty((4, 3))
            corners[:, axis] = high[axis] if side > 0 else low[axis]
            for corner, (u, v) in zip(corners, uvs):
                corner[across] = high[across] if u else low[across]
                corner[up] = high[up] if v else low[up]
            is_top = axis == 2 and side > 0
            uvs = [(first_u + u, v) for u, v in uvs] if is_top else [(0, 0)] * 4
            faces.append((np.eye(3)[axis] * side, corners, uvs))
    return faces


def glb(name, slots):
    """The bytes of a glTF file with one mesh: the faces of each of its materials. glTF is in
    metres and has y up, and the v of its UVs runs downwards."""
    data, views, accessors, primitives, materials = b"", [], [], [], []

    def add(values, kind, component, **limits):
        nonlocal data
        body = values.tobytes()
        views.append({"buffer": 0, "byteOffset": len(data), "byteLength": len(body)})
        entry = {"bufferView": len(views) - 1, "componentType": component, "type": kind}
        accessors.append({**entry, "count": len(values), **limits})
        data += body
        return len(accessors) - 1

    def upright(vectors):
        x, y, z = np.array(vectors).reshape(-1, 3).T
        return np.stack([x, z, -y], axis=1).astype("<f4")

    for material, (faces, colour) in slots.items():
        points = upright([corners for _, corners, _ in faces]) / np.float32(1000)
        limits = {"min": points.min(axis=0).tolist(), "max": points.max(axis=0).tolist()}
        uvs = np.array([uvs for _, _, uvs in faces], "<f4").reshape(-1, 2)
        uvs[:, 1] = 1 - uvs[:, 1]
        quads = 4 * np.arange(len(faces), dtype="<u4")[:, None]
        indices = (quads + np.array([0, 1, 2, 0, 2, 3], "<u4")).ravel()
        attributes = {
            "POSITION": add(points, "VEC3", 5126, **limits),
            "NORMAL": add(upright([[normal] * 4 for normal, _, _ in faces]), "VEC3", 5126),
            "TEXCOORD_0": add(uvs, "VEC2", 5126),
        }
        entry = {"attributes": attributes, "indices": add(indices, "SCALAR", 5125)}
        primitives.append({**entry, "material": len(materials)})
        plain = {"baseColorFactor": [*linear(colour), 1.0], "metallicFactor": 0}
        materials.append({"name": material, "pbrMetallicRoughness": plain})
    document = {
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"name": name, "mesh": 0}],
        "meshes": [{"name": name, "primitives": primitives}],
        "materials": materials,
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": len(data)}],
    }
    return pack(document, data)


def pack(document, data):
    """The bytes of a GLB file with this JSON and binary data."""
    text = json.dumps(document).encode()
    text += b" " * (-len(text) % 4)
    header = struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(data))
    chunks = struct.pack("<I4s", len(text), b"JSON") + text
    return header + chunks + struct.pack("<I4s", len(data), b"BIN\0") + data


def linear(colour):
    return cycles.linear(cycles.srgb(colour)).tolist()


def matrix(x, y, z):
    return [[1, 0, 0, x], [0, 1, 0, y], [0, 0, 1, z], [0, 0, 0, 1]]


def make_export(folder):
    """What `fusio export` writes, only smaller."""

    def colour(value, finish="solid"):
        return {"hex": value, "linear_rgb": linear(value), "finish": finish}

    def style(cap, inks, process):
        inks = {name: {"colour": colour(ink), "process": process} for name, ink in inks.items()}
        return {"cap": cap, "inks": inks}

    def cap(name, style, position):
        legend = {"cap": [0, 0, 1, 1], "atlas": [0, 0, 1, 1]}
        entry = {"name": name, "kit": "kit", "mesh": "cap", "style": style, "legend_uv": legend}
        return {**entry, "matrix": matrix(*position)}

    def probe(cap, centre, reference):
        point = [centre[0] + BARE[0], centre[1] + BARE[1], HEIGHT]
        return {"cap": cap, "point_mm": point, "reference": reference}

    atlas = np.zeros((64, 64, 3))
    atlas[8:24, 8:24, 0] = atlas[8:24, 40:56, 1] = 255
    (folder / "legends.png").write_bytes(png(atlas))
    half = SIDE / 2
    body = box((-half, -half, 0), (half, half, HEIGHT))
    window = box((-3, -half - 0.5, 1), (3, -half, 5))
    (folder / "caps.glb").write_bytes(glb("cap", {"keycap": (body, GREY), "clear": (window, GREY)}))
    # As the UVs inside a hollow cap are, those of its top start at 2.
    inside = box((-PATCH / 2, -PATCH / 2, 0), (PATCH / 2, PATCH / 2, HEIGHT), first_u=2)
    (folder / "inside.glb").write_bytes(glb("inside", {"keycap": (inside, GREY)}))
    # In the atlas, a place without ink, and one whose left half is the first ink.
    nowhere, half_inked = [0.45, 0.45, 0.55, 0.55], [0.125, 0.625, 0.625, 0.875]
    turned_over = {
        **cap("three", "solid", (*INSIDE, 0)),
        "mesh": "inside",
        "legend_uv": {"cap": [0, 0, 1, 1], "atlas": nowhere},
        "underside_uv": {"cap": [2, 0, 3, 1], "atlas": half_inked},
    }
    case = box((-25, -15, 0), (25, 15, 4))
    (folder / "case_desk.glb").write_bytes(glb("case", {"case": (case, BLUE)}))

    size = [2 * PX * side for side in FRAME]
    grain = {"bump_scale": [1, 1, 1], "added_roughness": 0}
    low, high = [-side / 2 for side in FRAME], [side / 2 for side in FRAME]
    camera = {"name": "Both", "kits": ["kit"], "lo_mm": low, "hi_mm": high}
    lens = {"matrix": matrix(0, 0, 500), "lens_mm": 360, "sensor_width_mm": 36}
    inks = {"legend": DARK, "sub": LIGHT, "sub2": LIGHT}
    printed = {"legend": LIGHT, "sub": DARK, "sub2": DARK}
    manifest = {
        "schema_version": cycles.SCHEMA_VERSION,
        "name": "Check",
        "slug": "check",
        "backdrop": colour(GREY),
        "styles": {
            "solid": style(colour(ORANGE), inks, "doubleshot"),
            "metallic": style(colour(BLUE, "metallic"), printed, "uv-print"),
        },
        "materials": MATERIALS,
        "atlas": {"image": "legends.png", "size_px": [64, 64], "px_per_mm": 64 / SIDE},
        "meshes": {
            "cap": {"file": "caps.glb", "node": "cap", "material_slots": ["keycap", "clear"]},
            "inside": {"file": "inside.glb", "node": "inside", "material_slots": ["keycap"]},
        },
        "kit_sheet": {
            "caps": [
                cap("one", "solid", (*SOLID, 0)),
                cap("two", "metallic", (*METALLIC, 0)),
                turned_over,
            ],
            "cameras": [{**camera, "size_px": size, "grain_filter": grain}],
            "probes": [probe("one", SOLID, ORANGE), probe("two", METALLIC, BLUE)],
        },
        "placements": [
            {
                "name": "desk",
                "caps": [cap("placed", "solid", (0, 0, 4))],
                "case": {"file": "case_desk.glb", "node": "case", "matrix": matrix(0, 0, 0)},
                "camera": {**lens, "size_px": size, "grain_filter": grain},
            }
        ],
    }
    (folder / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")


# ------------------------------------------------------------------- exports of somebody else's


def expect_refusal(code, what, command, *arguments):
    try:
        command(*arguments)
    except cycles.Failure as failure:
        expect(failure.code == code, f"{what} is refused for something else: {failure}")
    else:
        raise Broken(f"{what} is not refused")


def check_manifests(folder):
    """Nothing that a manifest names is outside its folder, or would be written there."""
    file = folder / "manifest.json"
    own = file.read_text(encoding="utf-8")

    def change(place, value):
        manifest = entry = json.loads(own)
        for key in place[:-1]:
            entry = entry[key]
        entry[place[-1]] = value
        file.write_text(json.dumps(manifest), encoding="utf-8")

    # The first two are there, and so is what the link leads to: that alone would not stop them.
    bad_paths = [str(folder / "caps.glb"), f"../{folder.name}/caps.glb"]
    bad_paths += ["in\\caps.glb", "C:caps.glb"]
    (folder / "in").mkdir()
    (folder / "in" / "caps.glb").write_bytes((folder / "caps.glb").read_bytes())
    link = folder / "link.glb"
    try:
        link.symlink_to(Path(__file__).resolve())
        bad_paths.append(link.name)
    except OSError:
        pass  # not everybody may make links on Windows
    for place in PATHS:
        for path in bad_paths:
            change(place, path)
            what = f"the path {path!r} at {place}"
            expect_refusal("path-outside-export", what, cycles.build, folder, False, False)
        change(place, "in/caps.glb")
        cycles.read_manifest(folder)
    for place in NAMES:
        for name in BAD_NAMES:
            change(place, name)
            what = f"the name {name!r} at {place}"
            expect_refusal("unsafe-name", what, cycles.build, folder, False, False)
        for name in GOOD_NAMES:
            change(place, name)
            cycles.read_manifest(folder)
    file.write_text(own, encoding="utf-8")


def check_mesh_files(folder):
    """Nor does a mesh file have Blender read another one, which the importer would do."""
    file, other = folder / "caps.glb", folder / "caps.bin"
    own = file.read_bytes()
    end = 20 + struct.unpack_from("<I", own, 12)[0]
    document, data = json.loads(own[20:end]), own[end + 8 :]
    other.write_bytes(data)
    link = {"uri": f"../{folder.name}/{other.name}"}
    linked = {**document, "buffers": [{**document["buffers"][0], **link}]}
    for what, content in {
        "a mesh file with its data in another file": pack(linked, b""),
        "a mesh file with a picture in another file": pack({**document, "images": [link]}, data),
        "a mesh file with an extension's data in another file": pack(
            {**document, "extensions": {"SOME_data": {"sources": [link]}}}, data
        ),
        "a mesh file that is only JSON": json.dumps(linked).encode(),
        "half a mesh file": own[: len(own) // 2],
        "an empty mesh file": b"",
    }.items():
        file.write_bytes(content)
        expect_refusal("bad-mesh-file", what, cycles.build, folder, False, False)
    file.write_bytes(own)


def check_blend(blend, folder):
    """Nor is anything that a .blend file names, which anybody can have changed since its build."""
    edited, pictures = folder / "edited.blend", folder / "pictures"
    for scene, camera in (("Kit sheet", None), ("Kit sheet", "Both"), ("desk", "desk")):
        bpy.ops.wm.open_mainfile(filepath=str(blend))
        scene = bpy.data.scenes[scene]
        entry, name = (scene.objects[camera], "name") if camera else (scene, "slug")
        entry[name] = "../up"
        bpy.ops.wm.save_as_mainfile(filepath=str(edited))
        what = f"a .blend file with '../up' as the {name} of '{entry.name}'"
        arguments = (edited, pictures, [], [], "preview", 1, False)
        expect_refusal("unsafe-name", what, cycles.render_pictures, *arguments)
        expect(not list(pictures.iterdir()), f"{what} is only refused after its first picture")


# ----------------------------------------------------------------------------------- the check


class Picture:
    """A render, to look at by the millimetres of the kit sheet."""

    def __init__(self, file):
        image = bpy.data.images.load(str(file))
        image.colorspace_settings.name = "Non-Color"
        width, height = image.size
        pixels = np.empty(width * height * image.channels, np.float32)
        image.pixels.foreach_get(pixels)
        self.pixels = pixels.reshape(height, width, -1).astype(float)
        bpy.data.images.remove(image)
        expected = tuple(PX * side for side in FRAME)
        expect((width, height) == expected, f"a preview has {width} x {height} px, not {expected}")

    def at(self, *offsets):
        """What is at a place, given as the sum of some offsets."""
        x, y = (round(PX * (sum(axis) + side / 2)) for axis, side in zip(zip(*offsets), FRAME))
        patch = self.pixels[y - 1 : y + 2, x - 1 : x + 2]
        return np.median(patch.reshape(-1, patch.shape[-1]), axis=0)

    def expect_colour(self, what, colour, tolerance, *offsets):
        seen = self.at(*offsets)[:3]
        lab = [cycles.lab(cycles.linear(rgb)) for rgb in (cycles.srgb(colour), seen)]
        off = float(cycles.delta_e(*lab))
        shown = "#" + "".join(f"{round(255 * min(channel, 1)):02X}" for channel in seen)
        message = f"{what} should be {colour} and comes out as {shown}, a Delta E of {off:.1f}"
        expect(off <= tolerance, message)


def check(folder):
    events = []
    cycles.emit = lambda event, **fields: events.append({"event": event, **fields})
    results, calibrate = [], cycles.calibrate

    def noting(scene, manifest):
        scale, found = calibrate(scene, manifest)
        results.extend(found)
        return scale, found

    cycles.calibrate = noting
    make_export(folder)
    with step("refusing an export that leads out of its folder"):
        check_manifests(folder)
        check_mesh_files(folder)
    with step("building a .blend file from an export"):
        cycles.build(folder, colour_check=True, cpu=False)
    colour = next(event for event in events if event["event"] == "colour")
    expect(
        colour["mean"] <= cycles.MEAN_LIMIT and colour["max"] <= cycles.MAX_LIMIT,
        "the lights cannot be set so that cap tops come out in their palette colours: they are "
        f"off by a Delta E of up to {colour['max']}. A light, the plastic or the view transform "
        "works differently now",
    )
    glints = next(glinting for cap, *_, glinting in results if cap == "two")
    expect(
        glints > 1,
        "the flakes of metallic plastic do not glint: they change the colour by a Delta E of only "
        f"{glints:.1f}. The shader reads how much light they get from a property of the scene",
    )

    blend = folder / "check.blend"
    with step("refusing a .blend file that leads out of its folder"):
        check_blend(blend, folder)
    with step("rendering pictures"):
        cycles.render_pictures(blend, folder, [], [], "preview", SAMPLES, cpu=False)
    with step("reading pictures"):
        sheet, shadow, keyboard = (
            Picture(folder / f"check_{name}_preview.png")
            for name in ("Both", "Both_shadow", "layout_desk")
        )
    corner, front_right = (28, 18), (22.5, -3)
    sheet.expect_colour("the backdrop of a kit sheet", GREY, 0.7, corner)
    sheet.expect_colour("the backdrop where a shadow would be", GREY, 0.7, front_right)
    sheet.expect_colour("a moulded legend at the back left of its cap", DARK, 5, SOLID, FIRST_INK)
    sheet.expect_colour("a sublegend at the back right of its cap", LIGHT, 5, SOLID, SECOND_INK)
    sheet.expect_colour("a printed legend on a metallic cap", LIGHT, 5, METALLIC, FIRST_INK)
    sheet.expect_colour("a legend's plastic inside a cap", DARK, 5, INSIDE, LINING)
    sheet.expect_colour("a cap's own plastic inside it", ORANGE, 5, INSIDE, UNLINED)
    keyboard.expect_colour("a cap on a keyboard", ORANGE, 5, BARE)
    keyboard.expect_colour("the keyboard's case", BLUE, 12, (-22, 0))

    dark, clear, cap = (shadow.at(at)[3] for at in (front_right, corner, SOLID))
    expect(
        dark > 0.2 and clear < 0.05,
        "the shadow catcher does not work: the shadow beside a cap has an opacity of "
        f"{dark:.2f}, and the backdrop far from it {clear:.2f}",
    )
    message = "the caps show in the picture of their shadows"
    expect(cap < 0.05, f"{message}, with an opacity of {cap:.2f}")

    with step("lighting the caps alone"):
        bpy.ops.wm.open_mainfile(filepath=str(blend))
        scene = bpy.data.scenes["Kit sheet"]
        paper = cycles.desk_material({"linear_rgb": (1, 1, 1)})
        scene.objects["Backdrop"].data.materials[0] = paper
        scene.render.resolution_percentage = 50
        file = folder / "paper.png"
        cycles.render(scene, file, "8", SAMPLES, "light linking")
        paper = Picture(file)
    light = paper.at(corner)[:3].max()
    message = "light linking does not work: the lights of the caps also light the backdrop"
    expect(light < 0.1, f"{message}, to {light:.2f}")


def main():
    started = time.monotonic()
    try:
        with tempfile.TemporaryDirectory() as folder:
            check(Path(folder).resolve())
    except Broken as broken:
        print(f"broken in Blender {bpy.app.version_string}: {broken}", flush=True)
        sys.exit(1)
    seconds = time.monotonic() - started
    print(f"ok: Blender {bpy.app.version_string} does what is needed ({seconds:.1f} s)", flush=True)


if __name__ == "__main__":
    main()
