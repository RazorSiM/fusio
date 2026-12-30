# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 Fusio Contributors
"""Does this Blender + OctaneRender installation do what fusio_octane.py needs?

Run with OctaneServer active:

    blender -b --python-exit-code 1 -P backends/blender/check_octane.py

It makes a tiny export of its own, with two kit-sheet cameras (testing per-camera scenes with
shared kit collections), a bright metallic cap, and a keyboard, has fusio_octane.py build and
render that as it would a real one, and checks colours, separate colour-report file, final sample
counts, the atlas, its lookups and its place, a server that stops answering, backdrop reflections,
max cap seed precision, grain strength and fade, wall grain share, ink-edge softening, UV-print
texture fill and edge relief, doubleshot seam groove, weld lines, foreign-UV fallback, shadow
cleanup, reopening, appending, and linking. The last line it prints says `ok`, or in plain words
what is broken, and then the exit code is 1.
"""

import sys
import tempfile
import time
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import bpy
import check_common as cc
import fusio_common as common
import fusio_octane as octane
import numpy as np
from math import radians
from mathutils import Euler

EXTRA_FRAME = (30, 20)
BRIGHT_SILVER = "#F5F5F5"
BRIGHT_POS = (24, -14)

REQUIRED_INPUT_NODES = (
    "Cap colour",
    "Legend colour",
    "Sub colour",
    "Sub2 colour",
    "Top roughness",
    "Wall roughness",
    "UV print roughness",
    "Grain strength",
    "Dome sizes (um)",
    "Dome height",
    "Grain fade",
)


def make_octane_export(folder):
    extra_size = [2 * cc.PX * side for side in EXTRA_FRAME]
    extra_low = [cc.METALLIC[0] - EXTRA_FRAME[0] / 2, cc.METALLIC[1] - EXTRA_FRAME[1] / 2]
    extra_high = [cc.METALLIC[0] + EXTRA_FRAME[0] / 2, cc.METALLIC[1] + EXTRA_FRAME[1] / 2]
    extra_cam = {"name": "Extra", "kits": ["extra"], "lo_mm": extra_low, "hi_mm": extra_high}

    cc.make_export(
        folder,
        extra_cameras=lambda grain: [{**extra_cam, "size_px": extra_size, "grain_filter": grain}],
        metallic_kit="extra",
        extra_styles=lambda colour, style: {
            "bright_metal": style(
                colour(BRIGHT_SILVER, "metallic"),
                {"legend": cc.DARK, "sub": cc.DARK, "sub2": cc.DARK},
                "doubleshot",
            )
        },
        extra_caps=lambda cap: [
            {**cap("bright", "bright_metal", (*BRIGHT_POS, 0), kit="kit"), "mesh": "inside"}
        ],
        extra_probes=lambda probe: [
            {"cap": "bright", "point_mm": [BRIGHT_POS[0], BRIGHT_POS[1], cc.HEIGHT], "reference": BRIGHT_SILVER}
        ],
    )


def check_server_and_report(folder):
    from octane import OctaneBlender

    original = OctaneBlender.is_server_connected
    try:
        OctaneBlender.is_server_connected = lambda self, timeout=2000: (False, "")
        cc.expect_refusal("octane-server-down", "a missing OctaneServer", octane.check_octane_server)
    finally:
        OctaneBlender.is_server_connected = original

    report = folder / "clamped-report.txt"
    common.write_colour_report(
        report,
        "Clamp check",
        0.3,
        [("cap", "#0080FF", np.array([-0.25, 0.5, 1.35]), 0.1, None)],
        label="Octane",
        emit_fn=lambda *a, **k: None,
    )
    text = report.read_text(encoding="utf-8")
    cc.expect("#0080FF  #0080FF" in text, f"colour report did not clamp out-of-range RGB cleanly:\n{text}")
    report.unlink(missing_ok=True)


