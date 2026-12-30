# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 Fusio Contributors
"""Colour-true Octane renders of a keyset, from the folder that `fusio export` writes.

It runs inside Blender with the OctaneRender addon enabled and `OctaneServer` running, headless,
and needs nothing but `fusio_common.py` beside this file and the export:

    blender -b --python-exit-code 1 -P backends/blender/fusio_octane.py -- build EXPORT
    blender -b --python-exit-code 1 -P backends/blender/fusio_octane.py -- render BLEND -o DIR

`build` reads EXPORT/manifest.json with the meshes and the legend atlas next to it. It writes
EXPORT/<slug>-octane.blend — with one scene per kit-sheet camera (sharing kit collections) and one
scene per keyboard placement — and EXPORT/<slug>-octane-legends.png, the legends that it shows, which
has to stay beside it. EXPORT/colour-report-octane.txt comes with them, unless there is no kit sheet
to measure colours on or --no-colour-check skips that. `render` writes to DIR, for each --camera NAME
of the kit sheet, <slug>_<camera>_<preset>.png and, with only the shadows,
<slug>_<camera>_shadow_<preset>.png. For each --placement NAME it writes the picture of the
keyboard, <slug>_layout_<placement>_<preset>.png, or one from each of its cameras if it has several,
<slug>_layout_<placement>_<camera>_<preset>.png. Without either option it takes all pictures. The
preset is `preview` (8 bits, half size) or `final` (16 bits, full size); --samples N overrides its
own number of samples. Shadows take a quarter of them.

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

from dataclasses import dataclass, field
import importlib.util
import os
import shutil
import sys
import time
import zlib
from math import pi, radians, sin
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
    load_pixels,
    measure_probes,
    new_collection,
    parse_sample_progress,
    read_manifest,
    remove_temporary_folders,
    run_calibration,
    run_render_pictures,
    save_blend_atomic,
    srgb,
    temporary_folder,
    to_light,
    write_colour_report,
)

OLDEST_BLENDER = (5, 0)
CLIP_UV_OFFSET = 10.0
SEED_STRIDE = 256  # per-cap seed packed into (floor(u), floor(v)) in [0, 255]^2
SEED_MOD = 65521  # largest prime < SEED_STRIDE**2 (avoids low-bit crc32 collisions)
RIG_SCALE = 0.29  # near what Octane calibration finds for directional lights
SHEEN_GAIN = 1.23  # so that a level metallic top is as bright as in Cycles, measured on six colours
SUN_LIGHT_PASS_ID = 2
PROBE_SAMPLES = 128
COLOUR_REPORT_FILE = "colour-report-octane.txt"
INK_COLOUR_SPACE = "Linear sRGB + Legacy gamma"
UNRESPONSIVE_TIMEOUT_S = 10.0  # abort if OctaneServer stays unresponsive during a render
_CLI_MODE = False


def check_octane_server():
    """Fail fast with a stable code when OctaneServer is not reachable."""
    try:
        from octane import OctaneBlender

        connected, _ = OctaneBlender().is_server_connected(2000)
    except Exception as error:
        raise Failure("octane-server-down", f"cannot reach OctaneServer: {error}") from error
    if not connected:
        raise Failure("octane-server-down", "OctaneServer is not running or not reachable")


def _is_server_error(error):
    text = str(error)
    if "Cannot connect to Octane Server" in text or "Octane Server is not valid" in text:
        return True
    try:
        from octane import OctaneBlender

        connected, _ = OctaneBlender().is_server_connected(2000)
        return not connected
    except Exception:
        return True


def _abort_server_down(message, unfinished=None):
    """Remove an unfinished picture and all temporary folders, emit `octane-server-down`, and exit
    immediately so Blender does not hang in the Octane add-on's `exit_octane_client()` shutdown
    hook."""
    if unfinished is not None:
        unfinished.unlink(missing_ok=True)
    remove_temporary_folders()
    emit("error", code="octane-server-down", message=message)
    sys.stdout.flush()
    sys.stderr.flush()
    os._exit(1)


# --------------------------------------------------------------------------------- OSL shaders

_OSL_COMMON = r"""
float fbm3(point q, int octaves) {
    float sum = 0.0;
    float amp = 1.0;
    float norm = 0.0;
    point p = q;
    for (int i = 0; i < octaves; i++) {
        sum += amp * noise("snoise", p);
        norm += amp;
        amp *= 0.5;
        p *= 2.0;
    }
    return 0.5 * sum / norm + 0.5;
}

vector ink_masks(color cov) {
    return vector(
        smoothstep(0.45, 0.55, cov[0]),
        smoothstep(0.45, 0.55, cov[1]),
        smoothstep(0.45, 0.55, cov[2])
    );
}

float printed_film(vector k, vector printed) {
    return max(k[0] * printed[0], max(k[1] * printed[1], k[2] * printed[2]));
}

float pixel_width_um() {
    vector dpx = transform("object", Dx(P)) * 1e6;
    vector dpy = transform("object", Dy(P)) * 1e6;
    return min(length(dpx), length(dpy));
}

vector grain_shown(vector spacing_um, float px_um, float fade_on) {
    if (fade_on <= 0.5 || px_um <= 0.0) {
        return vector(1.0, 1.0, 1.0);
    }
    return vector(
        smoothstep(0.1, 0.25, spacing_um[0] / px_um),
        smoothstep(0.1, 0.25, spacing_um[1] / px_um),
        smoothstep(0.1, 0.25, spacing_um[2] / px_um)
    );
}

void tangent_frame(normal n, vector dpdu, output vector t, output vector b) {
    t = dpdu - n * dot(dpdu, n);
    if (length(t) > 1e-12) {
        t = normalize(t);
    } else {
        vector ref_v = abs(n[2]) < 0.9 ? vector(0, 0, 1) : vector(1, 0, 0);
        t = normalize(cross(ref_v, n));
    }
    b = cross(n, t);
}

float cap_seed_id(float u_val, float v_val) {
    return floor(u_val) + floor(v_val) * __SEED_STRIDE__;
}

vector cap_seed_offset(float u_val, float v_val) {
    float su = floor(u_val);
    float sv = floor(v_val);
    // Bounded offset in [0, 100) mm per axis so float32 finite differences stay accurate
    // and all SEED_MOD seeds map to distinct 3D offsets.
    return vector(
        fmod(su * 61.803399 + sv * 29.411765, 100.0),
        fmod(su * 32.471796 + sv * 73.137255, 100.0),
        fmod(su * 22.074408 + sv * 41.960784, 100.0)
    );
}
""".replace("__SEED_STRIDE__", f"{float(SEED_STRIDE):.1f}")

# Samples the legend atlas with object-space ink-edge blur/wobble and optional um offset, clipped
# to the shifted [10, 11]^2 ClipUV rectangle so meshes without Fusio UVs fall back to plain plastic.
OSL_INK_PROJECTION = _OSL_COMMON + r"""
shader fusio_ink_projection(
    point atlas = point(u, v, 0),
    point clip = point(u, v, 0),
    point grain = point(u, v, 0),
    float blur_half_um = 35.0,
    float wobble_um = 15.0,
    vector offset_um = vector(0.0, 0.0, 0.0),
    float per_u = 0.0,
    float per_v = 0.0,
    output point uvw = 0
)
{
    int inside = clip[0] >= 10.0 && clip[0] <= 11.0 && clip[1] >= 10.0 && clip[1] <= 11.0;
    if (!inside) {
        uvw = point(-1.0, -1.0, 0.0);
        return;
    }
    point q = transform("object", P) * 1000.0 + cap_seed_offset(grain[0], grain[1]);
    vector blur = vector(0.0, 0.0, 0.0);
    if (blur_half_um > 0.0) {
        vector h1 = noise("hash", q * 1000.0);
        vector h2 = noise("hash", q * 1000.0 + vector(17.3));
        blur = (h1 + h2 - vector(1.0)) * blur_half_um;
    }
    vector wander = (vector(fbm3(q * 10.0, 3), fbm3(q * 10.0 + vector(31.7), 3), 0.0) * 2.0 - vector(1.0)) * wobble_um;
    vector beside = blur + wander + offset_um;
    uvw = point(atlas[0] + beside[0] * per_u, atlas[1] + beside[1] * per_v, 0.0);
}
"""

# 3-scale packed Voronoi dome grain with camera-adaptive fade, grain_strength, wall_share,
# UV-print fill/height, and doubleshot seam groove via offset smooth atlas lookups.
OSL_GRAIN_NORMAL = _OSL_COMMON + r"""
float voronoi_f1_sq(point q) {
    point cell = floor(q);
    float best = 1e9;
    for (int i = -1; i <= 1; i++) {
        for (int j = -1; j <= 1; j++) {
            for (int k = -1; k <= 1; k++) {
                point c = cell + vector(i, j, k);
                vector jitter = noise("cell", c);
                vector d = q - (c + jitter);
                best = min(best, dot(d, d));
            }
        }
    }
    return best;
}

float packed_dome_height(point q, vector spacing_um, vector shown, float ratio) {
    float fall = 0.0;
    if (shown[0] > 0.0) {
        fall += voronoi_f1_sq(q * (1000.0 / spacing_um[0])) * shown[0] * spacing_um[0];
    }
    if (shown[1] > 0.0) {
        fall += voronoi_f1_sq((q + vector(37.1, -37.1, 18.5)) * (1000.0 / spacing_um[1])) * shown[1] * spacing_um[1];
    }
    if (shown[2] > 0.0) {
        fall += voronoi_f1_sq((q + vector(74.2, -74.2, 37.0)) * (1000.0 / spacing_um[2])) * shown[2] * spacing_um[2];
    }
    return -ratio * fall;
}

