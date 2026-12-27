# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 Fusio Contributors
"""Colour-true Octane renders of a keyset, from the folder that `fusio export` writes.

It runs inside Blender with the OctaneRender addon enabled and `OctaneServer` running, headless,
and needs nothing but this file and the export:

    blender -b --python-exit-code 1 -P fusio_octane.py -- build EXPORT
    blender -b --python-exit-code 1 -P fusio_octane.py -- render BLEND -o DIR

`build` reads EXPORT/manifest.json with the meshes and the legend atlas next to it. It writes
EXPORT/<slug>_octane.blend, which holds all of it, and EXPORT/colour-report.txt, unless there is
no kit sheet to measure colours on or --no-colour-check skips that. `render` writes to DIR, for
each --camera NAME of the kit sheet, <slug>_<camera>_<preset>.png and, with only the shadows,
<slug>_<camera>_shadow_<preset>.png. For each --placement NAME it writes the picture of the
keyboard, <slug>_layout_<placement>_<preset>.png. Without either option it takes all pictures. The
preset is `preview` (8 bits, half size) or `final` (16 bits, full size); --samples N overrides its
own number of samples. Shadows take a quarter of them.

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
import struct
import sys
import tempfile
import time
import unicodedata
from math import cos, pi, radians, sin
from pathlib import Path

import bpy
import numpy as np
from mathutils import Matrix, Vector

OLDEST_BLENDER = (5, 0)
SCHEMA_VERSION = 1
PRESETS = {
    "preview": {"percentage": 50, "samples": 256, "depth": "8"},
    "final": {"percentage": 100, "samples": 1024, "depth": "16"},
}
FORBIDDEN = '/\\:*?"<>|'
DEVICES = {"CON", "PRN", "AUX", "NUL"}
DEVICES |= {port + n for port in ("COM", "LPT") for n in "123456789¹²³"}

INKS = ("legend", "sub", "sub2")
INSIDE_FROM_U = 1.5
FLAKE_LIGHT = 1.0

# The suns: azimuth (0 from the back, 90 from the right) and elevation in degrees,
# share of the light on a flat top, angular size in degrees, and whether surfaces mirror it.
KEY_LIGHT = (-40, 64)
RIG = {
    "Key": (*KEY_LIGHT, 0.58, 20, False),
    "Fill": (145, 60, 0.30, 40, False),
    "Rim": (60, 20, 0.12, 6, True),
}
RIG_SCALE = 0.29  # near what Octane calibration finds for directional lights
CAMERA_HEIGHT_MM = 1000
SHEET_SIZE = 10.0  # m
SUN_LIGHT_PASS_ID = 2

PROBE_PIXEL_MM = 0.3
PROBE_REACH = 2
PROBE_SAMPLES = 128
MEAN_LIMIT, MAX_LIMIT = 0.6, 1.0


class Failure(Exception):
    """Something that the caller should hear about, with a stable code."""

    def __init__(self, code, message):
        super().__init__(message)
        self.code = code


def emit(event, **fields):
    print("FUSIO", json.dumps({"event": event, **fields}), flush=True)


# ---------------------------------------------------------------------------------- OSL shader

# Metallic flake glint lobe + marbling (only attached to metallic style materials).
OSL_FLAKE_GLINT = r"""
shader fusio_flake_glint(
    color coverage = color(0, 0, 0),
    vector cap_col = vector(0.5),
    vector leg_col = vector(0.1),
    vector sub_col = vector(0.1),
    vector sub2_col = vector(0.1),
    float cap_metallic = 0.0,
    vector inks_metallic = vector(0, 0, 0),
    float spacing_um = 45.0,
    float visible_share = 0.8,
    float max_tilt_slope = 0.25,
    float flake_roughness = 0.2,
    float reflectance = 1.0,
    float tint_amt = 0.8,
    float marble_patch_um = 2000.0,
    float marble_tilt_slope = 0.34,
    vector key_dir = vector(-0.2817, 0.3357, 0.8988),
    float flake_light = 1.0,
    output color out_col = color(0, 0, 0)
)
{
    if (flake_light <= 0.0) {
        out_col = color(0, 0, 0);
        return;
    }
    float lo = 0.45;
    float hi = 0.55;
    float i0 = smoothstep(lo, hi, coverage[0]);
    float i1 = smoothstep(lo, hi, coverage[1]);
    float i2 = smoothstep(lo, hi, coverage[2]);

    float metal = cap_metallic;
    metal = mix(metal, inks_metallic[0], i0);
    metal = mix(metal, inks_metallic[1], i1);
    metal = mix(metal, inks_metallic[2], i2);
    if (metal <= 0.0) {
        out_col = color(0, 0, 0);
        return;
    }

    color c = color(cap_col[0], cap_col[1], cap_col[2]);
    c = mix(c, color(leg_col[0], leg_col[1], leg_col[2]), i0);
    c = mix(c, color(sub_col[0], sub_col[1], sub_col[2]), i1);
    c = mix(c, color(sub2_col[0], sub2_col[1], sub2_col[2]), i2);

    point at = P * 1000.0;
    point cell = floor(at * (1000.0 / spacing_um));
    vector cell_col = noise("cell", cell + vector(13.7, 29.3, 41.1));
    vector flow = noise("perlin", at * (1000.0 / marble_patch_um));
    vector lean_obj = (cell_col * 2.0 - vector(1.0)) * max_tilt_slope
                    + (flow * 2.0 - vector(1.0)) * marble_tilt_slope;
    vector n_w = normalize(N);
    vector lean = lean_obj - n_w * dot(lean_obj, n_w);
    vector fn = normalize(n_w + lean);

    float dice_val = noise("cell", cell * 7.31);
    vector dice_col = noise("cell", cell * 11.17 + vector(5.0));
    float glints = dice_val < visible_share ? 1.0 : 0.0;
    float brightness = dice_col[0] * 0.7 + 0.3;
    float strength = glints * brightness * metal * reflectance;

    float brightest = max(max(c[0], c[1]), max(c[2], 1e-4));
    color tint = mix(color(1.0), c / brightest, tint_amt) * strength;

    vector away = normalize(I);
    vector refl = reflect(away, fn);
    float aligned = max(dot(refl, normalize(key_dir)), 0.0);
    float lobe = pow(aligned, 2.0 / max(flake_roughness * flake_roughness, 1e-4));
    out_col = tint * lobe * flake_light;
}
"""


# ----------------------------------------------------------------------------------- materials


def get_osl_input(node, prefix):
    spaced = prefix.replace("_", " ")
    for s in node.inputs:
        if s.name in (prefix, spaced) or s.name.startswith(prefix + " (") or s.name.startswith(spaced + " ("):
            return s
    raise Failure("missing-socket", f"{node.name} has no OSL socket '{prefix}'")


def set_osl_input(node, prefix, value):
    get_osl_input(node, prefix).default_value = value


def make_osl(tree, node_type, name, code):
    text = bpy.data.texts.get(name)
    if text is None:
        text = bpy.data.texts.new(name)
        text.write(code)
    node = tree.nodes.new(node_type)
    node.name = name
    node.script_type = "INTERNAL"
    node.internal_file_path = text.name
    node.a_shader_code = code
    node.compile_osl_node()
    return node


def fold_roughness(base_r, added_r, height_share):
    return min((base_r**4.0 + (added_r**4.0) * (height_share**2.0)) ** 0.25, 1.0)


def make_clip_image():
    """A 1x1 white image used with Border mode = Black color on UV set 2 to clip each cap's
    printed rectangle cleanly without OSL or neighbour-legend bleed."""
    img = bpy.data.images.new("_fusio_clip_white", width=1, height=1, alpha=False)
    img.colorspace_settings.name = "Non-Color"
    img.pixels.foreach_set([1.0, 1.0, 1.0, 1.0])
    img.pack()
    return img


def style_material(name, cap_colour, inks, manifest, atlas_image, clip_image):
    """One shared native-Octane material per unique (cap_colour, inks) combination. All caps of
    the same style share this material (and its single OctaneRGBImage atlas node), while each cap
    carries its own remapped AtlasUV + ClipUV on its mesh."""
    materials = manifest["materials"]
    plastic = materials["textured_abs"]
    grain = plastic["grain"]
    uv_print = materials["uv_print"]

    metallic_inks = [inks[ink]["colour"]["finish"] == "metallic" for ink in INKS]
    printed = [inks[ink]["process"] == "uv-print" for ink in INKS]
    metallic_inks = [m and not p for m, p in zip(metallic_inks, printed)]
    cap_metallic = cap_colour["finish"] == "metallic"
    is_metallic = cap_metallic or any(metallic_inks)

    mat = bpy.data.materials.new(f"Style_{name}")
    mat.use_nodes = True
    mat["top_roughness"] = float(plastic["top_roughness"])
    mat["wall_roughness"] = float(plastic["wall_roughness"])
    mat["wall_share"] = float(grain["wall_share"])
    mean_spacing_m = sum(grain["dome_spacing_um"]) / len(grain["dome_spacing_um"]) * 1e-6
    mat["base_bump_m"] = float(0.5 * grain["dome_height_ratio"] * mean_spacing_m)

    t = mat.node_tree
    t.nodes.clear()

    out = t.nodes.new("ShaderNodeOutputMaterial")
    uni = t.nodes.new("OctaneUniversalMaterial")
    uni.name = "Universal"
    t.links.new(uni.outputs[0], out.inputs["Surface"])

    # Atlas (UV set 1: remapped to atlas rect) * Clip mask (UV set 2: 0..1 inside cap rect)
    uv1 = t.nodes.new("OctaneMeshUVProjection")
    uv1.inputs["UV set"].default_value = 1
    img = t.nodes.new("OctaneRGBImage")
    img.name = "Atlas"
    img.image = atlas_image
    img.inputs["Legacy gamma"].default_value = 1.0
    img.inputs["Border mode (U)"].default_value = "Black color"
    img.inputs["Border mode (V)"].default_value = "Black color"
    t.links.new(uv1.outputs[0], img.inputs["Projection"])

    uv2 = t.nodes.new("OctaneMeshUVProjection")
    uv2.inputs["UV set"].default_value = 2
    clip = t.nodes.new("OctaneRGBImage")
    clip.name = "ClipMask"
    clip.image = clip_image
    clip.inputs["Legacy gamma"].default_value = 1.0
    clip.inputs["Border mode (U)"].default_value = "Black color"
    clip.inputs["Border mode (V)"].default_value = "Black color"
    t.links.new(uv2.outputs[0], clip.inputs["Projection"])

    cov = t.nodes.new("OctaneMultiplyTexture")
    cov.name = "Coverage"
    t.links.new(img.outputs[0], cov.inputs["Texture 1"])
    t.links.new(clip.outputs[0], cov.inputs["Texture 2"])

    # Native 3-ink Albedo mixing: cap -> legend (R) -> sub (G) -> sub2 (B)
    cap_rgb = t.nodes.new("OctaneRGBColor")
    cap_rgb.a_value = tuple(cap_colour["linear_rgb"])
    cur_col = cap_rgb.outputs[0]
    channels = []
    for idx, ink in enumerate(INKS):
        ch = t.nodes.new("OctaneChannelPicker")
        ch.inputs["Channel"].default_value = str(idx + 1)
        t.links.new(cov.outputs[0], ch.inputs["Input"])

        edge_ramp = t.nodes.new("OctaneRange")
        edge_ramp.inputs["Input minimum"].default_value = 0.45
        edge_ramp.inputs["Input maximum"].default_value = 0.55
        edge_ramp.inputs["Output minimum"].default_value = 0.0
        edge_ramp.inputs["Output maximum"].default_value = 1.0
        edge_ramp.inputs["Clamp"].default_value = True
        t.links.new(ch.outputs[0], edge_ramp.inputs["Value"])
        channels.append(edge_ramp.outputs[0])

        ink_rgb = t.nodes.new("OctaneRGBColor")
        ink_rgb.a_value = tuple(inks[ink]["colour"]["linear_rgb"])
        mix = t.nodes.new("OctaneMixTexture")
        t.links.new(edge_ramp.outputs[0], mix.inputs["Amount"])
        t.links.new(cur_col, mix.inputs["First texture"])
        t.links.new(ink_rgb.outputs[0], mix.inputs["Second texture"])
        cur_col = mix.outputs[0]
    t.links.new(cur_col, uni.inputs["Albedo"])

    # Native top-vs-wall Roughness via Object Normal Z -> OctaneRange (+ UV-print override)
    nrm = t.nodes.new("OctaneNormal")
    nrm.inputs["Coordinate system"].default_value = "Object"
    nrm.inputs["Normalize result"].default_value = True
    nz = t.nodes.new("OctaneChannelPicker")
    nz.inputs["Channel"].default_value = "3"
    t.links.new(nrm.outputs[0], nz.inputs["Input"])

    rgh_range = t.nodes.new("OctaneRange")
    rgh_range.name = "RoughnessRange"
    rgh_range.inputs["Input minimum"].default_value = float(plastic["wall_max_normal_z"])
    rgh_range.inputs["Input maximum"].default_value = float(plastic["top_min_normal_z"])
    rgh_range.inputs["Output minimum"].default_value = float(plastic["wall_roughness"])
    rgh_range.inputs["Output maximum"].default_value = float(plastic["top_roughness"])
    rgh_range.inputs["Clamp"].default_value = True
    t.links.new(nz.outputs[0], rgh_range.inputs["Value"])

    cur_rgh = rgh_range.outputs[0]
    if any(printed):
        uv_rgh_val = t.nodes.new("OctaneGreyscaleColor")
        uv_rgh_val.a_value = float(uv_print["roughness"])
        for is_printed, mask_out in zip(printed, channels):
            if not is_printed:
                continue
            rmix = t.nodes.new("OctaneMixTexture")
            t.links.new(mask_out, rmix.inputs["Amount"])
            t.links.new(cur_rgh, rmix.inputs["First texture"])
            t.links.new(uv_rgh_val.outputs[0], rmix.inputs["Second texture"])
            cur_rgh = rmix.outputs[0]
    t.links.new(cur_rgh, uni.inputs["Roughness"])

    # Native procedural ABS micro-grain bump
    noise = t.nodes.new("OctaneNoiseTexture")
    xform = t.nodes.new("Octane3DTransformation")
    xform.inputs["Scale"].default_value = (mean_spacing_m, mean_spacing_m, mean_spacing_m)
    t.links.new(xform.outputs[0], noise.inputs["UVW transform"])
    t.links.new(noise.outputs[0], uni.inputs["Bump"])
    uni.inputs["Bump height"].default_value = mat["base_bump_m"]

    uni.inputs["Dielectric IOR"].default_value = float(plastic["index_of_refraction"])
    uni.inputs["Specular"].default_value = 1.0

    # Metallic flake glint lobe (only on metallic styles)
    if is_metallic:
        flakes = materials["metallic_abs"]["flakes"]
        marbling = materials["metallic_abs"]["marbling"]
        glint = make_osl(t, "OctaneOSLTexture", "fusio_flake_glint.osl", OSL_FLAKE_GLINT)
        t.links.new(cov.outputs[0], get_osl_input(glint, "coverage"))
        set_osl_input(glint, "cap_col", tuple(cap_colour["linear_rgb"]))
        set_osl_input(glint, "leg_col", tuple(inks["legend"]["colour"]["linear_rgb"]))
        set_osl_input(glint, "sub_col", tuple(inks["sub"]["colour"]["linear_rgb"]))
        set_osl_input(glint, "sub2_col", tuple(inks["sub2"]["colour"]["linear_rgb"]))
        set_osl_input(glint, "cap_metallic", float(cap_metallic))
        set_osl_input(glint, "inks_metallic", tuple(float(m) for m in metallic_inks))
        set_osl_input(glint, "spacing_um", float(flakes["spacing_um"]))
        set_osl_input(glint, "visible_share", float(flakes["visible_share"]))
        set_osl_input(glint, "max_tilt_slope", float(flakes["max_tilt_slope"]))
        set_osl_input(glint, "flake_roughness", float(flakes["roughness"]))
        set_osl_input(glint, "reflectance", float(flakes["reflectance"]))
        set_osl_input(glint, "tint_amt", float(flakes["tint"]))
        set_osl_input(glint, "marble_patch_um", float(marbling["patch_size_um"]))
        set_osl_input(glint, "marble_tilt_slope", float(marbling["max_tilt_slope"]))
        set_osl_input(glint, "key_dir", tuple(to_light(*KEY_LIGHT)))
        set_osl_input(glint, "flake_light", FLAKE_LIGHT)

        em = t.nodes.new("OctaneTextureEmission")
        em.name = "FlakeEmission"
        t.links.new(glint.outputs[0], em.inputs["Texture"])
        em.inputs["Power"].default_value = 2.0 * pi
        em.inputs["Surface brightness"].default_value = True
        em.inputs["Cast shadows"].default_value = False
        em.inputs["Visible on diffuse"].default_value = False
        em.inputs["Visible on specular"].default_value = False
        t.links.new(em.outputs[0], uni.inputs["Emission"])

    return mat


def get_cap_material(cap, manifest, material_cache, atlas_image, clip_image):
    style = manifest["styles"][cap["style"]]
    inks = cap.get("inks") or style["inks"]
    key = (
        cap["style"],
        tuple(
            (ink, inks[ink]["colour"]["hex"], inks[ink]["colour"]["finish"], inks[ink]["process"])
            for ink in INKS
        ),
    )
    if key not in material_cache:
        label = cap["style"] if not cap.get("inks") else f"{cap['style']}_{len(material_cache)}"
        material_cache[key] = style_material(
            label, style["cap"], inks, manifest, atlas_image, clip_image
        )
    return material_cache[key], style["cap"]["finish"] == "metallic"


def remap_cap_uvs(base_mesh, cap):
    """Clone the cap mesh and bake this cap's legend_uv / underside_uv into two UV layers:
      - UV 0 (AtlasUV): maps cap rect -> atlas rect in legends.png
      - UV 1 (ClipUV):  maps cap rect -> [0, 1]^2 so ClipMask clips outside to 0."""
    mesh = base_mesh.copy()
    mesh.name = f"Mesh_{cap['name']}"
    uv0 = mesh.uv_layers.active or mesh.uv_layers.new(name="AtlasUV")
    n = len(uv0.data)
    raw = np.empty(n * 2, dtype=np.float32)
    uv0.data.foreach_get("uv", raw)
    uv = raw.reshape(n, 2)

    atlas_uv = np.full((n, 2), 2.0, dtype=np.float32)
    clip_uv = np.full((n, 2), 2.0, dtype=np.float32)

    for is_inside, part in ((False, "legend_uv"), (True, "underside_uv")):
        rect = cap.get(part)
        if not rect:
            continue
        mask = (uv[:, 0] > INSIDE_FROM_U) if is_inside else (uv[:, 0] <= INSIDE_FROM_U)
        if not np.any(mask):
            continue
        c0, c1, c2, c3 = rect["cap"]
        a0, a1, a2, a3 = rect["atlas"]
        du = max(c2 - c0, 1e-6)
        dv = max(c3 - c1, 1e-6)
        tu = (uv[mask, 0] - c0) / du
        tv = (uv[mask, 1] - c1) / dv
        clip_uv[mask, 0] = tu
        clip_uv[mask, 1] = tv
        atlas_uv[mask, 0] = a0 + tu * (a2 - a0)
        atlas_uv[mask, 1] = a1 + tv * (a3 - a1)

    uv0.data.foreach_set("uv", atlas_uv.ravel())
    uv1 = mesh.uv_layers.new(name="ClipUV")
    uv1.data.foreach_set("uv", clip_uv.ravel())
    return mesh


def clear_material(numbers):
    mat = bpy.data.materials.new("Clear")
    mat.use_nodes = True
    t = mat.node_tree
    t.nodes.clear()
    out = t.nodes.new("ShaderNodeOutputMaterial")
    spec = t.nodes.new("OctaneSpecularMaterial")
    spec.inputs["Transmission"].default_value = tuple(linear(srgb(numbers["tint"])).tolist())
    spec.inputs["Roughness"].default_value = float(numbers["roughness"])
    spec.inputs["Index of refraction"].default_value = float(numbers["index_of_refraction"])
    spec.inputs["Fake shadows"].default_value = True
    t.links.new(spec.outputs[0], out.inputs["Surface"])
    return mat


def desk_material(colour):
    mat = bpy.data.materials.new("Desk")
    mat.use_nodes = True
    t = mat.node_tree
    t.nodes.clear()
    out = t.nodes.new("ShaderNodeOutputMaterial")
    diff = t.nodes.new("OctaneDiffuseMaterial")
    diff.inputs["Diffuse"].default_value = tuple(colour["linear_rgb"])
    t.links.new(diff.outputs[0], out.inputs["Surface"])
    return mat


def backdrop_material(colour):
    mat = bpy.data.materials.new("Backdrop")
    mat.use_nodes = True
    t = mat.node_tree
    t.nodes.clear()
    out = t.nodes.new("ShaderNodeOutputMaterial")
    diff = t.nodes.new("OctaneDiffuseMaterial")
    diff.inputs["Diffuse"].default_value = (0.0, 0.0, 0.0)
    em = t.nodes.new("OctaneTextureEmission")
    rgb = t.nodes.new("OctaneRGBColor")
    rgb.a_value = tuple(colour["linear_rgb"])
    t.links.new(rgb.outputs[0], em.inputs["Texture"])
    em.inputs["Power"].default_value = 1.0
    em.inputs["Surface brightness"].default_value = True
    em.inputs["Cast shadows"].default_value = False
    em.inputs["Visible on specular"].default_value = False
    t.links.new(em.outputs[0], diff.inputs["Emission"])
    t.links.new(diff.outputs[0], out.inputs["Surface"])
    return mat


def holdout_material():
    """Opaque to shadows, emits pure green to camera only (zero diffuse/specular bounce)."""
    mat = bpy.data.materials.new("Holdout")
    mat.use_nodes = True
    t = mat.node_tree
    t.nodes.clear()
    out = t.nodes.new("ShaderNodeOutputMaterial")
    diff = t.nodes.new("OctaneDiffuseMaterial")
    diff.inputs["Diffuse"].default_value = (0.0, 0.0, 0.0)
    em = t.nodes.new("OctaneTextureEmission")
    rgb = t.nodes.new("OctaneRGBColor")
    rgb.a_value = (0.0, 1.0, 0.0)
    t.links.new(rgb.outputs[0], em.inputs["Texture"])
    em.inputs["Power"].default_value = pi
    em.inputs["Surface brightness"].default_value = True
    em.inputs["Cast shadows"].default_value = False
    em.inputs["Visible on diffuse"].default_value = False
    em.inputs["Visible on specular"].default_value = False
    t.links.new(em.outputs[0], diff.inputs["Emission"])
    t.links.new(diff.outputs[0], out.inputs["Surface"])
    return mat


def convert_case_materials(mesh):
    for idx, old in enumerate(mesh.materials):
        if old is None or not old.use_nodes:
            continue
        pbr = next((n for n in old.node_tree.nodes if n.bl_idname == "ShaderNodeBsdfPrincipled"), None)
        if pbr is None:
            continue
        col = tuple(pbr.inputs["Base Color"].default_value[:3])
        metal = float(pbr.inputs["Metallic"].default_value)
        rough = float(pbr.inputs["Roughness"].default_value)
        mat = bpy.data.materials.new(f"Case_{old.name}")
        mat.use_nodes = True
        t = mat.node_tree
        t.nodes.clear()
        out = t.nodes.new("ShaderNodeOutputMaterial")
        uni = t.nodes.new("OctaneUniversalMaterial")
        uni.inputs["Albedo"].default_value = col
        uni.inputs["Metallic"].default_value = metal
        uni.inputs["Roughness"].default_value = rough
        t.links.new(uni.outputs[0], out.inputs["Surface"])
        mesh.materials[idx] = mat


# --------------------------------------------------------------------------------- validation


def existing(file):
    if not file.is_file():
        raise Failure("missing-file", f"{file} is not there")
    return file


def check_name(name, source):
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
        raise Failure("nothing-to-render", f"{file} has no kit sheet and no placements")
    check_name(manifest.get("slug"), file)
    check_path(manifest["atlas"]["image"], folder)
    for mesh in manifest["meshes"].values():
        check_path(mesh["file"], folder)
    for camera in cameras:
        check_name(camera.get("name"), file)
    for placed in manifest["placements"]:
        check_name(placed.get("name"), file)
        if placed.get("case"):
            check_path(placed["case"]["file"], folder)
    return manifest


def check_mesh_file(file):
    data = file.read_bytes()
    if len(data) < 28 or data[:4] != b"glTF":
        raise Failure("bad-mesh-file", f"{file} is not a binary glTF file")
    _, total, chunk_len, kind = struct.unpack_from("<III4s", data, 4)
    if total != len(data) or kind != b"JSON" or 20 + chunk_len > len(data):
        raise Failure("bad-mesh-file", f"{file} is truncated or malformed")
    try:
        doc = json.loads(data[20 : 20 + chunk_len])
    except ValueError as error:
        raise Failure("bad-mesh-file", f"{file}: {error}") from error

    def has_uri(obj):
        if isinstance(obj, dict):
            if "uri" in obj:
                return True
            return any(has_uri(v) for v in obj.values())
        if isinstance(obj, list):
            return any(has_uri(v) for v in obj)
        return False

    if has_uri(doc):
        raise Failure("bad-mesh-file", f"{file} references another file via uri")


# ---------------------------------------------------------------------------------- scene build


def new_collection(name, parent):
    collection = bpy.data.collections.new(name)
    parent.children.link(collection)
    return collection


def add_object(name, data, matrix, collection):
    item = bpy.data.objects.new(name, data)
    collection.objects.link(item)
    matrix = Matrix(matrix)
    matrix.translation /= 1000
    item.matrix_world = matrix
    return item


def import_nodes(file):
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
    mesh = nodes.get(entry["node"])
    if mesh is None:
        raise Failure("missing-mesh", f"{entry['file']} has no node '{entry['node']}'")
    return mesh


def import_meshes(folder, manifest):
    loaded = {}

    def load(file):
        if file not in loaded:
            loaded[file] = import_nodes(folder / file)
        return loaded[file]

    meshes = {name: node_of(load(entry["file"]), entry) for name, entry in manifest["meshes"].items()}
    cases = {}
    for placed in manifest["placements"]:
        if placed.get("case"):
            case = node_of(load(placed["case"]["file"]), placed["case"])
            convert_case_materials(case)
            cases[placed["name"]] = case
    return meshes, cases


def add_cap(cap, manifest, meshes, material_cache, atlas_image, clip_image, clear_mat, collection):
    mesh = remap_cap_uvs(meshes[cap["mesh"]], cap)
    item = add_object(cap["name"], mesh, cap["matrix"], collection)
    cap_mat, cap_metallic = get_cap_material(cap, manifest, material_cache, atlas_image, clip_image)
    item["cap"], item["kit"] = cap["name"], cap.get("kit") or ""
    item["cap_metallic"] = float(cap_metallic)

    slots = manifest["meshes"][cap["mesh"]]["material_slots"]
    for place, slot in zip(item.material_slots, slots, strict=True):
        place.link = "OBJECT"
        place.material = cap_mat if slot == "keycap" else clear_mat
    return item


def to_light(azimuth, elevation):
    level = cos(radians(elevation))
    turn = radians(azimuth)
    return Vector((sin(turn) * level, cos(turn) * level, sin(radians(elevation))))


def set_rig(scale):
    for name, (_, elevation, share, _, _) in RIG.items():
        light = bpy.data.lights[name]
        em = light.node_tree.nodes["OctaneEmission"]
        em.inputs["Power"].default_value = scale * pi * share / sin(radians(elevation))


def add_suns(studio, light_pass_id=1):
    for name, (azimuth, elevation, _, angle, mirrored) in RIG.items():
        light = bpy.data.lights.get(name)
        is_new = light is None
        if is_new:
            light = bpy.data.lights.new(name, "SUN")
            light.angle = radians(angle)
            light.octane.octane_directional_light_type = "Directional"
            light.use_nodes = True
        sun = bpy.data.objects.new(name, light)
        studio.objects.link(sun)
        sun.location = to_light(azimuth, elevation)
        sun.rotation_euler = sun.location.to_track_quat("Z", "Y").to_euler()
        if is_new:
            t = light.node_tree
            t.nodes.clear()
            out = t.nodes.new("ShaderNodeOutputLight")
            dl = t.nodes.new("OctaneDirectionalLight")
            dl.inputs["Light sample spread angle"].default_value = float(angle)
            obj_data = t.nodes.new("OctaneObjectData")
            obj_data.source_type = "Object"
            obj_data.object_ptr = sun
            t.links.new(obj_data.outputs[obj_data.TRANSFORM_OUT], dl.inputs["Light transform"])
            em = t.nodes.new("OctaneTextureEmission")
            em.name = "OctaneEmission"
            rgb = t.nodes.new("OctaneRGBColor")
            rgb.a_value = (1.0, 1.0, 1.0)
            t.links.new(rgb.outputs[0], em.inputs["Texture"])
            em.inputs["Power"].default_value = 1.0
            em.inputs["Surface brightness"].default_value = True
            em.inputs["Visible on diffuse"].default_value = True
            em.inputs["Visible on specular"].default_value = mirrored
            em.inputs["Light pass ID"].default_value = light_pass_id
            t.links.new(em.outputs[0], dl.inputs["Emission"])
            t.links.new(dl.outputs[0], out.inputs["Surface"])


def add_sheet(name, material, studio, block_suns=False):
    bpy.ops.mesh.primitive_plane_add(size=SHEET_SIZE)
    sheet = bpy.context.object
    sheet.name = name
    sheet.data.materials.append(material)
    if block_suns:
        sheet["block_suns"] = True
        setattr(sheet.octane, f"light_id_pass_{SUN_LIGHT_PASS_ID}", False)
    studio.objects.link(sheet)
    bpy.context.scene.collection.objects.unlink(sheet)
    return sheet


def add_camera(name, entry, matrix, studio):
    camera = add_object(name, bpy.data.cameras.new(name), matrix, studio)
    camera.data.sensor_fit = "HORIZONTAL"
    camera.data.clip_start, camera.data.clip_end = 0.01, SHEET_SIZE
    camera.data.octane.enable_denoising = True
    camera.data.octane.denoise_on_completion = True
    camera.data.octane.neutral_response = True
    camera["name"], camera["size_px"] = name, entry["size_px"]
    grain = entry["grain_filter"]
    camera["grain_bump_scale"] = [float(share) for share in grain["bump_scale"]]
    camera["grain_added_roughness"] = float(grain["added_roughness"])
    return camera


def new_scene(name, manifest):
    scene = bpy.data.scenes.new(name)
    scene["slug"], scene["flake_light"] = manifest["slug"], FLAKE_LIGHT
    scene.unit_settings.length_unit = "MILLIMETERS"
    scene.render.engine = "octane"
    scene.display_settings.display_device = "sRGB"
    view = scene.view_settings
    # Octane's imager encodes sRGB directly (colorSpace=1); Raw avoids double-gamma in Blender.
    view.view_transform, view.look, view.exposure, view.gamma = "Raw", "None", 0.0, 1.0
    scene.render.use_compositing = scene.render.use_sequencer = False

    world = bpy.data.worlds.new(f"World_{name}")
    world.use_nodes = True
    wt = world.node_tree
    wt.nodes.clear()
    wout = wt.nodes.new("OctaneEditorWorldOutputNode")
    env = wt.nodes.new("OctaneTextureEnvironment")
    rgb = wt.nodes.new("OctaneRGBColor")
    rgb.a_value = (0.0, 0.0, 0.0)
    wt.links.new(rgb.outputs[0], env.inputs["Texture"])
    env.inputs["Power"].default_value = 0.0
    wt.links.new(env.outputs[0], wout.inputs["Environment"])
    scene.world = world

    kt = bpy.data.node_groups.new(f"Kernel_{name}", "octane_kernel_nodes")
    kout = kt.nodes.new("OctaneKernelOutputNode")
    pt = kt.nodes.new("OctanePathTracingKernel")
    pt.name = "PathTracing"
    pt.inputs["Max. samples"].default_value = PRESETS["final"]["samples"]
    pt.inputs["Diffuse depth"].default_value = 4
    pt.inputs["Specular depth"].default_value = 4
    pt.inputs["GI clamp"].default_value = 8.0
    pt.inputs["Adaptive sampling"].default_value = True
    pt.inputs["Noise threshold"].default_value = 0.002
    pt.inputs["Min. adaptive samples"].default_value = 64
    pt.inputs["Alpha channel"].default_value = False
    kt.links.new(pt.outputs[0], kout.inputs[0])
    scene.octane.kernel_data_mode = "NODETREE"
    scene.octane.kernel_node_graph_property.node_tree = kt
    return scene


def add_kit_sheet(manifest, meshes, material_cache, atlas_image, clip_image, clear_mat):
    sheet = manifest["kit_sheet"]
    scene = new_scene("Kit sheet", manifest)
    caps, studio = (new_collection(name, scene.collection) for name in ("Caps", "Studio"))
    kits = {}
    for cap in sheet["caps"]:
        if cap["kit"] not in kits:
            kits[cap["kit"]] = new_collection(cap["kit"], caps)
        add_cap(cap, manifest, meshes, material_cache, atlas_image, clip_image, clear_mat, kits[cap["kit"]])
    add_suns(studio, light_pass_id=SUN_LIGHT_PASS_ID)
    add_sheet("Backdrop", backdrop_material(manifest["backdrop"]), studio, block_suns=True)
    for entry in sheet["cameras"]:
        low, high = Vector(entry["lo_mm"]), Vector(entry["hi_mm"])
        above = Matrix.Translation((*(low + high) / 2, CAMERA_HEIGHT_MM))
        camera = add_camera(entry["name"], entry, above, studio)
        camera.data.type, camera.data.ortho_scale = "ORTHO", (high.x - low.x) / 1000
        for name in ("kits", "lo_mm", "hi_mm"):
            camera[name] = entry[name]
    return scene


def add_keyboard(placed, manifest, meshes, case, material_cache, atlas_image, clip_image, clear_mat):
    scene = new_scene(placed["name"], manifest)
    caps, studio = (new_collection(name, scene.collection) for name in ("Caps", "Studio"))
    for cap in placed["caps"]:
        add_cap(cap, manifest, meshes, material_cache, atlas_image, clip_image, clear_mat, caps)
    if case:
        add_object("Case", case, placed["case"]["matrix"], scene.collection)
    add_suns(studio, light_pass_id=SUN_LIGHT_PASS_ID)
    add_sheet("Desk", desk_material(manifest["backdrop"]), studio, block_suns=False)
    entry = placed["camera"]
    camera = add_camera(placed["name"], entry, entry["matrix"], studio)
    camera.data.lens, camera.data.sensor_width = entry["lens_mm"], entry["sensor_width_mm"]
    return scene


def cameras_of(scene):
    return [item for item in scene.objects if item.type == "CAMERA"]


def set_scene_grain_and_flakes(scene, bump_scale, added_roughness, flake_light):
    bump_share = sum(float(x) for x in bump_scale) / max(len(bump_scale), 1)
    seen = set()
    for item in scene.objects:
        if "cap" not in item:
            continue
        for slot in item.material_slots:
            mat = slot.material
            if mat is None or mat in seen or not mat.use_nodes:
                continue
            seen.add(mat)
            nodes = mat.node_tree.nodes
            if "RoughnessRange" in nodes:
                r = nodes["RoughnessRange"]
                top_r = mat.get("top_roughness", 0.17)
                wall_r = mat.get("wall_roughness", 0.45)
                wall_share = mat.get("wall_share", 0.5)
                r.inputs["Output minimum"].default_value = fold_roughness(wall_r, float(added_roughness), wall_share)
                r.inputs["Output maximum"].default_value = fold_roughness(top_r, float(added_roughness), 1.0)
            if "Universal" in nodes and "base_bump_m" in mat:
                nodes["Universal"].inputs["Bump height"].default_value = mat["base_bump_m"] * bump_share
            if "fusio_flake_glint.osl" in nodes:
                set_osl_input(nodes["fusio_flake_glint.osl"], "flake_light", float(flake_light))


def look_through(scene, camera, percentage=100):
    scene.camera = camera
    camera.data.octane.enable_denoising = True
    camera.data.octane.denoise_on_completion = True
    scene.render.resolution_x, scene.render.resolution_y = camera["size_px"]
    scene.render.resolution_percentage = percentage
    set_scene_grain_and_flakes(
        scene,
        camera["grain_bump_scale"],
        camera["grain_added_roughness"],
        scene.get("flake_light", FLAKE_LIGHT),
    )
    for item in scene.objects:
        if "kit" in item and "kits" in camera:
            item.hide_render = item["kit"] not in list(camera["kits"])
    scene.update_tag()


def kernel_of(scene):
    return scene.octane.kernel_node_graph_property.node_tree.nodes["PathTracing"]


def save_shadow_rgba(raw_path, out_path, depth):
    image = bpy.data.images.load(str(raw_path))
    image.colorspace_settings.name = "Non-Color"
    width, height = image.size
    pixels = np.empty(width * height * image.channels, np.float32)
    image.pixels.foreach_get(pixels)
    bpy.data.images.remove(image)

    rgb = linear(pixels.reshape(height, width, -1)[..., :3].astype(np.float64))
    r, g = rgb[..., 0], rgb[..., 1]
    cap_mask = np.clip(g - r, 0.0, 1.0)
    backdrop_r = r[cap_mask < 0.02]
    l0 = float(np.percentile(backdrop_r, 99.5)) if backdrop_r.size else 1.0
    l0 = max(l0, 1e-4)
    alpha = np.clip((1.0 - cap_mask) - r / l0, 0.0, 1.0)

    rgba = np.zeros((height, width, 4), dtype=np.float32)
    rgba[..., 3] = alpha.astype(np.float32)
    out_img = bpy.data.images.new("_shadow_out", width=width, height=height, alpha=True)
    out_img.colorspace_settings.name = "Non-Color"
    out_img.pixels.foreach_set(rgba.ravel())
    settings = bpy.context.scene.render.image_settings
    prev_fmt, prev_mode, prev_depth = settings.file_format, settings.color_mode, settings.color_depth
    settings.file_format, settings.color_mode, settings.color_depth = "PNG", "RGBA", depth
    out_img.save_render(str(out_path))
    settings.file_format, settings.color_mode, settings.color_depth = prev_fmt, prev_mode, prev_depth
    bpy.data.images.remove(out_img)


def render(scene, file, depth, samples, task):
    pt = kernel_of(scene)
    pt.inputs["Max. samples"].default_value = samples
    pt.inputs["Min. adaptive samples"].default_value = min(64, samples)
    is_shadow = bool(scene.get("shadow_pass"))
    for item in scene.objects:
        if item.get("block_suns"):
            setattr(item.octane, f"light_id_pass_{SUN_LIGHT_PASS_ID}", is_shadow)
    image = scene.render.image_settings
    image.file_format = "PNG"
    if is_shadow:
        with tempfile.TemporaryDirectory() as tmp:
            raw = Path(tmp) / "raw_shadow.png"
            image.color_depth = "16"
            image.color_mode = "RGB"
            scene.render.filepath = str(raw)
            try:
                bpy.ops.render.render(write_still=True, scene=scene.name)
            except RuntimeError as error:
                raise Failure("render-failed", str(error)) from error
            save_shadow_rgba(raw, file, depth)
        return
    image.color_depth = depth
    image.color_mode = "RGB"
    scene.render.filepath = str(file)
    try:
        bpy.ops.render.render(write_still=True, scene=scene.name)
    except RuntimeError as error:
        raise Failure("render-failed", str(error)) from error


# ---------------------------------------------------------------------------------- calibration


def srgb(colour):
    return np.array([int(colour[i : i + 2], 16) for i in (1, 3, 5)]) / 255


def linear(encoded):
    return np.where(encoded <= 0.04045, encoded / 12.92, ((encoded + 0.055) / 1.055) ** 2.4)


def lab(light):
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
    look_through(scene, camera)
    low, high = np.array(camera["lo_mm"]), np.array(camera["hi_mm"])
    size = np.ceil((high - low) / PROBE_PIXEL_MM).astype(int)
    scene.render.resolution_x, scene.render.resolution_y = size.tolist()
    with tempfile.TemporaryDirectory() as folder:
        file = Path(folder) / "probes.png"
        render(scene, file, "16", PROBE_SAMPLES, "colour check")
        image = bpy.data.images.load(str(file))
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
    kits = {item["cap"]: item["kit"] for item in scene.objects if "cap" in item}
    plan = []
    for camera in sorted(cameras_of(scene), key=lambda camera: -len(camera["kits"])):
        seen = [probe for probe in probes if kits[probe["cap"]] in list(camera["kits"])]
        probes = [probe for probe in probes if probe not in seen]
        if seen:
            plan.append((camera, seen))
    return plan


def calibrate(scene, plan):
    caps = {item["cap"]: item for item in scene.objects if "cap" in item}
    names = [probe["cap"] for _, seen in plan for probe in seen]
    wanted = [probe["reference"] for _, seen in plan for probe in seen]
    metallic = [bool(caps[name]["cap_metallic"]) for name in names]
    wanted_lab = lab(linear(np.array([srgb(colour) for colour in wanted])))

    def rendered(flake_light):
        scene["flake_light"] = flake_light
        return np.concatenate([measure(scene, camera, seen) for camera, seen in plan])

    factors = np.linspace(0.5, 2.0, 1501)
    light = np.clip(linear(rendered(0.0)) * factors[:, None, None], 0, 1)
    scale = RIG_SCALE * factors[np.argmin(delta_e(wanted_lab, lab(light)).mean(axis=1))]
    set_rig(scale)
    plain = rendered(0.0)
    glinting = rendered(FLAKE_LIGHT) if any(metallic) else plain
    scene["flake_light"] = FLAKE_LIGHT
    off, off_glinting = (delta_e(wanted_lab, lab(linear(c))).tolist() for c in (plain, glinting))
    with_glints = [d if m else None for d, m in zip(off_glinting, metallic)]
    return scale, list(zip(names, wanted, plain, off, with_glints, strict=True))


def write_colour_report(file, name, scale, results):
    results = sorted(results, key=lambda result: -result[3])
    off = [result[3] for result in results]
    mean, worst = sum(off) / len(off), off[0]
    lines = [
        f"{name}: rendered cap tops against their palette colours, CIEDE2000 (Octane)",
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
        shown = "#" + "".join(f"{round(255 * min(channel, 1)):02X}" for channel in got)
        line = f"{cap:{width}}  {wanted}  {shown}  {difference:5.2f}"
        lines.append(line + (f"  {glinting:11.2f}" if glinting is not None else ""))
    file.write_text("\n".join(lines) + "\n", encoding="utf-8")
    emit("colour", mean=round(mean, 3), max=round(worst, 3), worst=results[0][0], file=str(file))
    if mean > MEAN_LIMIT or worst > MAX_LIMIT:
        message = f"the limits are a mean of {MEAN_LIMIT} and a maximum of {MAX_LIMIT}"
        emit("warning", code="colours-off", message=message)


# ------------------------------------------------------------------------------------ commands


def build(folder, colour_check):
    started = time.monotonic()
    folder = folder.resolve()
    manifest = read_manifest(folder)
    bpy.ops.wm.read_homefile(use_empty=True)
    staging = bpy.context.scene
    staging.render.engine = "octane"
    meshes, cases = import_meshes(folder, manifest)
    atlas_image = bpy.data.images.load(str(existing(folder / manifest["atlas"]["image"])))
    atlas_image.colorspace_settings.name = "Non-Color"
    atlas_image.pack()
    clip_image = make_clip_image()

    material_cache = {}
    clear_mat = clear_material(manifest["materials"]["clear"])

    report = folder / "colour-report.txt"
    report.unlink(missing_ok=True)
    scenes = []
    if manifest.get("kit_sheet"):
        scenes.append(add_kit_sheet(manifest, meshes, material_cache, atlas_image, clip_image, clear_mat))
    for placed in manifest["placements"]:
        case = cases.get(placed["name"])
        scenes.append(add_keyboard(placed, manifest, meshes, case, material_cache, atlas_image, clip_image, clear_mat))

    # Remove base un-remapped template meshes now that each cap has its own UV-remapped mesh
    for mesh in meshes.values():
        if mesh.users == 0:
            bpy.data.meshes.remove(mesh)

    set_rig(RIG_SCALE)
    if colour_check and manifest.get("kit_sheet"):
        plan = who_sees(manifest["kit_sheet"]["probes"], scenes[0])
        if plan:
            write_colour_report(report, manifest["name"], *calibrate(scenes[0], plan))
        else:
            emit("warning", code="no-probes", message="no picture shows a colour to measure")

    for scene in scenes:
        look_through(scene, max(cameras_of(scene), key=lambda camera: len(camera.get("kits", ""))))
    bpy.context.window.scene = scenes[0]
    bpy.data.scenes.remove(staging)
    bpy.context.preferences.filepaths.save_version = 0
    file = folder / f"{manifest['slug']}_octane.blend"
    bpy.ops.wm.save_as_mainfile(filepath=str(file), compress=True)
    emit(
        "built",
        file=str(file),
        caps=sum("kit" in item for item in bpy.data.objects),
        meshes=len(manifest["meshes"]),
        cameras=[entry["name"] for entry in (manifest.get("kit_sheet") or {}).get("cameras", [])],
        placements=[placed["name"] for placed in manifest["placements"]],
        seconds=round(time.monotonic() - started, 1),
    )


def cast_shadows(scene):
    pt = kernel_of(scene)
    pt.inputs["Diffuse depth"].default_value = 1
    scene["shadow_pass"] = True
    backdrop = scene.objects["Backdrop"]
    setattr(backdrop.octane, f"light_id_pass_{SUN_LIGHT_PASS_ID}", True)
    backdrop.data.materials.clear()
    backdrop.data.materials.append(desk_material({"linear_rgb": (0.5, 0.5, 0.5)}))
    holdout = holdout_material()
    for item in scene.objects:
        if "kit" in item:
            for slot in item.material_slots:
                slot.link = "OBJECT"
                slot.material = holdout


def choose(kind, names, known):
    for name in names:
        if name not in known:
            message = f"there is no {kind} '{name}' (there are: {', '.join(known) or 'none'})"
            raise Failure(f"unknown-{kind}", message)
    return [known[name] for name in names]


def render_pictures(blend, folder, cameras, placements, preset, samples):
    bpy.ops.wm.open_mainfile(filepath=str(existing(blend.resolve())))
    folder = folder.resolve()
    folder.mkdir(parents=True, exist_ok=True)
    settings = PRESETS[preset]
    samples = samples or settings["samples"]

    def take(camera, shown, name, n_samples):
        started = time.monotonic()
        scene = camera.users_scene[0]
        look_through(scene, camera, settings["percentage"])
        file = folder / f"{scene['slug']}_{name}_{preset}.png"
        render(scene, file, settings["depth"], n_samples, f"{camera['name']} {shown}")
        fields = {
            "camera": camera["name"],
            "pass": shown,
            "size_px": [side * settings["percentage"] // 100 for side in camera["size_px"]],
            "samples": n_samples,
            "seconds": round(time.monotonic() - started, 1),
        }
        emit("rendered", file=str(file), **fields)

    found = [camera for scene in bpy.data.scenes for camera in cameras_of(scene)]
    for camera in found:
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
        take(camera, "shadow", f"{camera['name']}_shadow", max(samples // 4, 1))


def main(arguments):
    parser = argparse.ArgumentParser(prog="fusio_octane.py", description=__doc__.split("\n")[0])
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
    options = parser.parse_args(arguments)
    try:
        if bpy.app.version < OLDEST_BLENDER:
            oldest = ".".join(map(str, OLDEST_BLENDER))
            message = f"this is Blender {bpy.app.version_string}, and {oldest} is needed"
            raise Failure("old-blender", message)
        if "octane" not in bpy.context.preferences.addons:
            raise Failure("missing-octane", "the OctaneRender Blender addon is not enabled")
        if options.command == "build":
            build(options.export, not options.no_colour_check)
        else:
            chosen = (options.camera, options.placement, options.preset, options.samples)
            render_pictures(options.blend, options.output, *chosen)
    except Failure as failure:
        emit("error", code=failure.code, message=str(failure))
        sys.exit(1)
    except Exception as error:
        emit("error", code="internal", message=repr(error))
        raise


if __name__ == "__main__":
    main(sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else [])