def check_scene_isolation_and_materials(blend, folder):
    bpy.ops.wm.open_mainfile(filepath=str(blend))
    both_name = octane.kit_scene_name("Both")
    extra_name = octane.kit_scene_name("Extra")
    both_scene = bpy.data.scenes[both_name]
    extra_scene = bpy.data.scenes[extra_name]

    # Verify per-camera kit-sheet scenes: independent resolutions, shared kit collection, no leaks.
    cc.expect(
        (both_scene.render.resolution_x, both_scene.render.resolution_y)
        == (2 * cc.PX * cc.FRAME[0], 2 * cc.PX * cc.FRAME[1]),
        f"{both_name} has wrong saved resolution",
    )
    cc.expect(
        (extra_scene.render.resolution_x, extra_scene.render.resolution_y)
        == (2 * cc.PX * EXTRA_FRAME[0], 2 * cc.PX * EXTRA_FRAME[1]),
        f"{extra_name} has wrong saved resolution",
    )
    cc.expect("one" in both_scene.objects and "two" in both_scene.objects, f"{both_name} missing expected caps")
    cc.expect("two" in extra_scene.objects and "one" not in extra_scene.objects, f"{extra_name} should only show kit 'extra'")
    cc.expect(
        both_scene.objects["two"] == extra_scene.objects["two"],
        "shared kit collection 'extra' duplicated cap object 'two' instead of sharing it",
    )

    # Verify kernel defaults (including restored final samples) and per-scene sun binding.
    seen_lights = set()
    for scene_name in (both_name, extra_name, "desk"):
        scene = bpy.data.scenes[scene_name]
        pt = octane.kernel_of(scene)
        cc.expect(
            int(pt.inputs["Max. samples"].default_value) == common.PRESETS["final"]["samples"],
            f"{scene_name} saved with {pt.inputs['Max. samples'].default_value} samples, "
            f"expected {common.PRESETS['final']['samples']}",
        )
        cc.expect(
            int(pt.inputs["Scatter depth"].default_value) == 32,
            f"{scene_name} kernel Scatter depth is {pt.inputs['Scatter depth'].default_value}, expected 32",
        )
        cc.expect(
            abs(float(pt.inputs["Ray epsilon"].default_value) - 3e-6) < 1e-9,
            f"{scene_name} kernel Ray epsilon is {pt.inputs['Ray epsilon'].default_value}, expected 3e-6",
        )
        suns = [obj for obj in scene.objects if obj.type == "LIGHT"]
        cc.expect(len(suns) == len(common.RIG), f"{scene_name} has {len(suns)} suns, expected {len(common.RIG)}")
        for sun in suns:
            cc.expect(sun.data not in seen_lights, f"sun light '{sun.data.name}' is shared across scenes")
            seen_lights.add(sun.data)
            nodes = sun.data.node_tree.nodes
            obj_data = next(n for n in nodes if n.bl_idname == "OctaneObjectData")
            cc.expect(
                obj_data.object_ptr == sun,
                f"sun '{sun.name}' in '{scene_name}' points object_ptr at {obj_data.object_ptr}",
            )
            em = nodes["OctaneEmission"]
            cc.expect(
                int(em.inputs["Light pass ID"].default_value) == octane.SUN_LIGHT_PASS_ID,
                f"sun '{sun.name}' in '{scene_name}' has wrong Light pass ID",
            )

    # Verify backdrop is visible on specular (matching Cycles) while holdout stays hidden.
    backdrop_mat = both_scene.objects["Backdrop"].data.materials[0]
    backdrop_em = next(
        n for n in backdrop_mat.node_tree.nodes if n.bl_idname == "OctaneTextureEmission"
    )
    cc.expect(
        bool(backdrop_em.inputs["Visible on specular"].default_value),
        "kit-sheet Backdrop should be visible on specular reflections",
    )
    holdout = octane.holdout_material()
    holdout_em = next(n for n in holdout.node_tree.nodes if n.bl_idname == "OctaneTextureEmission")
    cc.expect(
        not bool(holdout_em.inputs["Visible on specular"].default_value)
        and not bool(holdout_em.inputs["Visible on diffuse"].default_value),
        "Holdout material must stay hidden from diffuse and specular rays",
    )
    bpy.data.materials.remove(holdout)

    # Verify labelled inputs, smoothstep solid edge, and metallic layer on both dark & bright metals.
    for style_name in ("Style_solid", "Style_metallic", "Style_bright_metal"):
        nodes = bpy.data.materials[style_name].node_tree.nodes
        for label in REQUIRED_INPUT_NODES:
            cc.expect(label in nodes, f"{style_name} is missing labelled input '{label}'")
        for required in ("fusio_ink_projection.osl", "fusio_grain_normal.osl", "fusio_roughness.osl"):
            cc.expect(required in nodes, f"{style_name} is missing '{required}'")
    solid_ranges = [
        n for n in bpy.data.materials["Style_solid"].node_tree.nodes if n.bl_idname == "OctaneRange"
    ]
    cc.expect(
        solid_ranges and all(r.inputs["Interpolation"].default_value == "Smoothstep" for r in solid_ranges),
        "Style_solid edge ramps should use Smoothstep interpolation",
    )
    for style_name in ("Style_metallic", "Style_bright_metal"):
        metal_nodes = bpy.data.materials[style_name].node_tree.nodes
        for required in ("FlakeLayer", "fusio_metallic_body.osl", "fusio_flake_glint.osl"):
            cc.expect(required in metal_nodes, f"{style_name} is missing '{required}'")
        glint_light = octane.get_osl_input(metal_nodes["fusio_flake_glint.osl"], "flake_light").default_value
        cc.expect(
            abs(glint_light - common.FLAKE_LIGHT) < 1e-6,
            f"saved flake_light on {style_name} is {glint_light}, expected {common.FLAKE_LIGHT}",
        )

    seeds = {}
    for cap_name in ("one", "two"):
        mesh = both_scene.objects[cap_name].data
        cc.expect(
            [layer.name for layer in mesh.uv_layers] == ["GrainUV", "AtlasUV", "ClipUV"],
            f"cap '{cap_name}' does not have the 3 expected UV layers",
        )
        uv0 = mesh.uv_layers["GrainUV"].data[0].uv
        su, sv = int(np.floor(uv0[0])), int(np.floor(uv0[1]))
        cc.expect(
            0 <= su < octane.SEED_STRIDE and 0 <= sv < octane.SEED_STRIDE,
            f"cap '{cap_name}' seed ({su}, {sv}) exceeds [0, {octane.SEED_STRIDE})",
        )
        seeds[cap_name] = su + sv * octane.SEED_STRIDE
        cc.expect(
            0 <= seeds[cap_name] < octane.SEED_MOD,
            f"cap '{cap_name}' seed {seeds[cap_name]} exceeds [0, {octane.SEED_MOD})",
        )
    cc.expect(seeds["one"] != seeds["two"], f"caps 'one' and 'two' share seed {seeds['one']}")
    cc.expect(
        f"* {float(octane.SEED_STRIDE):.1f};" in octane._OSL_COMMON,
        "OSL cap_seed_id stride does not match SEED_STRIDE",
    )

    # Deleting Kit sheet suns must not affect keyboard lighting in 'desk'.
    for kit_scene in (both_scene, extra_scene):
        for sun in [obj for obj in kit_scene.objects if obj.type == "LIGHT"]:
            bpy.data.objects.remove(sun, do_unlink=True)
    desk = bpy.data.scenes["desk"]
    octane.look_through(desk, desk.objects["desk"], 50)
    out_file = folder / "desk_independent.png"
    octane.render(desk, out_file, "8", cc.SAMPLES, "desk independent suns")
    cc.Picture(out_file).expect_colour("desk cap after deleting Kit sheet suns", cc.ORANGE, 5, cc.BARE)