float ink_relief(color cov, vector inks_printed, float uv_height_um, float seam_depth_um, float seam_width) {
    vector k = ink_masks(cov);
    float h = printed_film(k, inks_printed) * uv_height_um;
    if (seam_depth_um > 0.0 && seam_width > 0.0) {
        float g0 = clamp((cov[0] - 0.5) / seam_width + 0.5, 0.0, 1.0);
        float g1 = clamp((cov[1] - 0.5) / seam_width + 0.5, 0.0, 1.0);
        float g2 = clamp((cov[2] - 0.5) / seam_width + 0.5, 0.0, 1.0);
        float n0 = g0 * (1.0 - g0) * 4.0 * (1.0 - inks_printed[0]);
        float n1 = g1 * (1.0 - g1) * 4.0 * (1.0 - inks_printed[1]);
        float n2 = g2 * (1.0 - g2) * 4.0 * (1.0 - inks_printed[2]);
        h -= max(n0, max(n1, n2)) * seam_depth_um;
    }
    return h;
}

shader fusio_grain_normal(
    color coverage = color(0, 0, 0),
    color cov_0 = color(0, 0, 0),
    color cov_du = color(0, 0, 0),
    color cov_dv = color(0, 0, 0),
    float ink_step_um = 25.0,
    vector dome_spacing_um = vector(50.0, 100.0, 200.0),
    float dome_height_ratio = 0.14,
    float grain_strength = 1.0,
    float fade_grain = 1.0,
    float wall_share = 0.5,
    float wall_max_z = 0.45,
    float top_min_z = 0.80,
    vector inks_printed = vector(0, 0, 0),
    float texture_fill = 0.1,
    float uv_height_um = 2.0,
    float seam_depth_um = 0.0,
    float seam_width = 0.35,
    output color out_normal = color(0.5, 0.5, 1.0)
)
{
    float px_um = pixel_width_um();
    vector shown = grain_shown(dome_spacing_um, px_um, fade_grain);

    normal n = normalize(transform("object", N));
    float on_top = smoothstep(wall_max_z, top_min_z, n[2]);
    float wall_mult = mix(wall_share, 1.0, on_top);

    vector t, b;
    tangent_frame(n, transform("object", dPdu), t, b);

    vector k = ink_masks(coverage);
    float film = printed_film(k, inks_printed);
    float fill_scale = 1.0 - film * texture_fill;

    float e = 0.002;
    float dh_t = 0.0;
    float dh_b = 0.0;
    float eff_ratio = dome_height_ratio * grain_strength;
    if (eff_ratio > 0.0 && (shown[0] > 0.0 || shown[1] > 0.0 || shown[2] > 0.0)) {
        point q = transform("object", P) * 1000.0 + cap_seed_offset(u, v);
        float h0 = packed_dome_height(q, dome_spacing_um, shown, eff_ratio);
        float ht = packed_dome_height(q + t * e, dome_spacing_um, shown, eff_ratio);
        float hb = packed_dome_height(q + b * e, dome_spacing_um, shown, eff_ratio);
        float scale_h = wall_mult * fill_scale;
        dh_t = (h0 - ht) * scale_h;
        dh_b = (h0 - hb) * scale_h;
    }

    if (uv_height_um > 0.0 || seam_depth_um > 0.0) {
        float h_ink0 = ink_relief(cov_0, inks_printed, uv_height_um, seam_depth_um, seam_width);
        float h_inku = ink_relief(cov_du, inks_printed, uv_height_um, seam_depth_um, seam_width);
        float h_inkv = ink_relief(cov_dv, inks_printed, uv_height_um, seam_depth_um, seam_width);
        float ink_scale = (e * 1000.0) / max(ink_step_um, 1e-3);
        dh_t += (h_ink0 - h_inku) * ink_scale;
        dh_b += (h_ink0 - h_inkv) * ink_scale;
    }

    vector s = vector(dh_t, dh_b, e * 1000.0);
    out_normal = color(normalize(s)) * 0.5 + color(0.5);
}
"""

# Camera-adaptive roughness: folds lost grain slope variance into top/wall roughness,
# with UV-printed ink roughness override.
OSL_ROUGHNESS = _OSL_COMMON + r"""
shader fusio_roughness(
    color coverage = color(0, 0, 0),
    vector dome_spacing_um = vector(50.0, 100.0, 200.0),
    float dome_height_ratio = 0.14,
    float grain_strength = 1.0,
    float fade_grain = 1.0,
    float wall_share = 0.5,
    float wall_max_z = 0.45,
    float top_min_z = 0.80,
    float top_roughness = 0.17,
    float wall_roughness = 0.45,
    vector inks_printed = vector(0, 0, 0),
    float uv_roughness = 0.50,
    output float out_roughness = 0.17
)
{
    float px_um = pixel_width_um();
    vector shown = grain_shown(dome_spacing_um, px_um, fade_grain);
    float eff_ratio = dome_height_ratio * grain_strength;
    float layer_var = 0.80 * eff_ratio * eff_ratio;
    float lost_var = layer_var * (
        (1.0 - shown[0] * shown[0]) +
        (1.0 - shown[1] * shown[1]) +
        (1.0 - shown[2] * shown[2])
    );
    lost_var = min(lost_var, 1.0);

    normal n = normalize(transform("object", N));
    float on_top = smoothstep(wall_max_z, top_min_z, n[2]);
    float base_r = mix(wall_roughness, top_roughness, on_top);
    float height_scale = mix(wall_share, 1.0, on_top);
    float r = min(1.0, pow(pow(base_r, 4.0) + lost_var * height_scale * height_scale, 0.25));

    vector k = ink_masks(coverage);
    float film = printed_film(k, inks_printed);
    out_roughness = mix(r, uv_roughness, film);
}
"""

# Metallic ABS as in fusio_cycles.py: what the melt left (`melt_flow`), the flake that a point is in,
# and the share of the light that goes to the sheen. Octane has no properties of objects, so the
# numbers of the plastic and the flow marks of each cap are in the code (see `metallic_osl`), and a
# cap finds its own by the seed in its GrainUV.
_OSL_METALLIC_COMMON = _OSL_COMMON + r"""
void cap_marks(float id, output vector from[4], output vector to[4], output vector arc[2]) {
    for (int i = 0; i < 4; i++) {
        from[i] = vector(0.0);
        to[i] = vector(0.0);
    }
    arc[0] = vector(0.0);
    arc[1] = vector(0.0);
__CAP_MARKS__
}

float noise_along(float x, float seed) {
    return 0.5 + 0.5 * noise("snoise", x, seed);
}

// A saw with an edge on one side, which fades to the other, and where on the cap there is one.
float folded(float at, float edge) {
    float saw = at - floor(at);
    return smoothstep(0.0, edge, saw) * (1.0 - saw);
}

float here_of(vector where) {
    return smoothstep(0.45, 0.70, fbm3(where * 0.8 + vector(31.7), 2));
}

void melt_flow(
    vector p, normal n, float id, float shown,
    output float even, output float dark, output vector lean, output float on_side
) {
    float seed = fmod(id * 0.618034, 100.0);
    on_side = smoothstep(0.5, 0.8, abs(n[0]));
    float on_front = smoothstep(0.5, 0.8, -n[1]);
    float on_wall = 1.0 - smoothstep(0.45, 0.8, n[2]);
    float along = -p[1] - p[2];

    // Folds, on all of the cap.
    float slant = __side_wall_slant__;
    float upright = sqrt(1.0 - slant * slant);
    float across = mix(p[0], p[1] * upright - p[2] * slant, on_side);
    float down = mix(along, -p[1] * slant - p[2] * upright, on_side);
    vector where = vector(across / __folds_patch_width_mm__, down / __folds_patch_length_mm__, seed);
    float saw = across / __folds_spacing_mm__ + fbm3(where, 2) * __folds_wander__ + seed;
    float fold = (folded(saw, 0.1) * 2.0 - 0.9) * here_of(where) * shown;
    float contrast = mix(__top_contrast__, __front_wall_contrast__, on_wall);
    even = 1.0 + fold * mix(contrast, __side_wall_contrast__, on_side);
    float tilt = fold * mix(__top_lean_slope__, __side_wall_lean_slope__, on_side);

    // Lines and arcs: a dark core, and flakes that lean away from it on either side.
    vector from[4];
    vector to[4];
    vector arc[2];
    cap_marks(id, from, to, arc);
    dark = 0.0;
    float beside = 0.0;
    float wake = 0.0;
    for (int i = 0; i < 4; i++) {
        float strength = from[i][2] * shown * (1.0 - on_side);
        if (strength <= 0.0) {
            continue;
        }
        float way = mix(from[i][0], to[i][0], smoothstep(-from[i][1], -to[i][1], -p[1]));
        way += noise_along(along / __wander_length_mm__, from[i][0] * 7.7 + seed) * __wander_mm__;
        way -= 0.5 * __wander_mm__;
        // The melt is stirred on either side of where it met.
        float reach = (p[0] - way) / __wake_width_mm__;
        wake = max(wake, exp(-reach * reach) * smoothstep(-1.0, 1.0, from[i][1] - p[1]));
        if (p[1] >= from[i][1] || p[1] <= to[i][2]) {
            continue;
        }
        strength *= smoothstep(0.25, 0.5, noise_along(along * 0.35, from[i][0] * 3.1 + seed));
        float away = p[0] - way;
        float core = away / (__line_width_um__ / 1000.0);
        float soft = away / __fold_width_mm__;
        dark = max(dark, exp(-core * core) * strength);
        beside += soft * exp(-soft * soft) * strength;
    }
    for (int i = 0; i < 2; i++) {
        float outwards = arc[i][1] < 0.0 ? -1.0 : 1.0;
        float out = (p[0] - arc[i][0]) * outwards;
        float top = __arc_height_mm__;
        float strength = arc[i][2] * shown * on_front * __arc_share__;
        strength *= 1.0 - smoothstep(top * 0.4, top, p[2]);
        if (strength <= 0.0 || out <= -1.0) {
            continue;
        }
        float bend = (noise_along(p[2] * 0.5, arc[i][0] * 5.3 + seed) - 0.5) * 1.2;
        float away = (out - p[2] * abs(arc[i][1]) - p[2] * p[2] * 0.06 - bend) * 0.7;
        float core = away / (__arc_width_um__ / 1000.0);
        float soft = away / __fold_width_mm__;
        dark = max(dark, exp(-core * core) * strength);
        beside += soft * exp(-soft * soft) * strength * outwards;
    }
    // Swirls, most of them in front of the legend.
    where = vector(p[0] / __swirls_patch_width_mm__, along / __swirls_patch_length_mm__, seed + 50.0);
    saw = p[0] / __swirls_spacing_mm__ + fbm3(where, 2) * __swirls_wander__ + seed;
    float swirl = folded(saw, 0.3) * here_of(where) * mix(__elsewhere_share__, 1.0, wake);
    swirl *= (1.0 - on_wall) * shown;
    even *= 1.0 - swirl * __contrast__;
    tilt += beside * __fold_lean_slope__;
    lean = vector(tilt * (1.0 - on_side), tilt * on_side, 0.0);
}