def _set_single_sun(scene, azimuth, elevation=12.0, power=6.0, spread=4.0, mirrored=True):
    for obj in [o for o in scene.objects if o.type == "LIGHT"]:
        bpy.data.objects.remove(obj, do_unlink=True)
    octane.add_sun(
        scene.collection,
        "TestSun",
        azimuth,
        elevation,
        spread,
        mirrored,
        power=power,
        light_pass_id=octane.SUN_LIGHT_PASS_ID,
    )


def _set_cap_seed(mesh, seed_id):
    """Rewrite the integer seed encoded in `GrainUV` `(floor(u), floor(v))` without altering the
    fractional object-space tangent frame."""
    layer = mesh.uv_layers["GrainUV"]
    raw = np.empty(len(layer.data) * 2, dtype=np.float32)
    layer.data.foreach_get("uv", raw)
    uv = raw.reshape(-1, 2)
    frac = uv - np.floor(uv)
    su = float(seed_id % octane.SEED_STRIDE)
    sv = float(seed_id // octane.SEED_STRIDE)
    shifted = (frac + np.array([su, sv], dtype=np.float32)).astype(np.float32)
    layer.data.foreach_set("uv", shifted.ravel())


def check_surface_features(blend, folder):
    """Verify grain strength, Grain fade toggle, wall_share, ink-edge softening, UV-print
    texture_fill and edge relief (including at the largest possible seed), doubleshot groove,
    and metallic weld lines."""
    bpy.ops.wm.open_mainfile(filepath=str(blend))
    scene = bpy.data.scenes[octane.kit_scene_name("Both")]
    cam = scene.objects["Both"]
    scene.camera = cam
    scene.render.resolution_percentage = 100

    # 1. Grain strength (close-up 50 um/px: domes visible vs flattened at Grain strength = 0).
    _set_single_sun(scene, azimuth=-90.0, elevation=15.0, power=6.0)
    cam.location = ((cc.SOLID[0] + cc.BARE[0]) / 1000.0, (cc.SOLID[1] + cc.BARE[1]) / 1000.0, 1.0)
    cam.rotation_euler = Euler((0.0, 0.0, 0.0))
    cam.data.ortho_scale = 0.0032
    scene.render.resolution_x = scene.render.resolution_y = 64
    close_file = folder / "grain_close.png"
    octane.render(scene, close_file, "8", 32, "grain close")
    close_std = float(common.load_pixels(close_file)[16:48, 16:48, 0].std())

    solid_nodes = bpy.data.materials["Style_solid"].node_tree.nodes
    solid_nodes["Grain strength"].a_value = (0.0, 0.0, 0.0, 0.0)
    flat_file = folder / "grain_zero.png"
    octane.render(scene, flat_file, "8", 32, "grain zero")
    flat_std = float(common.load_pixels(flat_file)[16:48, 16:48, 0].std())
    solid_nodes["Grain strength"].a_value = (1.0, 0.0, 0.0, 0.0)
    cc.expect(
        close_std > flat_std * 3.0 and close_std > 0.01,
        f"Grain strength = 0 did not flatten grain (close={close_std:.4f}, zero={flat_std:.4f})",
    )

    # 2. Grain fade toggle at a single fixed camera scale (100 um/px) with sub-pixel domes
    # (5, 10, 20 um): dark albedo keeps diffuse low so specular roughness jump (0.17 -> ~0.45)
    # and faded vs unfaded micro-domes do not clip.
    _set_single_sun(scene, azimuth=-90.0, elevation=60.0, power=2.0)
    cam.data.ortho_scale = 0.0064
    scene.render.resolution_x = scene.render.resolution_y = 64
    orig_domes = tuple(solid_nodes["Dome sizes (um)"].a_value)
    orig_cap_col = tuple(solid_nodes["Cap colour"].a_value)
    solid_nodes["Cap colour"].a_value = (0.02, 0.02, 0.02)
    solid_nodes["Dome sizes (um)"].a_value = (5.0, 10.0, 20.0, 0.0)
    solid_nodes["Grain fade"].a_value = (1.0, 0.0, 0.0, 0.0)
    fade_on_file = folder / "grain_fade_on.png"
    octane.render(scene, fade_on_file, "8", 32, "grain fade on")
    fade_on = common.load_pixels(fade_on_file)[16:48, 16:48, 0]

    solid_nodes["Grain fade"].a_value = (0.0, 0.0, 0.0, 0.0)
    fade_off_file = folder / "grain_fade_off.png"
    octane.render(scene, fade_off_file, "8", 32, "grain fade off")
    fade_off = common.load_pixels(fade_off_file)[16:48, 16:48, 0]

    solid_nodes["Cap colour"].a_value = orig_cap_col
    solid_nodes["Dome sizes (um)"].a_value = orig_domes
    solid_nodes["Grain fade"].a_value = (1.0, 0.0, 0.0, 0.0)
    fade_diff = max(abs(float(fade_on.mean() - fade_off.mean())), abs(float(fade_on.std() - fade_off.std())))
    cc.expect(
        fade_diff > 0.01,
        f"Grain fade toggle had no visible effect at fixed pixel scale "
        f"(on mean={fade_on.mean():.4f} std={fade_on.std():.4f}, "
        f"off mean={fade_off.mean():.4f} std={fade_off.std():.4f})",
    )

    # 3. wall_share: look horizontally at cap 'one' back wall (normal (0, +1, 0), n.z = 0, no window)
    # under grazing light from (-X, +Y) and verify fixture wall_share=0.5 produces grain vs 0.0.
    _set_single_sun(scene, azimuth=-75.0, elevation=15.0, power=6.0)
    cam.location = (cc.SOLID[0] / 1000.0, (cc.SOLID[1] + cc.SIDE / 2.0 + 500.0) / 1000.0, cc.HEIGHT / 2000.0)
    cam.rotation_euler = Euler((radians(90.0), 0.0, radians(180.0)))
    cam.data.ortho_scale = 0.0032
    scene.render.resolution_x = scene.render.resolution_y = 64
    solid_grain = solid_nodes["fusio_grain_normal.osl"]
    octane.set_osl_input(solid_grain, "wall_share", 0.0)
    wall_zero_file = folder / "wall_zero.png"
    octane.render(scene, wall_zero_file, "8", 32, "wall_share 0")
    wall_zero_std = float(common.load_pixels(wall_zero_file)[16:48, 16:48, 0].std())

    octane.set_osl_input(solid_grain, "wall_share", 0.5)
    wall_half_file = folder / "wall_half.png"
    octane.render(scene, wall_half_file, "8", 32, "wall_share 0.5")
    wall_half_std = float(common.load_pixels(wall_half_file)[16:48, 16:48, 0].std())
    cc.expect(
        wall_half_std > wall_zero_std * 1.5 and wall_half_std > 0.008,
        f"wall_share had no visible effect on vertical cap wall (zero={wall_zero_std:.4f}, half={wall_half_std:.4f})",
    )

    # Restore top-down camera orientation for top-surface checks.
    cam.rotation_euler = Euler((0.0, 0.0, 0.0))

    # 4. Ink-edge softening (blur_um / wobble_um): zoom into the vertical boundary of FIRST_INK
    # on cap 'one' (16 um/px) and verify fixture blur/wobble alters the edge vs sharp (0, 0).
    _set_single_sun(scene, azimuth=0.0, elevation=80.0, power=3.0, mirrored=False)
    solid_nodes["Grain strength"].a_value = (0.0, 0.0, 0.0, 0.0)
    # Left edge of FIRST_INK block in 64x64 atlas: col 8 -> u = 8/64 = 0.125 -> x = (0.125 - 0.5) * 18 = -6.75 mm.
    edge_x = cc.SOLID[0] + (8.0 / 64.0 - 0.5) * cc.SIDE
    edge_y = cc.SOLID[1] + cc.FIRST_INK[1]
    cam.location = (edge_x / 1000.0, edge_y / 1000.0, 1.0)
    cam.data.ortho_scale = 0.0010
    scene.render.resolution_x = scene.render.resolution_y = 64

    ink_proj = solid_nodes["fusio_ink_projection.osl"]
    orig_blur = float(octane.get_osl_input(ink_proj, "blur_half_um").default_value)
    orig_wobble = float(octane.get_osl_input(ink_proj, "wobble_um").default_value)
    soft_file = folder / "ink_soft.png"
    octane.render(scene, soft_file, "8", 128, "ink edge soft")
    soft_img = common.load_pixels(soft_file)[8:56, 8:56, 0]

    octane.set_osl_input(ink_proj, "blur_half_um", 0.0)
    octane.set_osl_input(ink_proj, "wobble_um", 0.0)
    sharp_file = folder / "ink_sharp.png"
    octane.render(scene, sharp_file, "8", 128, "ink edge sharp")
    sharp_img = common.load_pixels(sharp_file)[8:56, 8:56, 0]
    octane.set_osl_input(ink_proj, "blur_half_um", orig_blur)
    octane.set_osl_input(ink_proj, "wobble_um", orig_wobble)

    # Averaged along the edge, as single pixels differ more than this between two equal renders.
    edge_diff = float(np.abs(soft_img.mean(axis=0) - sharp_img.mean(axis=0)).max())
    cc.expect(
        edge_diff > 0.05,
        f"ink-edge blur/wobble did not soften the legend boundary (max diff {edge_diff:.4f})",
    )

    # The sharp edge lies where the atlas has half the ink, in the middle of the picture. Read as sRGB
    # colours, the atlas would put it some 65 um into the legend.
    profile = sharp_img.mean(axis=0)
    cap_side, ink_side = profile[:6].mean(), profile[-6:].mean()
    columns = int((np.abs(profile - cap_side) < np.abs(profile - ink_side)).sum())
    off_um = (columns - len(profile) / 2) * 1000.0 / 64.0
    cc.expect(
        abs(off_um) < 30.0,
        f"a legend's edge lies {off_um:.0f} um from where the atlas has it: its values are not read as they are",
    )

    # 5. UV-print texture_fill: on UV-printed FIRST_INK of cap 'two', texture_fill=1.0 flattens
    # grain inside the printed ink compared to texture_fill=0.0.
    _set_single_sun(scene, azimuth=-90.0, elevation=15.0, power=6.0)
    metal_nodes = bpy.data.materials["Style_metallic"].node_tree.nodes
    metal_grain = metal_nodes["fusio_grain_normal.osl"]
    for name in ("fusio_metallic_body.osl", "fusio_flake_share.osl", "fusio_flake_glint.osl"):
        octane.set_osl_input(metal_nodes[name], "reflectance", 0.0)
    metal_nodes["Cap colour"].a_value = (0.3, 0.3, 0.3)
    metal_nodes["Legend colour"].a_value = (0.3, 0.3, 0.3)
    metal_nodes["UV print roughness"].a_value = tuple(metal_nodes["Top roughness"].a_value)
    orig_uv_height = float(octane.get_osl_input(metal_grain, "uv_height_um").default_value)
    orig_fill = float(octane.get_osl_input(metal_grain, "texture_fill").default_value)
    octane.set_osl_input(metal_grain, "uv_height_um", 0.0)
    metal_nodes["Grain strength"].a_value = (1.0, 0.0, 0.0, 0.0)

    cam.location = ((cc.METALLIC[0] + cc.FIRST_INK[0]) / 1000.0, (cc.METALLIC[1] + cc.FIRST_INK[1]) / 1000.0, 1.0)
    cam.data.ortho_scale = 0.0024
    scene.render.resolution_x = scene.render.resolution_y = 64
    octane.set_osl_input(metal_grain, "texture_fill", 0.0)
    unfilled_file = folder / "fill_0.png"
    octane.render(scene, unfilled_file, "8", 32, "texture_fill 0")
    unfilled_std = float(common.load_pixels(unfilled_file)[16:48, 16:48, 0].std())

    octane.set_osl_input(metal_grain, "texture_fill", 1.0)
    filled_file = folder / "fill_1.png"
    octane.render(scene, filled_file, "8", 32, "texture_fill 1")
    filled_std = float(common.load_pixels(filled_file)[16:48, 16:48, 0].std())
    octane.set_osl_input(metal_grain, "texture_fill", orig_fill)
    octane.set_osl_input(metal_grain, "uv_height_um", orig_uv_height)
    cc.expect(
        unfilled_std > filled_std * 2.0 and unfilled_std > 0.01,
        f"UV-print texture_fill did not flatten grain on printed ink (unfilled={unfilled_std:.4f}, filled={filled_std:.4f})",
    )

    # 6. Edge relief at the fixture's actual values (uv_height_um=2, seam_depth_um=1) under grazing
    # light, with cap 'two' set to the largest possible seed to verify tangent precision.
    _set_single_sun(scene, azimuth=-90.0, elevation=10.0, power=6.0)
    max_seed = octane.SEED_MOD - 1
    _set_cap_seed(scene.objects["two"].data, max_seed)
    for style_name, pos, param_name, height_val in (
        ("Style_metallic", cc.METALLIC, "uv_height_um", float(cc.MATERIALS["uv_print"]["height_um"])),
        ("Style_solid", cc.SOLID, "seam_depth_um", float(cc.MATERIALS["doubleshot"]["seam_depth_um"])),
    ):
        nodes = bpy.data.materials[style_name].node_tree.nodes
        nodes["Grain strength"].a_value = (0.0, 0.0, 0.0, 0.0)
        nodes["Cap colour"].a_value = (0.3, 0.3, 0.3)
        nodes["Legend colour"].a_value = (0.3, 0.3, 0.3)
        grain_node = nodes["fusio_grain_normal.osl"]
        # Zoom onto the vertical left edge of FIRST_INK (31 um/px) so the narrow doubleshot
        # groove's two opposing slopes resolve on separate pixels instead of cancelling out.
        edge_x = pos[0] + (8.0 / 64.0 - 0.5) * cc.SIDE
        cam.location = (edge_x / 1000.0, (pos[1] + cc.FIRST_INK[1]) / 1000.0, 1.0)
        cam.data.ortho_scale = 0.0020
        scene.render.resolution_x = scene.render.resolution_y = 64

        octane.set_osl_input(grain_node, param_name, 0.0)
        no_edge_file = folder / f"{style_name}_no_edge.png"
        octane.render(scene, no_edge_file, "16", 32, f"{style_name} flat")
        no_edge = common.load_pixels(no_edge_file)[16:48, :, 0].mean(axis=0)

        octane.set_osl_input(grain_node, param_name, height_val)
        with_edge_file = folder / f"{style_name}_with_edge.png"
        octane.render(scene, with_edge_file, "16", 32, f"{style_name} edge")
        with_edge = common.load_pixels(with_edge_file)[16:48, :, 0].mean(axis=0)

        max_diff = float(np.abs(with_edge - no_edge).max())
        cc.expect(
            max_diff > 0.01,
            f"{style_name} ({param_name}={height_val} um) showed no visible edge relief under grazing light (max diff {max_diff:.4f})",
        )

    # 7. Metallic weld lines: compare weld_darkening=0 vs 0.8 on bare metallic cap 'two'.
    _set_single_sun(scene, azimuth=0.0, elevation=80.0, power=3.0, mirrored=False)
    metal_body = metal_nodes["fusio_metallic_body.osl"]
    metal_nodes["Grain strength"].a_value = (0.0, 0.0, 0.0, 0.0)
    octane.set_osl_input(metal_grain, "uv_height_um", 0.0)
    octane.set_osl_input(metal_body, "weld_cell_um", 4000.0)
    octane.set_osl_input(metal_body, "weld_width_um", 400.0)
    cam.location = ((cc.METALLIC[0] + cc.BARE[0]) / 1000.0, (cc.METALLIC[1] + cc.BARE[1]) / 1000.0, 1.0)
    cam.data.ortho_scale = 0.008
    scene.render.resolution_x = scene.render.resolution_y = 64

    octane.set_osl_input(metal_body, "weld_darkening", 0.0)
    no_weld_file = folder / "weld_0.png"
    octane.render(scene, no_weld_file, "8", 16, "weld off")
    no_weld = common.load_pixels(no_weld_file)[8:56, 8:56, 0]

    octane.set_osl_input(metal_body, "weld_darkening", 0.8)
    best_weld_diff = 0.0
    for trial_seed in range(8):
        _set_cap_seed(scene.objects["two"].data, trial_seed)
        weld_file = folder / f"weld_{trial_seed}.png"
        octane.render(scene, weld_file, "8", 16, f"weld seed {trial_seed}")
        with_weld = common.load_pixels(weld_file)[8:56, 8:56, 0]
        best_weld_diff = max(best_weld_diff, float(np.max(no_weld - with_weld)))
        if best_weld_diff > 0.02:
            break
    cc.expect(
        best_weld_diff > 0.02,
        f"metallic weld lines did not darken cap 'two' across 8 seeds (max drop {best_weld_diff:.4f})",
    )


def check_append_and_link(blend, folder):
    """Verify appending and linking kit collections from <slug>-octane.blend into a fresh file."""
    for mode, do_link in (("append", False), ("link", True)):
        bpy.ops.wm.read_homefile(use_empty=True)
        staging = bpy.context.scene
        scene = octane.new_scene(f"Fresh_{mode}", {"slug": f"fresh_{mode}"})
        bpy.context.window.scene = scene
        bpy.data.scenes.remove(staging)

        with bpy.data.libraries.load(str(blend), link=do_link) as (data_from, data_to):
            cc.expect("kit" in data_from.collections, f"collection 'kit' missing from {blend}")
            data_to.collections = ["kit"]
        kit_col = data_to.collections[0]
        scene.collection.children.link(kit_col)

        studio = common.new_collection("Studio", scene.collection)
        octane.add_suns(studio, light_pass_id=octane.SUN_LIGHT_PASS_ID, prefix=mode)
        octane.set_rig(octane.RIG_SCALE)
        cam_data = bpy.data.cameras.new(f"Cam_{mode}")
        cam_data.type = "ORTHO"
        cam_data.ortho_scale = cc.FRAME[0] / 1000.0
        cam_data.clip_start, cam_data.clip_end = 0.01, common.SHEET_SIZE
        cam_data.octane.neutral_response = True
        cam_data.octane.aperture = 0.0
        cam = bpy.data.objects.new(f"Cam_{mode}", cam_data)
        cam.location = (0.0, 0.0, common.CAMERA_HEIGHT_MM / 1000.0)
        studio.objects.link(cam)
        scene.camera = cam
        scene.render.resolution_x = cc.PX * cc.FRAME[0]
        scene.render.resolution_y = cc.PX * cc.FRAME[1]
        scene.render.resolution_percentage = 100

        out_file = folder / f"{mode}_roundtrip.png"
        octane.render(scene, out_file, "8", cc.SAMPLES, f"{mode} roundtrip")
        pic = cc.Picture(out_file)
        pic.expect_colour(f"{mode}ed cap top", cc.ORANGE, 8, cc.SOLID, cc.BARE)
        pic.expect_colour(f"{mode}ed legend", cc.DARK, 8, cc.SOLID, cc.FIRST_INK)


def check_uvless_fallback(blend, folder):
    """Verify both a UV-less mesh and a foreign [0, 1]^2 UV mesh fall back to plain plastic
    (sampling where the test atlas has ink so missing ClipUV clipping would fail)."""
    bpy.ops.wm.open_mainfile(filepath=str(blend))
    scene = bpy.data.scenes[octane.kit_scene_name("Both")]
    half = 4.0 / 1000.0
    h = cc.HEIGHT / 1000.0
    verts = [
        (-half, -half, 0), (half, -half, 0), (half, half, 0), (-half, half, 0),
        (-half, -half, h), (half, -half, h), (half, half, h), (-half, half, h),
    ]
    faces = [(0, 3, 2, 1), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)]

    for name, pos, with_foreign_uvs in (
        ("UVLessCap", (-6.0, 14.0), False),
        ("ForeignUVCap", (6.0, 14.0), True),
    ):
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata(verts, [], faces)
        if with_foreign_uvs:
            uv_layer = mesh.uv_layers.new(name="UVMap")
            top_uvs = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
            for poly in mesh.polygons:
                for i, loop_idx in enumerate(poly.loop_indices):
                    uv_layer.data[loop_idx].uv = top_uvs[i] if poly.index == 1 else (0.0, 0.0)
        mesh.materials.append(bpy.data.materials["Style_solid"])
        obj = bpy.data.objects.new(name, mesh)
        obj.location = (pos[0] / 1000.0, pos[1] / 1000.0, 0.0)
        scene.collection.objects.link(obj)

    octane.look_through(scene, scene.objects["Both"], 50)
    out_file = folder / "uvless.png"
    octane.render(scene, out_file, "8", cc.SAMPLES, "uvless fallback")
    pic = cc.Picture(out_file)
    # (-2, 2) on the 8x8 mm top corresponds to u=0.25, v=0.75, where legends.png has DARK ink.
    pic.expect_colour("a UV-less mesh with a legend material", cc.ORANGE, 5, (-6, 14), (-2, 2))
    pic.expect_colour("a foreign [0,1]^2 UV mesh at an inked atlas region", cc.ORANGE, 5, (6, 14), (-2, 2))


def check_atlas(blend, folder):
    """Verify what keeps Octane's memory low: the atlas stays a file, and only a style with an edge to
    show looks it up more than once. Without that file there is an error, and no blank caps."""
    bpy.ops.wm.open_mainfile(filepath=str(blend))
    image = next(image for image in bpy.data.images if image.get("fusio_atlas"))
    picture = folder / "check-octane-legends.png"
    cc.expect(image.packed_file is None, "the atlas is packed, which takes Octane gigabytes of memory")
    cc.expect(image.filepath == f"//{picture.name}", f"the .blend file looks for its atlas in {image.filepath}")
    cc.expect(
        picture.read_bytes() == (folder / "legends.png").read_bytes(),
        "the atlas beside the .blend file is not that of the export",
    )

    manifest = common.read_manifest(folder)
    manifest["materials"]["doubleshot"]["seam_depth_um"] = 0.0
    for style_name, wanted in (("solid", 1), ("metallic", 4)):
        style = manifest["styles"][style_name]
        material = octane.style_material(f"Lookups {style_name}", style["cap"], style["inks"], manifest, image)
        found = sum(node.bl_idname == "OctaneRGBImage" for node in material.node_tree.nodes)
        cc.expect(found == wanted, f"without a groove, '{style_name}' looks the atlas up {found} times, not {wanted}")

    away = picture.rename(folder / "away.png")
    try:
        cc.expect_refusal(
            "missing-file",
            "a .blend file without its atlas",
            lambda: octane.render_pictures(blend, folder / "pictures", [], [], "preview", 1),
        )
    finally:
        away.rename(picture)
    check_atlas_paths(blend, folder)