// The flake that a point is in: which way it leans, from -1 to 1 on each axis, and how brightly it
// glints, which is 0 for one that lies flat.
void flake_of(point at, output vector own, output float bright) {
    point g = at * (1000.0 / __flake_spacing_um__);
    point cell = floor(g);
    float best = 1e9;
    point mine = cell;
    for (int i = -1; i <= 1; i++) {
        for (int j = -1; j <= 1; j++) {
            for (int k = -1; k <= 1; k++) {
                point c = cell + vector(i, j, k);
                vector jitter = noise("cell", c);
                float d = distance(g, c + jitter);
                if (d < best) {
                    best = d;
                    mine = c;
                }
            }
        }
    }
    vector dice = noise("cell", mine + vector(0.5, 57.5, 3.5));
    own = noise("cell", mine + vector(91.5, 0.5, 11.5));
    own = own * 2.0 - vector(1.0);
    bright = dice[0] < __tilted_share__ ? pow(dice[1], __rarity__) : 0.0;
}

float luminance_of(color c) {
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
}

// The two lobes of the sheen: the tight one is paler than the palette and the broad one deeper, by
// as much in all. And the colour of the flakes.
void sheen_colours(color c, output color pale, output color deep, output color glint) {
    color grey = color(luminance_of(c));
    float tight = __tight_share__;
    float tint = __tight_tint__;
    pale = grey + (c - grey) * tint;
    deep = max(grey + (c - grey) * ((1.0 - tight * tint) / (1.0 - tight)), color(0.0));
    float brightest = max(max(c[0], c[1]), max(c[2], 1e-4));
    // A dark pigment dims a flake, as light has to pass it twice.
    glint = mix(color(1.0), c / brightest, __flake_tint__) * sqrt(grey[0]) * __reflectance__;
}

void plastic_of(
    color coverage, color cap_col, color leg_col, color sub_col, color sub2_col,
    float cap_metallic, vector inks_metallic, output color base, output float metal
) {
    vector k = ink_masks(coverage);
    metal = mix(cap_metallic, inks_metallic[0], k[0]);
    metal = mix(metal, inks_metallic[1], k[1]);
    metal = mix(metal, inks_metallic[2], k[2]);
    base = mix(cap_col, leg_col, k[0]);
    base = mix(base, sub_col, k[1]);
    base = mix(base, sub2_col, k[2]);
}
"""

_OSL_METALLIC_PARAMS = """    color coverage = color(0, 0, 0),
    color cap_col = color(0.5, 0.5, 0.5),
    color leg_col = color(0.1, 0.1, 0.1),
    color sub_col = color(0.1, 0.1, 0.1),
    color sub2_col = color(0.1, 0.1, 0.1),
    float cap_metallic = 0.0,
    vector inks_metallic = vector(0, 0, 0),
    float flow_marks = 1.0,
    float flake_light = 1.0,"""

_OSL_METALLIC_START = """    color base;
    float metal;
    plastic_of(
        coverage, cap_col, leg_col, sub_col, sub2_col, cap_metallic, inks_metallic, base, metal
    );
    // Without its light, metallic plastic is as solid as any: so its colour is measured.
    metal = flake_light > 0.0 ? metal : 0.0;
    float even = 1.0;
    float dark = 0.0;
    float on_side = 0.0;
    vector lean = vector(0.0);
    vector own = vector(0.0);
    float bright = 0.0;
    vector p = transform("object", P) * 1000.0;
    normal n = normalize(transform("object", N));
    if (metal > 0.0) {
        melt_flow(p, n, cap_seed_id(u, v), flow_marks, even, dark, lean, on_side);
        flake_of(p + cap_seed_offset(u, v), own, bright);
    }
    float kept = metal * (1.0 - dark * __sheen_loss__);
    // OctaneMetallicLayer takes this share of the light from what is under it.
    float share = clamp(even * kept * __sheen_share__, 0.0, 0.95);
    color pale;
    color deep;
    color glint;
    sheen_colours(base, pale, deep, glint);"""


def _metallic_shader(name, output_decl, body, extra_params=""):
    params = _OSL_METALLIC_PARAMS + ("\n" + extra_params if extra_params else "")
    head = f"\nshader {name}(\n{params}\n    {output_decl}\n)\n{{\n"
    return _OSL_METALLIC_COMMON + head + _OSL_METALLIC_START + "\n" + body + "\n}\n"


# What the sheen and the flakes leave of the palette's colour, made up for what the layer takes.
OSL_METALLIC_BODY = _metallic_shader(
    "fusio_metallic_body",
    "output color out_col = color(0.5, 0.5, 0.5)",
    """    color sheen = pale * __tight_share__ + deep * (1.0 - __tight_share__);
    color taken = sheen * __sheen_share__ + glint * __mean_share__;
    color body = max(base - taken * metal, color(0.0)) * (1.0 - dark * metal * __darkening__);
    out_col = min(color(1.0), body / (1.0 - share));""",
)

OSL_SHEEN_SHARE = _metallic_shader(
    "fusio_sheen_share", "output float out_share = 0.0", "    out_share = share;"
)

OSL_SHEEN_COLOUR = _metallic_shader(
    "fusio_sheen_colour",
    "output color out_col = color(0.5, 0.5, 0.5)",
    "    out_col = pale * __tight_share__ + deep * (1.0 - __tight_share__);",
)

# The normals of the flat flakes and of a tilted one. In the layer, a flake that glints brightly is
# tilted and all others are flat.
_OSL_LEANING = """    // The sheen follows a share of the grain, which comes as a normal map.
    vector t, b;
    tangent_frame(n, transform("object", dPdu), t, b);
    vector g = vector(grain[0], grain[1], grain[2]) * 2.0 - vector(1.0);
    vector grained = normalize(t * g[0] + b * g[1] + n * g[2]);
    vector around = normalize(mix(vector(n), grained, __grain_share__));
    vector flat_lean = lean + own * __sheen_tilt_slope__;
    vector tilted_lean = lean + own * __flake_tilt_slope__;
    vector flat_n = normalize(around + flat_lean - around * dot(flat_lean, around));
    vector tilted_n = normalize(around + tilted_lean - around * dot(tilted_lean, around));
"""

OSL_SHEEN_NORMAL = _metallic_shader(
    "fusio_sheen_normal",
    "output color out_normal = color(0.5, 0.5, 1.0)",
    _OSL_LEANING
    + """    vector m = normalize(mix(flat_n, tilted_n, bright));
    out_normal = color(dot(m, t), dot(m, b), dot(m, n)) * 0.5 + color(0.5);""",
    extra_params="    color grain = color(0.5, 0.5, 1.0),",
)

# The image of `SHEEN_ARCH` in the sheen and in the flakes, over what a level top shows from the same
# side, as fusio_cycles.py has it. Octane's world has y up.
OSL_SHEEN_LIGHT = _metallic_shader(
    "fusio_sheen_light",
    "output color out_col = color(0, 0, 0)",
    """    out_col = color(0.0);
    if (metal > 0.0) {
"""
    + _OSL_LEANING
    + """        vector view = -normalize(I);
        vector up = vector(0.0, 1.0, 0.0);
        vector flat_w = normalize(transform("object", "world", flat_n));
        vector tilted_w = normalize(transform("object", "world", tilted_n));
        vector arch[3] = {__ARCH__};
        float level[2] = {0.0, 0.0};
        float sheen[2] = {0.0, 0.0};
        float flakes = 0.0;
        for (int i = 0; i < 3; i++) {
            vector light = arch[i];
            vector middle = normalize(view + light);
            level[0] += lobe(up, light, middle, __BROAD_SPREAD__);
            level[1] += lobe(up, light, middle, __TIGHT_SPREAD__);
            sheen[0] += lobe(flat_w, light, middle, __BROAD_SPREAD__);
            sheen[1] += lobe(flat_w, light, middle, __TIGHT_SPREAD__);
            flakes += lobe(tilted_w, light, middle, __FLAKE_SPREAD__);
        }
        float broad = min(sheen[0] / max(level[0], 1e-4), 3.0) * (1.0 - __tight_share__);
        float tight = min(sheen[1] / max(level[1], 1e-4), 3.0) * __tight_share__;
        float sparkle = min(flakes / max(level[1], 1e-4), 40.0) * bright;
        sparkle *= kept * mix(1.0, __side_wall_share__, on_side);
        color light = (deep * broad + pale * tight) * even * kept * __sheen_share__;
        out_col = (light + glint * sparkle) * flake_light * __SHEEN_GAIN__;
    }""",
    extra_params="    color grain = color(0.5, 0.5, 1.0),",
).replace(
    "void plastic_of(",
    """// What a lobe mirrors of a lamp (GGX): `spread` is the fourth power of its roughness and more, by how