def check_atlas_paths(blend, folder):
    """Verify that a .blend file, which may come from somebody else, only gets its atlas from its own
    folder. The same goes for one that it links."""
    edited, linking = folder / "edited.blend", folder / "linking.blend"

    def refused(code, what, file):
        pictures = folder / "pictures"
        cc.expect_refusal(code, what, octane.render_pictures, file, pictures, [], [], "preview", 1)

    def link(library, file):
        bpy.ops.wm.read_homefile(use_empty=True)
        with bpy.data.libraries.load(str(library), link=True) as (_, wanted):
            wanted.collections = ["kit"]
        bpy.context.scene.collection.children.link(wanted.collections[0])
        bpy.ops.wm.save_as_mainfile(filepath=str(file))

    with common.temporary_folder() as elsewhere:
        outside, inside = elsewhere / "outside.png", folder / "link.png"
        outside.write_bytes((folder / "legends.png").read_bytes())
        inside.symlink_to(outside)
        paths = (f"//../{elsewhere.name}/{outside.name}", str(outside), f"//{inside.name}", "")
        for path in paths:
            bpy.ops.wm.open_mainfile(filepath=str(blend))
            next(i for i in bpy.data.images if i.get("fusio_atlas")).filepath = path
            bpy.ops.wm.save_as_mainfile(filepath=str(edited))
            refused("path-outside-export", f"a .blend file with its atlas in '{path}'", edited)
            if path == str(outside):
                link(edited, linking)
                refused("path-outside-export", "one that links such a file", linking)
        link(blend, elsewhere / "own.blend")
        bpy.ops.wm.open_mainfile(filepath=str(elsewhere / "own.blend"))
        octane.check_atlas()  # a scene somewhere else may link a keyset, with the atlas beside that


class _Ended(BaseException):
    """Instead of the end of Blender."""


def check_sudden_end(blend, folder):
    """Verify what a render leaves when OctaneServer stops answering: an error, and no files."""
    from octane import OctaneBlender

    server, still, leave = OctaneBlender.is_server_connected, octane.render_still, octane.os._exit
    patience, emit = octane.UNRESPONSIVE_TIMEOUT_S, octane.emit
    events, left, codes = [], [], []

    def silent(_scene, file, _depth):
        Path(file).write_bytes(b"half a picture")
        for _ in range(2):
            bpy.app.handlers.render_stats[-1]("Octane Server is not responding")

    def ended(code):
        codes.append(code)
        left.extend(path for path in watched if path.exists())
        raise _Ended

    try:
        for connected in (True, False):
            OctaneBlender.is_server_connected = lambda self, timeout=2000: (connected, "")
            found = octane._is_server_error(RuntimeError("out of memory"))
            cc.expect(found != connected, f"with connected={connected}, any error is blamed on the server: {found}")
        OctaneBlender.is_server_connected = lambda self, timeout=2000: (True, "")
        lost = RuntimeError("Cannot connect to Octane Server: localhost:50051")
        cc.expect(octane._is_server_error(lost), "a lost connection is not taken for one")

        octane.render_still, octane.os._exit, octane.UNRESPONSIVE_TIMEOUT_S = silent, ended, 0.0
        octane.emit = lambda event, **fields: events.append({"event": event, **fields})
        bpy.ops.wm.open_mainfile(filepath=str(blend))
        scene = bpy.data.scenes[octane.kit_scene_name("Both")]
        octane._CLI_MODE = True
        for shadow in (False, True):
            scene["shadow_pass"] = shadow
            with common.temporary_folder() as probes:
                picture = probes / "probes.png"
                watched = [picture, probes, *common._temporary_folders]
                try:
                    octane.render(scene, picture, "8", 1, "sudden end")
                except _Ended:
                    pass
                else:
                    raise cc.Broken("a server that does not answer is waited for without an end")
    finally:
        OctaneBlender.is_server_connected = server
        octane.render_still, octane.os._exit, octane.UNRESPONSIVE_TIMEOUT_S = still, leave, patience
        octane.emit, octane._CLI_MODE = emit, False
    cc.expect(codes == [1, 1], f"Blender ends with the exit codes {codes}, not with 1")
    cc.expect(not left, f"a sudden end leaves {left}")
    cc.expect(
        [event.get("code") for event in events] == ["octane-server-down"] * 2,
        f"a server that does not answer is reported as {events}",
    )