// wide the lamp is.
float lobe(vector normal_w, vector light, vector middle, float spread) {
    float aligned = max(dot(normal_w, middle), 0.0);
    float below = (aligned * aligned * (spread - 1.0) + 1.0) * dot(middle, light);
    return max(dot(normal_w, light), 0.0) * spread / (4.0 * M_PI * below * below);
}

void plastic_of(""",
    1,
)


def _osl_number(value):
    return f"{float(value):.6g}" if "e" in f"{float(value):.6g}" else f"{float(value):.6f}"


def cap_marks_osl(marks):
    """Sets the flow marks of the cap with some seed, by halves: a chain of all caps would have every
    point ask for each of them."""
    marks = sorted(marks.items())

    def choose(low, high, indent):
        pad = "    " * indent
        if high - low == 1:
            seed, numbers = marks[low]
            lines = [f"{pad}if (id == {seed}.0) {{"]
            for name, vector in numbers:
                value = ", ".join(map(_osl_number, vector))
                lines.append(f"{pad}    {name} = vector({value});")
            return [*lines, f"{pad}}}"]
        middle = (low + high) // 2
        lines = [f"{pad}if (id < {marks[middle][0]}.0) {{", *choose(low, middle, indent + 1)]
        return [*lines, f"{pad}}} else {{", *choose(middle, high, indent + 1), f"{pad}}}"]

    return "\n".join(choose(0, len(marks), 1)) if marks else ""


def flow_marks_by_seed(caps):
    """What `cap_marks_osl` sets for each metallic cap, by its seed. Marks without strength are left
    out, as they are set already."""
    marks = {}
    for cap in caps:
        if not cap.get("flow_marks"):
            continue
        found = flow_properties(cap)
        numbers = []
        for i in range(FLOW_LINES):
            if found[f"flow_line_{i}_from"][2] > 0.0:
                numbers += [(f"{end}[{i}]", found[f"flow_line_{i}_{end}"]) for end in ("from", "to")]
        numbers += [(f"arc[{i}]", found[f"flow_arc_{side}"]) for i, side in enumerate(("left", "right"))]
        marks.setdefault(cap_seed_id(cap["name"]), numbers)
    return marks


def metallic_osl(code, numbers, marks):
    """The code of a shader of metallic plastic with the plastic's numbers and the caps' marks in it."""
    parts = ("sheen", "flakes", "folds", "swirls", "flow_lines")
    sheen, flakes, folds, swirls, lines = (numbers[part] for part in parts)

    def spread(roughness, degrees):
        return roughness**4 + (radians(degrees) / 4) ** 2

    values = {**folds, **swirls, **lines}
    for part, own in (("folds", folds), ("swirls", swirls)):
        values[f"{part}_patch_width_mm"], values[f"{part}_patch_length_mm"] = own["patch_mm"]
        values |= {f"{part}_{k}": own[k] for k in ("spacing_mm", "wander")}
    for name in ("patch_mm", "spacing_mm", "wander"):
        del values[name]
    values |= {k: sheen[k] for k in ("tight_share", "tight_tint", "grain_share")}
    values |= {"sheen_share": sheen["share"], "sheen_tilt_slope": sheen["max_tilt_slope"]}
    values |= {k: flakes[k] for k in ("tilted_share", "reflectance", "rarity", "side_wall_share", "mean_share")}
    values |= {"flake_spacing_um": flakes["spacing_um"], "flake_tint": flakes["tint"]}
    values |= {"flake_tilt_slope": flakes["max_tilt_slope"]}
    values |= {
        "SHEEN_GAIN": SHEEN_GAIN,
        "BROAD_SPREAD": spread(sheen["roughness"], SHEEN_ARCH_WIDTH),
        "TIGHT_SPREAD": spread(sheen["tight_roughness"], SHEEN_ARCH_WIDTH),
        "FLAKE_SPREAD": spread(flakes["roughness"], FLAKE_GLINT_WIDTH),
    }
    for name, value in values.items():
        code = code.replace(f"__{name}__", _osl_number(value))
    # Octane's world is y-up: Blender's (x, y, z) is its (x, z, -y).
    arch = [to_light(*lamp) for lamp in SHEEN_ARCH]
    arch = ", ".join(f"vector({', '.join(map(_osl_number, (l.x, l.z, -l.y)))})" for l in arch)
    return code.replace("__ARCH__", arch).replace("__CAP_MARKS__", cap_marks_osl(marks))


# ----------------------------------------------------------------------------------- materials


def get_osl_input(node, prefix):
    spaced = prefix.replace("_", " ")
    for s in node.inputs:
        if (
            s.name in (prefix, spaced)
            or s.name.startswith(prefix + " (")
            or s.name.startswith(spaced + " (")
        ):
            return s
    raise Failure("missing-socket", f"{node.name} has no OSL socket '{prefix}'")


def set_osl_input(node, prefix, value):
    get_osl_input(node, prefix).default_value = value


def make_osl(tree, node_type, name, code, node_name=None, text_name=None):
    """A node with an OSL shader. Those of one name share its text, unless it has one of its own."""
    from octane.utils import consts

    text = bpy.data.texts.get(text_name or name)
    if text is None:
        text = bpy.data.texts.new(text_name or name)
        text.write(code)
    node = tree.nodes.new(node_type)
    node.name = node_name or name
    node.script_type = "INTERNAL"
    node.internal_file_path = text.name
    node.a_shader_code = code
    node.compile_osl_node()
    if node.a_result != consts.COMPILE_SUCCESS:
        raise Failure("osl-compile-failed", f"OSL shader '{name}' failed to compile")
    return node


def colour_input(tree, label, rgb):
    node = tree.nodes.new("OctaneRGBColor")
    node.name = node.label = label
    node.a_value = tuple(rgb)
    return node


def float_input(tree, label, value):
    node = tree.nodes.new("OctaneFloatValue")
    node.name = node.label = label
    if isinstance(value, (tuple, list)):
        padded = tuple(float(v) for v in value) + (0.0,) * (4 - len(value))
        node.a_value = padded[:4]
    else:
        node.a_value = (float(value), 0.0, 0.0, 0.0)
    return node


def new_material_tree(name):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    t = mat.node_tree
    t.nodes.clear()
    out = t.nodes.new("ShaderNodeOutputMaterial")
    return mat, t, out


def uv_projection(tree, uv_set):
    node = tree.nodes.new("OctaneMeshUVProjection")
    node.inputs["UV set"].default_value = uv_set
    return node


def atlas_lookup(tree, name, atlas_image, uvs, ink_edge, atlas, blur=True, offset_um=(0.0, 0.0, 0.0)):
    """Wire an `OctaneOSLProjection` -> `OctaneRGBImage` lookup of `legends.png`."""
    uv_grain, uv_atlas, uv_clip = uvs
    proj = make_osl(
        tree,
        "OctaneOSLProjection",
        "fusio_ink_projection.osl",
        OSL_INK_PROJECTION,
        node_name=f"{name}_proj" if name != "Atlas" else "fusio_ink_projection.osl",
    )
    tree.links.new(uv_atlas.outputs[0], get_osl_input(proj, "atlas"))
    tree.links.new(uv_clip.outputs[0], get_osl_input(proj, "clip"))
    tree.links.new(uv_grain.outputs[0], get_osl_input(proj, "grain"))
    set_osl_input(proj, "blur_half_um", float(ink_edge["blur_um"]) / 2.0 if blur else 0.0)
    set_osl_input(proj, "wobble_um", float(ink_edge["wobble_um"]))
    set_osl_input(proj, "offset_um", tuple(float(v) for v in offset_um))
    atlas_w, atlas_h = atlas["size_px"]
    per_um = float(atlas["px_per_mm"]) / 1000.0
    set_osl_input(proj, "per_u", per_um / float(atlas_w))
    set_osl_input(proj, "per_v", per_um / float(atlas_h))

    img = tree.nodes.new("OctaneRGBImage")
    img.name = name
    img.image = atlas_image
    # The atlas holds amounts of ink, not colours: only this space and a gamma of 1 leave them as they are.
    space = img.inputs["Color space"]
    space.ocio_color_space_name = f" {INK_COLOUR_SPACE}"  # what the add-on's list shows, with its space
    space.formatted_ocio_color_space_name = INK_COLOUR_SPACE
    img.inputs["Legacy gamma"].default_value = 1.0
    img.inputs["Border mode (U)"].default_value = "Black color"
    img.inputs["Border mode (V)"].default_value = "Black color"
    tree.links.new(proj.outputs[0], img.inputs["Projection"])
    return img


@dataclass
class MetallicParams:
    label: str
    marks: dict
    coverage_out: object
    colour_nodes: dict
    cap_metallic: bool
    metallic_inks: list
    metallic_abs: dict


def wire_metallic_colours(tree, node, coverage_out, colour_nodes):
    tree.links.new(coverage_out, get_osl_input(node, "coverage"))
    for sock, key in (
        ("cap_col", "cap"),
        ("leg_col", "legend"),
        ("sub_col", "sub"),
        ("sub2_col", "sub2"),
    ):
        tree.links.new(colour_nodes[key].outputs[0], get_osl_input(node, sock))


def metallic_node(tree, name, code, params):
    """A node with a shader of metallic plastic, which has the marks of this material's caps in it."""
    code = metallic_osl(code, params.metallic_abs, params.marks)
    text_name = f"{name.removesuffix('.osl')}_{params.label}.osl"
    node = make_osl(tree, "OctaneOSLTexture", name, code, text_name=text_name)
    wire_metallic_colours(tree, node, params.coverage_out, params.colour_nodes)
    set_osl_input(node, "cap_metallic", float(params.cap_metallic))
    set_osl_input(node, "inks_metallic", tuple(float(m) for m in params.metallic_inks))
    set_osl_input(node, "flake_light", FLAKE_LIGHT)
    return node


def wire_grain_controls(tree, node, cov_out, controls, plastic, grain, printed_vec):
    """Wire shared labelled grain controls into both `OSL_GRAIN_NORMAL` and `OSL_ROUGHNESS`."""
    tree.links.new(cov_out, get_osl_input(node, "coverage"))
    for sock, key in (
        ("dome_spacing_um", "dome_sizes"),
        ("dome_height_ratio", "dome_height"),
        ("grain_strength", "grain_strength"),
        ("fade_grain", "grain_fade"),
    ):
        tree.links.new(controls[key].outputs[0], get_osl_input(node, sock))
    set_osl_input(node, "wall_share", float(grain["wall_share"]))
    set_osl_input(node, "wall_max_z", float(plastic["wall_max_normal_z"]))
    set_osl_input(node, "top_min_z", float(plastic["top_min_normal_z"]))
    set_osl_input(node, "inks_printed", printed_vec)


def emissive_material(name, colour, power=1.0, visible_on_diffuse=True, visible_on_specular=True):
    mat, t, out = new_material_tree(name)
    diff = t.nodes.new("OctaneDiffuseMaterial")
    diff.inputs["Diffuse"].default_value = (0.0, 0.0, 0.0)
    em = t.nodes.new("OctaneTextureEmission")
    rgb = t.nodes.new("OctaneRGBColor")
    rgb.a_value = tuple(colour)
    t.links.new(rgb.outputs[0], em.inputs["Texture"])
    em.inputs["Power"].default_value = power
    em.inputs["Surface brightness"].default_value = True
    em.inputs["Cast shadows"].default_value = False
    em.inputs["Visible on diffuse"].default_value = visible_on_diffuse
    em.inputs["Visible on specular"].default_value = visible_on_specular
    t.links.new(em.outputs[0], diff.inputs["Emission"])
    t.links.new(diff.outputs[0], out.inputs["Surface"])
    return mat


def style_material(name, cap_colour, inks, manifest, atlas_image, marks=None):
    """One shared Octane material per unique (cap_colour, inks) combination.

    Exposes labelled input nodes for colours, roughness, grain strength, dome sizes/height, and
    camera-adaptive fade toggle so users can adjust a style from one place in Blender. `marks` are
    the flow marks of the metallic caps that wear it, by their seeds.
    """
    materials = manifest["materials"]
    plastic = materials["textured_abs"]
    grain = plastic["grain"]
    uv_print = materials["uv_print"]
    ink_edge = materials["ink_edge"]
    doubleshot = materials["doubleshot"]
    atlas = manifest["atlas"]

    metallic_inks = [inks[ink]["colour"]["finish"] == "metallic" for ink in INKS]
    printed = [inks[ink]["process"] == "uv-print" for ink in INKS]
    metallic_inks = [m and not p for m, p in zip(metallic_inks, printed)]
    cap_metallic = cap_colour["finish"] == "metallic"
    is_metallic = cap_metallic or any(metallic_inks)

    mat, t, out = new_material_tree(f"Style_{name}")
    surf = t.nodes.new("OctaneStandardSurfaceMaterial")
    surf.name = "Surface"
    t.links.new(surf.outputs[0], out.inputs["Surface"])

    # Labelled user-editable inputs.
    colour_nodes = {
        "cap": colour_input(t, "Cap colour", cap_colour["linear_rgb"]),
        "legend": colour_input(t, "Legend colour", inks["legend"]["colour"]["linear_rgb"]),
        "sub": colour_input(t, "Sub colour", inks["sub"]["colour"]["linear_rgb"]),
        "sub2": colour_input(t, "Sub2 colour", inks["sub2"]["colour"]["linear_rgb"]),
    }
    controls = {
        "top_roughness": float_input(t, "Top roughness", plastic["top_roughness"]),
        "wall_roughness": float_input(t, "Wall roughness", plastic["wall_roughness"]),
        "uv_roughness": float_input(t, "UV print roughness", uv_print["roughness"]),
        "grain_strength": float_input(t, "Grain strength", 1.0),
        "dome_sizes": float_input(t, "Dome sizes (um)", grain["dome_spacing_um"]),
        "dome_height": float_input(t, "Dome height", grain["dome_height_ratio"]),
        "grain_fade": float_input(t, "Grain fade", 1.0),
    }

    # UV sets: 1 = GrainUV (tangent frame + per-cap seed), 2 = AtlasUV, 3 = ClipUV (+10 shifted).
    uvs = tuple(uv_projection(t, i) for i in (1, 2, 3))
    cov = atlas_lookup(t, "Atlas", atlas_image, uvs, ink_edge, atlas, blur=True)

    # Base colour: native smoothstep 3-ink mixing for solid styles; metallic OSL for metallic.
    metallic_params = None
    if is_metallic:
        metallic_params = MetallicParams(
            name,
            marks or {},
            cov.outputs[0],
            colour_nodes,
            cap_metallic,
            metallic_inks,
            materials["metallic_abs"],
        )
        body_osl = metallic_node(t, "fusio_metallic_body.osl", OSL_METALLIC_BODY, metallic_params)
        base_col_out = body_osl.outputs[0]
    else:
        cur_col = colour_nodes["cap"].outputs[0]
        for idx, ink in enumerate(INKS):
            ch = t.nodes.new("OctaneChannelPicker")
            ch.inputs["Channel"].default_value = str(idx + 1)
            t.links.new(cov.outputs[0], ch.inputs["Input"])

            edge_ramp = t.nodes.new("OctaneRange")
            edge_ramp.inputs["Interpolation"].default_value = "Smoothstep"
            edge_ramp.inputs["Input minimum"].default_value = 0.45
            edge_ramp.inputs["Input maximum"].default_value = 0.55
            edge_ramp.inputs["Output minimum"].default_value = 0.0
            edge_ramp.inputs["Output maximum"].default_value = 1.0
            edge_ramp.inputs["Clamp"].default_value = True
            t.links.new(ch.outputs[0], edge_ramp.inputs["Value"])

            mix = t.nodes.new("OctaneMixTexture")
            t.links.new(edge_ramp.outputs[0], mix.inputs["Amount"])
            t.links.new(cur_col, mix.inputs["First texture"])
            t.links.new(colour_nodes[ink].outputs[0], mix.inputs["Second texture"])
            cur_col = mix.outputs[0]
        base_col_out = cur_col

    surf.inputs["Base weight"].default_value = 1.0
    t.links.new(base_col_out, surf.inputs["Base color"])
    surf.inputs["Specular weight"].default_value = 1.0
    surf.inputs["Specular IOR"].default_value = float(plastic["index_of_refraction"])
    surf.inputs["Dielectric priority"].default_value = 10

    # Subsurface sockets are wired from the manifest so users can enable them; weight stays 0.0
    # until Octane's random-walk scatter is calibrated against the palette.
    t.links.new(base_col_out, surf.inputs["Subsurface color"])
    t.links.new(base_col_out, surf.inputs["Subsurface radius"])
    surf.inputs["Subsurface scale"].default_value = float(plastic["subsurface_radius_mm"]) / 1000.0
    surf.inputs["Subsurface weight"].default_value = 0.0

    # Camera-adaptive roughness (folds lost grain slopes into top/wall roughness + UV-print override).
    printed_vec = tuple(float(p) for p in printed)
    rgh_osl = make_osl(t, "OctaneOSLTexture", "fusio_roughness.osl", OSL_ROUGHNESS)
    wire_grain_controls(t, rgh_osl, cov.outputs[0], controls, plastic, grain, printed_vec)
    for sock, key in (
        ("top_roughness", "top_roughness"),
        ("wall_roughness", "wall_roughness"),
        ("uv_roughness", "uv_roughness"),
    ):
        t.links.new(controls[key].outputs[0], get_osl_input(rgh_osl, sock))
    t.links.new(rgh_osl.outputs[0], surf.inputs["Specular roughness"])

    # 3-scale packed Voronoi dome grain + UV-print height / doubleshot seam normal via smooth
    # offset atlas lookups (avoiding non-differentiable external-pin Dx/Dy and hash noise).
    grain_osl = make_osl(t, "OctaneOSLTexture", "fusio_grain_normal.osl", OSL_GRAIN_NORMAL)
    wire_grain_controls(t, grain_osl, cov.outputs[0], controls, plastic, grain, printed_vec)
    set_osl_input(grain_osl, "texture_fill", float(uv_print["texture_fill"]))
    uv_height_um = float(uv_print["height_um"])
    seam_depth_um = float(doubleshot["seam_depth_um"])
    set_osl_input(grain_osl, "uv_height_um", uv_height_um)
    set_osl_input(grain_osl, "seam_depth_um", seam_depth_um)
    set_osl_input(grain_osl, "seam_width", float(doubleshot["seam_coverage_width"]))

    step_um = max(20.0, 250.0 / float(atlas["px_per_mm"]))
    set_osl_input(grain_osl, "ink_step_um", step_um)
    # Only where there is an edge to see, as every lookup takes memory and time.
    has_film, has_groove = any(printed) and uv_height_um > 0.0, not all(printed) and seam_depth_um > 0.0
    if has_film or has_groove:
        for sock, suffix, offset in (
            ("cov_0", "Atlas_relief_0", (0.0, 0.0, 0.0)),
            ("cov_du", "Atlas_relief_u", (step_um, 0.0, 0.0)),
            ("cov_dv", "Atlas_relief_v", (0.0, step_um, 0.0)),
        ):
            img = atlas_lookup(t, suffix, atlas_image, uvs, ink_edge, atlas, blur=False, offset_um=offset)
            t.links.new(img.outputs[0], get_osl_input(grain_osl, sock))
    t.links.new(grain_osl.outputs[0], surf.inputs["Normal"])

    # The sheen: a metallic layer mirrors the scene, and an emission is the image of the light that is
    # for metallic plastic alone.
    if metallic_params is not None:
        sheen = metallic_params.metallic_abs["sheen"]
        share_osl = metallic_node(t, "fusio_sheen_share.osl", OSL_SHEEN_SHARE, metallic_params)
        tint_osl = metallic_node(t, "fusio_sheen_colour.osl", OSL_SHEEN_COLOUR, metallic_params)
        norm_osl = metallic_node(t, "fusio_sheen_normal.osl", OSL_SHEEN_NORMAL, metallic_params)
        t.links.new(grain_osl.outputs[0], get_osl_input(norm_osl, "grain"))

        # One lobe as wide as the two together. The emission has both.
        tight = sheen["tight_share"]
        between = sheen["roughness"] * (1.0 - tight) + sheen["tight_roughness"] * tight
        sheen_rgh = t.nodes.new("OctaneGreyscaleColor")
        sheen_rgh.a_value = float(between)
        layer = t.nodes.new("OctaneMetallicLayer")
        layer.name = "SheenLayer"
        t.links.new(tint_osl.outputs[0], layer.inputs["Specular "])
        t.links.new(sheen_rgh.outputs[0], layer.inputs["Roughness"])
        t.links.new(norm_osl.outputs[0], layer.inputs["Normal"])
        t.links.new(share_osl.outputs[0], layer.inputs["Layer opacity"])
        t.links.new(layer.outputs[0], surf.inputs["Material layer"])

        light = metallic_node(t, "fusio_sheen_light.osl", OSL_SHEEN_LIGHT, metallic_params)
        t.links.new(grain_osl.outputs[0], get_osl_input(light, "grain"))

        em = t.nodes.new("OctaneTextureEmission")
        em.name = "SheenEmission"
        t.links.new(light.outputs[0], em.inputs["Texture"])
        em.inputs["Power"].default_value = 1.0
        em.inputs["Surface brightness"].default_value = True
        em.inputs["Cast shadows"].default_value = False
        em.inputs["Visible on diffuse"].default_value = False
        em.inputs["Visible on specular"].default_value = False
        surf.inputs["Emission weight"].default_value = 1.0
        t.links.new(em.outputs[0], surf.inputs["Emission"])

    return mat


@dataclass
class BuildContext:
    manifest: dict
    meshes: dict
    atlas_image: object
    clear_mat: object
    material_cache: dict = field(default_factory=dict)

    def __post_init__(self):
        """The flow marks of all caps of each style, as its material has to know them all."""
        placed = [cap for placement in self.manifest["placements"] for cap in placement["caps"]]
        by_style = {}
        for cap in (*(self.manifest.get("kit_sheet") or {"caps": []})["caps"], *placed):
            by_style.setdefault(cap["style"], []).append(cap)
        self.marks = {style: flow_marks_by_seed(caps) for style, caps in by_style.items()}


def get_cap_material(cap, ctx):
    style = ctx.manifest["styles"][cap["style"]]
    inks = cap.get("inks") or style["inks"]
    key = (
        cap["style"],
        tuple(
            (ink, inks[ink]["colour"]["hex"], inks[ink]["colour"]["finish"], inks[ink]["process"])
            for ink in INKS
        ),
    )
    if key not in ctx.material_cache:
        label = cap["style"] if not cap.get("inks") else f"{cap['style']}_{len(ctx.material_cache)}"
        ctx.material_cache[key] = style_material(
            label, style["cap"], inks, ctx.manifest, ctx.atlas_image, ctx.marks.get(cap["style"], {})
        )
    return ctx.material_cache[key], style["cap"]["finish"] == "metallic"


def cap_seed_id(name):
    """Deterministic integer cap seed in `[0, SEED_MOD)` packed into `GrainUV` `(floor(u), floor(v))`."""
    return zlib.crc32(name.encode("utf-8")) % SEED_MOD


def remap_cap_uvs(base_mesh, cap):
    """Clone the cap mesh and bake three UV layers:
      - UV 1 (GrainUV, active): planar object-space tangent frame + per-cap seed in (floor(u), floor(v))
      - UV 2 (AtlasUV): maps cap rect -> atlas rect in legends.png
      - UV 3 (ClipUV):  maps cap rect -> [10, 11]^2 so meshes without Fusio UVs fall back cleanly.
    """
    mesh = base_mesh.copy()
    mesh.name = f"Mesh_{cap['name']}"
    n = len(mesh.loops)

    src_uv = mesh.uv_layers.active
    if src_uv is not None:
        raw = np.empty(n * 2, dtype=np.float32)
        src_uv.data.foreach_get("uv", raw)
        uv = raw.reshape(n, 2)
    else:
        uv = np.zeros((n, 2), dtype=np.float32)

    vert_idx = np.empty(n, dtype=np.int32)
    mesh.loops.foreach_get("vertex_index", vert_idx)
    co = np.empty(len(mesh.vertices) * 3, dtype=np.float32)
    mesh.vertices.foreach_get("co", co)
    co = co.reshape(-1, 3)[vert_idx]
    face_n = np.empty(len(mesh.polygons) * 3, dtype=np.float32)
    mesh.polygons.foreach_get("normal", face_n)
    face_n = face_n.reshape(-1, 3)
    loop_totals = np.empty(len(mesh.polygons), dtype=np.int32)
    mesh.polygons.foreach_get("loop_total", loop_totals)
    face_n = np.repeat(face_n, loop_totals, axis=0)
    axis = np.abs(face_n).argmax(axis=1)
    sign = np.sign(face_n[np.arange(n), axis])
    sign = np.where(sign == 0.0, 1.0, sign)
    x, y, z = co.T
    frame = np.where(
        (axis == 2)[:, None],
        np.c_[x * sign, y],
        np.where((axis == 1)[:, None], np.c_[-x * sign, z], np.c_[y * sign, z]),
    )
    seed_id = cap_seed_id(cap["name"])
    seed_u = float(seed_id % SEED_STRIDE)
    seed_v = float(seed_id // SEED_STRIDE)
    grain_uv = (frame + np.array([0.5 + seed_u, 0.5 + seed_v], dtype=np.float32)).astype(np.float32)

    atlas_uv = np.full((n, 2), -1.0, dtype=np.float32)
    clip_uv = np.full((n, 2), -1.0, dtype=np.float32)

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
        clip_uv[mask, 0] = tu + CLIP_UV_OFFSET
        clip_uv[mask, 1] = tv + CLIP_UV_OFFSET
        atlas_uv[mask, 0] = a0 + tu * (a2 - a0)
        atlas_uv[mask, 1] = a1 + tv * (a3 - a1)

    for layer in list(mesh.uv_layers):
        mesh.uv_layers.remove(layer)
    for layer_name, data in (("GrainUV", grain_uv), ("AtlasUV", atlas_uv), ("ClipUV", clip_uv)):
        uv_layer = mesh.uv_layers.new(name=layer_name)
        uv_layer.data.foreach_set("uv", data.ravel())
    mesh.uv_layers["GrainUV"].active = True
    mesh.uv_layers["GrainUV"].active_render = True
    return mesh


def clear_material(numbers):
    mat, t, out = new_material_tree("Clear")
    spec = t.nodes.new("OctaneSpecularMaterial")
    spec.inputs["Transmission"].default_value = tuple(linear(srgb(numbers["tint"])).tolist())
    spec.inputs["Roughness"].default_value = float(numbers["roughness"])
    spec.inputs["Index of refraction"].default_value = float(numbers["index_of_refraction"])
    spec.inputs["Fake shadows"].default_value = True
    t.links.new(spec.outputs[0], out.inputs["Surface"])
    return mat


def desk_material(colour):
    mat, t, out = new_material_tree("Desk")
    diff = t.nodes.new("OctaneDiffuseMaterial")
    diff.inputs["Diffuse"].default_value = tuple(colour["linear_rgb"])
    t.links.new(diff.outputs[0], out.inputs["Surface"])
    return mat


def backdrop_material(colour):
    return emissive_material(
        "Backdrop", colour["linear_rgb"], power=1.0, visible_on_diffuse=True, visible_on_specular=True
    )


def holdout_material():
    """Opaque to shadows, emits pure green to camera only (zero diffuse/specular bounce)."""
    return emissive_material(
        "Holdout", (0.0, 1.0, 0.0), power=pi, visible_on_diffuse=False, visible_on_specular=False
    )


def convert_case_materials(mesh):
    for idx, old in enumerate(mesh.materials):
        if old is None or not old.use_nodes:
            continue
        pbr = next(
            (n for n in old.node_tree.nodes if n.bl_idname == "ShaderNodeBsdfPrincipled"), None
        )
        if pbr is None:
            continue
        col = tuple(pbr.inputs["Base Color"].default_value[:3])
        metal = float(pbr.inputs["Metallic"].default_value)
        rough = float(pbr.inputs["Roughness"].default_value)
        mat, t, out = new_material_tree(f"Case_{old.name}")
        uni = t.nodes.new("OctaneUniversalMaterial")
        uni.inputs["Albedo"].default_value = col
        uni.inputs["Metallic"].default_value = metal
        uni.inputs["Roughness"].default_value = rough
        t.links.new(uni.outputs[0], out.inputs["Surface"])
        mesh.materials[idx] = mat


# ---------------------------------------------------------------------------------- scene build


def import_meshes(folder, manifest):
    meshes, cases = _import_meshes(folder, manifest)
    for case in cases.values():
        convert_case_materials(case)
    return meshes, cases


def add_cap(cap, ctx, collection):
    mesh = remap_cap_uvs(ctx.meshes[cap["mesh"]], cap)
    item = add_object(cap["name"], mesh, cap["matrix"], collection)
    cap_mat, cap_metallic = get_cap_material(cap, ctx)
    item["cap"], item["kit"] = cap["name"], cap.get("kit") or ""
    item["cap_metallic"] = float(cap_metallic)

    slots = ctx.manifest["meshes"][cap["mesh"]]["material_slots"]
    for place, slot in zip(item.material_slots, slots, strict=True):
        place.link = "OBJECT"
        place.material = cap_mat if slot == "keycap" else ctx.clear_mat
    return item


def set_rig(scale):
    for light in bpy.data.lights:
        rig_name = light.get("rig_sun")
        if rig_name not in RIG:
            continue
        _, elevation, share, _, _ = RIG[rig_name]
        em = light.node_tree.nodes["OctaneEmission"]
        em.inputs["Power"].default_value = scale * pi * share / sin(radians(elevation))


def add_sun(
    collection,
    name,
    azimuth,
    elevation,
    angle,
    mirrored,
    power=1.0,
    light_pass_id=SUN_LIGHT_PASS_ID,
    data_name=None,
    rig_sun=None,
):
    """Create a directional Octane sun bound to its own object transform."""
    light = bpy.data.lights.new(data_name or name, "SUN")
    if rig_sun is not None:
        light["rig_sun"] = rig_sun
    light.angle = radians(angle)
    light.octane.octane_directional_light_type = "Directional"
    light.use_nodes = True

    sun = bpy.data.objects.new(name, light)
    collection.objects.link(sun)
    sun.location = to_light(azimuth, elevation)
    sun.rotation_euler = sun.location.to_track_quat("Z", "Y").to_euler()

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
    em.inputs["Power"].default_value = power
    em.inputs["Surface brightness"].default_value = True
    em.inputs["Visible on diffuse"].default_value = True
    em.inputs["Visible on specular"].default_value = mirrored
    em.inputs["Light pass ID"].default_value = light_pass_id
    t.links.new(em.outputs[0], dl.inputs["Emission"])
    t.links.new(dl.outputs[0], out.inputs["Surface"])
    return sun


def add_suns(studio, light_pass_id=SUN_LIGHT_PASS_ID, prefix=""):
    """Create per-scene directional suns so each scene binds its own OctaneObjectData.object_ptr
    and light_pass_id without cross-scene references."""
    for name, (azimuth, elevation, _, angle, mirrored) in RIG.items():
        data_name = f"{prefix}_{name}" if prefix else name
        add_sun(
            studio,
            name,
            azimuth,
            elevation,
            angle,
            mirrored,
            power=1.0,
            light_pass_id=light_pass_id,
            data_name=data_name,
            rig_sun=name,
        )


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
    camera.data.octane.aperture = 0.0
    camera["name"], camera["size_px"] = name, entry["size_px"]
    return camera


def new_scene(name, manifest):
    scene = bpy.data.scenes.new(name)
    scene["slug"] = manifest["slug"]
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
    pt.inputs["Scatter depth"].default_value = 32
    pt.inputs["Ray epsilon"].default_value = 3e-6
    pt.inputs["GI clamp"].default_value = 8.0
    pt.inputs["Adaptive sampling"].default_value = True
    pt.inputs["Noise threshold"].default_value = 0.002
    pt.inputs["Min. adaptive samples"].default_value = 64
    pt.inputs["Alpha channel"].default_value = False
    kt.links.new(pt.outputs[0], kout.inputs[0])
    scene.octane.kernel_data_mode = "NODETREE"
    scene.octane.kernel_node_graph_property.node_tree = kt
    return scene


def kit_scene_name(camera_name):
    return f"Kit sheet: {camera_name}"


def add_kit_sheets(ctx):
    """One scene per kit-sheet camera, sharing kit collections so every scene opens in Blender
    with its own resolution, camera, and visible kits ready to render."""
    sheet = ctx.manifest["kit_sheet"]
    kits = {}
    for cap in sheet["caps"]:
        kit_name = cap["kit"]
        if kit_name not in kits:
            kits[kit_name] = new_collection(kit_name)
        add_cap(cap, ctx, kits[kit_name])

    backdrop_mat = backdrop_material(ctx.manifest["backdrop"])
    scenes = []
    for entry in sheet["cameras"]:
        scene = new_scene(kit_scene_name(entry["name"]), ctx.manifest)
        caps, studio = (new_collection(name, scene.collection) for name in ("Caps", "Studio"))
        for kit_name in entry["kits"]:
            if kit_name in kits:
                caps.children.link(kits[kit_name])
        add_suns(studio, light_pass_id=SUN_LIGHT_PASS_ID, prefix=scene.name)
        add_sheet("Backdrop", backdrop_mat, studio, block_suns=True)
        low, high = Vector(entry["lo_mm"]), Vector(entry["hi_mm"])
        above = Matrix.Translation((*(low + high) / 2, CAMERA_HEIGHT_MM))
        camera = add_camera(entry["name"], entry, above, studio)
        camera.data.type, camera.data.ortho_scale = "ORTHO", (high.x - low.x) / 1000
        for name in ("kits", "lo_mm", "hi_mm"):
            camera[name] = entry[name]
        look_through(scene, camera)
        scenes.append(scene)

    for collection in kits.values():
        if collection.users == 0:
            for item in list(collection.objects):
                bpy.data.objects.remove(item, do_unlink=True)
            bpy.data.collections.remove(collection)
    return scenes


def add_keyboard(placed, case, ctx):
    scene = new_scene(placed["name"], ctx.manifest)
    caps, studio = (new_collection(name, scene.collection) for name in ("Caps", "Studio"))
    for cap in placed["caps"]:
        add_cap(cap, ctx, caps)
    if case:
        add_object("Case", case, placed["case"]["matrix"], scene.collection)
    add_suns(studio, light_pass_id=SUN_LIGHT_PASS_ID, prefix=scene.name)
    add_sheet("Desk", desk_material(ctx.manifest["backdrop"]), studio, block_suns=False)
    cameras = []
    for name, entry in keyboard_cameras(placed).items():
        camera = add_camera(name, entry, entry["matrix"], studio)
        camera["placement"] = placed["name"]
        camera.data.lens, camera.data.sensor_width = entry["lens_mm"], entry["sensor_width_mm"]
        cameras.append(camera)
    look_through(scene, cameras[0])
    return scene


METALLIC_NODES = ("fusio_metallic_body.osl", "fusio_sheen_share.osl", "fusio_sheen_colour.osl")
METALLIC_NODES += ("fusio_sheen_normal.osl", "fusio_sheen_light.osl")


def set_flake_light(scenes, flake_light):
    """The light that is for metallic plastic alone. Without it that is as solid as any."""
    seen = set()
    for scene in scenes:
        for item in scene.objects:
            if "cap" not in item:
                continue
            for slot in item.material_slots:
                mat = slot.material
                if mat is None or mat in seen or not mat.use_nodes:
                    continue
                seen.add(mat)
                for name in METALLIC_NODES:
                    node = mat.node_tree.nodes.get(name)
                    if node is not None:
                        set_osl_input(node, "flake_light", float(flake_light))


def look_through(scene, camera, percentage=100):
    scene.camera = camera
    camera.data.octane.enable_denoising = True
    camera.data.octane.denoise_on_completion = True
    scene.render.resolution_x, scene.render.resolution_y = camera["size_px"]
    scene.render.resolution_percentage = percentage
    scene.update_tag()


def kernel_of(scene):
    return scene.octane.kernel_node_graph_property.node_tree.nodes["PathTracing"]


def save_shadow_rgba(scene, raw_path, out_path, depth):
    pixels = load_pixels(raw_path)
    height, width = pixels.shape[:2]

    rgb = linear(pixels[..., :3].astype(np.float64))
    r, g = rgb[..., 0], rgb[..., 1]
    cap_mask = np.clip(g - r, 0.0, 1.0)
    backdrop_r = r[cap_mask < 0.02]
    unshadowed_luminance = float(np.percentile(backdrop_r, 99.5)) if backdrop_r.size else 1.0
    unshadowed_luminance = max(unshadowed_luminance, 1e-4)
    alpha = np.clip((1.0 - cap_mask) - r / unshadowed_luminance, 0.0, 1.0)

    rgba = np.zeros((height, width, 4), dtype=np.float32)
    rgba[..., 3] = alpha.astype(np.float32)
    out_img = bpy.data.images.new("_shadow_out", width=width, height=height, alpha=True)
    settings = scene.render.image_settings
    prev_fmt, prev_mode, prev_depth = settings.file_format, settings.color_mode, settings.color_depth
    view = scene.view_settings
    prev_transform, prev_look = view.view_transform, view.look
    prev_exposure, prev_gamma = view.exposure, view.gamma
    try:
        out_img.colorspace_settings.name = "Non-Color"
        out_img.pixels.foreach_set(rgba.ravel())
        settings.file_format, settings.color_mode, settings.color_depth = "PNG", "RGBA", depth
        view.view_transform, view.look, view.exposure, view.gamma = "Raw", "None", 0.0, 1.0
        out_img.save_render(str(out_path), scene=scene)
    finally:
        settings.file_format, settings.color_mode, settings.color_depth = prev_fmt, prev_mode, prev_depth
        view.view_transform, view.look = prev_transform, prev_look
        view.exposure, view.gamma = prev_exposure, prev_gamma
        bpy.data.images.remove(out_img)


def render_still(scene, filepath, depth):
    check_octane_server()
    filepath = Path(filepath)
    image = scene.render.image_settings
    image.file_format = "PNG"
    image.color_depth = depth
    image.color_mode = "RGB"
    scene.render.filepath = str(filepath)
    try:
        bpy.ops.render.render(write_still=True, scene=scene.name)
    except RuntimeError as error:
        filepath.unlink(missing_ok=True)
        if _is_server_error(error):
            raise Failure("octane-server-down", str(error).strip()) from error
        raise Failure("render-failed", str(error)) from error


def render(scene, file, depth, samples, task):
    last = 0.0
    last_done = 0
    unresponsive_since = None

    def progress(stats, *_):
        nonlocal last, last_done, unresponsive_since
        now = time.monotonic()
        if "Octane Server is not responding" in stats:
            if unresponsive_since is None:
                unresponsive_since = now
            elif _CLI_MODE and now - unresponsive_since >= UNRESPONSIVE_TIMEOUT_S:
                _abort_server_down("OctaneServer stopped responding during render", Path(file))
        else:
            unresponsive_since = None
        sample = parse_sample_progress(stats)
        if not sample:
            return
        done, of = sample
        if done > 0 and (now - last > 1.0 or (done >= of and done != last_done)):
            last, last_done = now, done
            emit("progress", task=task, done=done, of=of)

    pt = kernel_of(scene)
    pt.inputs["Max. samples"].default_value = samples
    pt.inputs["Min. adaptive samples"].default_value = min(64, samples)
    is_shadow = bool(scene.get("shadow_pass"))
    for item in scene.objects:
        if item.get("block_suns"):
            setattr(item.octane, f"light_id_pass_{SUN_LIGHT_PASS_ID}", is_shadow)
    bpy.app.handlers.render_stats.append(progress)
    try:
        if is_shadow:
            with temporary_folder() as folder:
                raw = folder / "raw_shadow.png"
                render_still(scene, raw, "16")
                save_shadow_rgba(scene, raw, file, depth)
            return
        render_still(scene, file, depth)
    finally:
        bpy.app.handlers.render_stats.remove(progress)


# ---------------------------------------------------------------------------------- calibration


def who_sees(probes, kit_scenes):
    """(scene, camera, probes) tuples covering all visible probes with as few scenes as possible."""
    kits = {
        item["cap"]: item["kit"]
        for scene in kit_scenes
        for item in scene.objects
        if "cap" in item
    }
    candidates = [
        (scene, camera) for scene in kit_scenes for camera in cameras_of(scene) if "kits" in camera
    ]
    plan = []
    for scene, camera in sorted(candidates, key=lambda pair: -len(pair[1]["kits"])):
        seen = [
            probe
            for probe in probes
            if probe["cap"] in kits and kits[probe["cap"]] in list(camera["kits"])
        ]
        probes = [probe for probe in probes if probe not in seen]
        if seen:
            plan.append((scene, camera, seen))
    return plan


def calibrate(kit_scenes, plan):
    caps = {
        item["cap"]: item
        for scene in kit_scenes
        for item in scene.objects
        if "cap" in item
    }
    return run_calibration(
        caps,
        plan,
        RIG_SCALE,
        np.linspace(0.5, 2.0, 1501),
        set_rig,
        lambda value: set_flake_light(kit_scenes, value),
        lambda s, cam, seen: measure_probes(s, cam, seen, PROBE_SAMPLES, look_through, render),
    )


# ------------------------------------------------------------------------------------ commands


def keep_atlas(image, file):
    """Give the .blend file its own copy of the atlas, as the next export may change the other one.
    Saving makes the path relative to the .blend file."""
    tmp_file = file.parent / f".{file.name}.{os.getpid()}.tmp"
    try:
        shutil.copyfile(bpy.path.abspath(image.filepath), tmp_file)
        tmp_file.replace(file)
    except Exception:
        tmp_file.unlink(missing_ok=True)
        raise
    image.filepath = str(file)


def check_atlas():
    """Without its atlas a .blend file would render caps without legends, and no error. And it has to
    be in the folder of the .blend file that names it, also if it is a link: that file may come from
    somebody else."""
    for image in bpy.data.images:
        if not image.get("fusio_atlas") or image.packed_file is not None:
            continue
        blend = Path(bpy.path.abspath(image.library.filepath if image.library else bpy.data.filepath))
        file = Path(bpy.path.abspath(image.filepath, library=image.library))
        folder = blend.resolve().parent
        if not image.filepath or not file.resolve().is_relative_to(folder):
            message = f"{blend}: its legends, {image.filepath!r}, are not a file in its folder"
            raise Failure("path-outside-export", message)
        existing(file)


def build(folder, colour_check):
    started = time.monotonic()
    folder = folder.resolve()
    manifest = read_manifest(folder)
    check_octane_server()
    bpy.ops.wm.read_homefile(use_empty=True)
    staging = bpy.context.scene
    staging.render.engine = "octane"
    meshes, cases = import_meshes(folder, manifest)
    # Not packed: Octane's add-on hands over a packed picture as floats, once for every lookup, which
    # took 13 GB for a keyset of 215 caps. Of a file it only hands over the name.
    atlas_image = bpy.data.images.load(str(existing(folder / manifest["atlas"]["image"])))
    atlas_image.colorspace_settings.name = "Non-Color"
    atlas_image["fusio_atlas"] = True

    ctx = BuildContext(
        manifest=manifest,
        meshes=meshes,
        atlas_image=atlas_image,
        clear_mat=clear_material(manifest["materials"]["clear"]),
    )

    report = folder / COLOUR_REPORT_FILE
    report.unlink(missing_ok=True)
    kit_scenes = add_kit_sheets(ctx) if manifest.get("kit_sheet") else []
    keyboard_scenes = [
        add_keyboard(placed, cases.get(placed["name"]), ctx) for placed in manifest["placements"]
    ]
    scenes = kit_scenes + keyboard_scenes

    # Remove base un-remapped template meshes now that each cap has its own UV-remapped mesh.
    for mesh in meshes.values():
        if mesh.users == 0:
            bpy.data.meshes.remove(mesh)

    set_rig(RIG_SCALE)
    if colour_check and kit_scenes:
        plan = who_sees(manifest["kit_sheet"]["probes"], kit_scenes)
        if plan:
            write_colour_report(
                report, manifest["name"], *calibrate(kit_scenes, plan), label="Octane", emit_fn=emit
            )
        else:
            emit("warning", code="no-probes", message="no picture shows a colour to measure")

    # Restore each scene's native camera resolution and final sample budget after calibration.
    for scene in scenes:
        pt = kernel_of(scene)
        pt.inputs["Max. samples"].default_value = PRESETS["final"]["samples"]
        pt.inputs["Min. adaptive samples"].default_value = 64
        look_through(scene, cameras_of(scene)[0])
    bpy.context.window.scene = scenes[0]
    bpy.data.scenes.remove(staging)
    file = folder / f"{manifest['slug']}-octane.blend"
    keep_atlas(atlas_image, folder / f"{manifest['slug']}-octane-legends.png")
    save_blend_atomic(file)
    emit(
        "built",
        file=str(file),
        caps=sum("kit" in item for item in bpy.data.objects),
        meshes=len(manifest["meshes"]),
        cameras=[entry["name"] for entry in (manifest.get("kit_sheet") or {}).get("cameras", [])],
        placements=[placed["name"] for placed in manifest["placements"]],
        seconds=round(time.monotonic() - started, 1),
    )


def cast_shadows(scene, holdout=None):
    pt = kernel_of(scene)
    pt.inputs["Diffuse depth"].default_value = 1
    scene["shadow_pass"] = True
    backdrop = next(item for item in scene.objects if item.get("block_suns"))
    setattr(backdrop.octane, f"light_id_pass_{SUN_LIGHT_PASS_ID}", True)
    backdrop.data.materials.clear()
    backdrop.data.materials.append(desk_material({"linear_rgb": (0.5, 0.5, 0.5)}))
    holdout = holdout or holdout_material()
    for item in scene.objects:
        if "kit" in item:
            for slot in item.material_slots:
                slot.link = "OBJECT"
                slot.material = holdout


def render_pictures(blend, folder, cameras, placements, preset, samples):
    def prepare_shadows(scenes):
        holdout = holdout_material()
        for scene in scenes:
            cast_shadows(scene, holdout)

    hooks = RenderHooks(
        look_through=look_through,
        render=render,
        prepare_shadows=prepare_shadows,
        after_open=check_atlas,
        before_render=check_octane_server,
        emit=emit,
    )
    run_render_pictures(blend, folder, cameras, placements, preset, samples, hooks)


def main(arguments):
    global _CLI_MODE
    parser = build_cli_parser("fusio_octane.py", __doc__.split("\n")[0])
    options = parser.parse_args(arguments)
    _CLI_MODE = True
    emit("ready")
    try:
        if bpy.app.version < OLDEST_BLENDER:
            oldest = ".".join(map(str, OLDEST_BLENDER))
            message = f"this is Blender {bpy.app.version_string}, and {oldest} is needed"
            raise Failure("old-blender", message)
        if "octane" not in bpy.context.preferences.addons:
            raise Failure("missing-octane", "the OctaneRender Blender addon is not enabled")
        check_octane_server()
        if options.command == "build":
            build(options.export, not options.no_colour_check)
        else:
            chosen = (options.camera, options.placement, options.preset, options.samples)
            render_pictures(options.blend, options.output, *chosen)
    except Failure as failure:
        if failure.code == "octane-server-down":
            _abort_server_down(str(failure))
        emit("error", code=failure.code, message=str(failure))
        sys.exit(1)
    except Exception as error:
        emit("error", code="internal", message=repr(error))
        raise
    finally:
        _CLI_MODE = False


if __name__ == "__main__":
    main(sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else [])