def check_shadow_cleanup(blend, folder):
    bpy.ops.wm.open_mainfile(filepath=str(blend))
    ctx_scene = bpy.context.scene
    target_scene = bpy.data.scenes["desk"]
    cc.expect(ctx_scene != target_scene, "expected distinct context and target scenes")

    ctx_scene.view_settings.view_transform = "Standard"
    ctx_scene.render.image_settings.color_mode = "RGB"
    target_scene.render.image_settings.color_mode = "RGB"
    target_scene.render.image_settings.color_depth = "16"

    raw_file = folder / "raw_shadow_test.png"
    raw_pixels = np.full((8, 8, 3), 128, dtype=np.uint8)
    raw_file.write_bytes(cc.png(raw_pixels))

    out_file = folder / "shadow_cleanup_ok.png"
    octane.save_shadow_rgba(target_scene, raw_file, out_file, "8")
    cc.expect(out_file.is_file(), "save_shadow_rgba did not write output file")
    cc.expect(target_scene.render.image_settings.color_mode == "RGB", "target color_mode was not restored")
    cc.expect(target_scene.render.image_settings.color_depth == "16", "target color_depth was not restored")
    cc.expect(ctx_scene.view_settings.view_transform == "Standard", "context scene view_settings was mutated")
    cc.expect("_shadow_out" not in bpy.data.images, "_shadow_out image leaked after save_shadow_rgba")

    bad_out = raw_file / "shadow_fail.png"
    failed = False
    try:
        octane.save_shadow_rgba(target_scene, raw_file, bad_out, "8")
    except Exception:
        failed = True
    cc.expect(failed, "save_shadow_rgba unexpectedly succeeded for a nonexistent directory")
    cc.expect(target_scene.render.image_settings.color_mode == "RGB", "target color_mode leaked on error")
    cc.expect(target_scene.render.image_settings.color_depth == "16", "target color_depth leaked on error")
    cc.expect("_shadow_out" not in bpy.data.images, "_shadow_out image leaked on error")


def check(folder):
    events = []
    octane.emit = lambda event, **fields: events.append({"event": event, **fields})
    results, calibrate = [], octane.calibrate

    def noting(kit_scenes, plan):
        scale, found = calibrate(kit_scenes, plan)
        results.extend(found)
        return scale, found

    octane.calibrate = noting
    make_octane_export(folder)
    with cc.step("ignoring planted Python modules and bytecode beside the script"):
        cc.check_planted_imports_ignored(Path(octane.__file__))
    with cc.step("refusing an export that leads out of its folder"):
        cc.check_manifests(folder, lambda f: octane.build(f, False))
        cc.check_mesh_files(folder, lambda f: octane.build(f, False))
    with cc.step("checking OctaneServer liveness and colour report clamping"):
        check_server_and_report(folder)
    cycles_report = folder / "colour-report.txt"
    cycles_report.write_text("cycles sentinel\n", encoding="utf-8")
    with cc.step("building a .blend file from an export"):
        octane.build(folder, colour_check=True)
    leftover_tmp = [p.name for p in folder.iterdir() if p.name.endswith(".tmp")]
    cc.expect(not leftover_tmp, f"atomic save left temporary files behind: {leftover_tmp}")
    cc.expect(
        (folder / octane.COLOUR_REPORT_FILE).is_file(),
        f"Octane build did not write {octane.COLOUR_REPORT_FILE}",
    )
    cc.expect(
        cycles_report.read_text(encoding="utf-8") == "cycles sentinel\n",
        "Octane build overwrote Cycles' colour-report.txt",
    )
    cc.check_calibration_and_glints(events, results)

    blend = folder / "check-octane.blend"
    with cc.step("verifying per-camera scenes, suns, materials, samples, and per-cap seeds"):
        check_scene_isolation_and_materials(blend, folder)
    with cc.step("verifying grain fade, wall_share, ink edge, texture_fill, relief, and weld lines"):
        check_surface_features(blend, folder)
    with cc.step("verifying the atlas beside the .blend file and how often it is looked up"):
        check_atlas(blend, folder)
    with cc.step("verifying what a render leaves when OctaneServer stops answering"):
        check_sudden_end(blend, folder)
    with cc.step("verifying append and link round-trips into fresh scenes"):
        check_append_and_link(blend, folder)
    with cc.step("verifying plain-plastic fallback on UV-less and foreign-UV meshes"):
        check_uvless_fallback(blend, folder)
    with cc.step("verifying save_shadow_rgba target scene and cleanup"):
        check_shadow_cleanup(blend, folder)
    with cc.step("refusing a .blend file that leads out of its folder"):
        both_scene = octane.kit_scene_name("Both")
        cc.check_blend_names(
            blend,
            folder,
            ((both_scene, None), (both_scene, "Both"), ("desk", "desk"), ("pair", "pair_aside")),
            lambda b, p: octane.render_pictures(b, p, [], [], "preview", 1),
        )
    with cc.step("rendering pictures"):
        octane.render_pictures(blend, folder, [], [], "preview", cc.SAMPLES)
    progress_events = [event for event in events if event["event"] == "progress"]
    cc.expect(
        progress_events
        and all(e.get("task") and 0 < e["done"] <= e["of"] for e in progress_events),
        f"render() did not emit valid progress events: {progress_events}",
    )
    with cc.step("reading pictures"):
        sheet, shadow, keyboard = (
            cc.Picture(folder / f"check_{name}_preview.png")
            for name in ("Both", "Both_shadow", "layout_desk")
        )
        extra_sheet = cc.Picture(folder / "check_Extra_preview.png", frame=EXTRA_FRAME)
        extra_shadow = cc.Picture(folder / "check_Extra_shadow_preview.png", frame=EXTRA_FRAME)
    cc.check_standard_pictures(sheet, shadow, keyboard, backdrop_tolerance=1.0)
    cc.check_keyboard_cameras(folder)
    sheet.expect_colour("a bright metallic cap", BRIGHT_SILVER, 5, BRIGHT_POS)
    extra_sheet.expect_colour("printed legend on Extra kit-sheet scene", cc.LIGHT, 5, cc.FIRST_INK)
    cc.expect(extra_shadow.at((0, 0))[3] < 0.05, "Extra shadow pass shows cap")

    with cc.step("lighting the caps alone"):
        bpy.ops.wm.open_mainfile(filepath=str(blend))
        scene = bpy.data.scenes[octane.kit_scene_name("Both")]
        cc.check_light_linking(scene, octane.desk_material({"linear_rgb": (1, 1, 1)}), octane.render, folder)


def main():
    started = time.monotonic()
    try:
        with tempfile.TemporaryDirectory() as folder:
            check(Path(folder).resolve())
    except cc.Broken as broken:
        print(f"broken in Blender {bpy.app.version_string} (Octane): {broken}", flush=True)
        sys.exit(1)
    seconds = time.monotonic() - started
    print(f"ok: Blender {bpy.app.version_string} + Octane does what is needed ({seconds:.1f} s)", flush=True)


if __name__ == "__main__":
    main()
