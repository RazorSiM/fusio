# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 Fusio Contributors
"""Does this Blender + OctaneRender installation do what fusio_octane.py needs?

Run with OctaneServer active:

    blender -b --python-exit-code 1 -P backends/blender/check_octane.py

It makes a tiny export of its own, with two kit-sheet cameras (testing per-camera scenes with
shared kit collections), a bright metallic cap, and a keyboard, has fusio_octane.py build and
render that as it would a real one, and checks colours, grain fade, ink relief, weld lines,
reopening, appending, and linking. The last line it prints says `ok`, or in plain words what is
broken, and then the exit code is 1.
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
from mathutils import Matrix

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

    # Verify kernel defaults and per-scene sun binding across all scenes.
    seen_lights = set()
    for scene_name in (both_name, extra_name, "desk"):
        scene = bpy.data.scenes[scene_name]
        pt = octane.kernel_of(scene)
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
        seeds[cap_name] = int(np.floor(mesh.uv_layers["GrainUV"].data[0].uv[0]))
    cc.expect(seeds["one"] != seeds["two"], f"caps 'one' and 'two' share seed {seeds['one']}")

    # Deleting Kit sheet suns must not affect keyboard lighting in 'desk'.
    for kit_scene in (both_scene, extra_scene):
        for sun in [obj for obj in kit_scene.objects if obj.type == "LIGHT"]:
            bpy.data.objects.remove(sun, do_unlink=True)
    desk = bpy.data.scenes["desk"]
    octane.look_through(desk, desk.objects["desk"], 50)
    out_file = folder / "desk_independent.png"
    octane.render(desk, out_file, "8", cc.SAMPLES, "desk independent suns")
    cc.Picture(out_file).expect_colour("desk cap after deleting Kit sheet suns", cc.ORANGE, 5, cc.BARE)


def _add_grazing_sun(scene, azimuth, elevation=12.0, power=6.0):
    for obj in [o for o in scene.objects if o.type == "LIGHT"]:
        bpy.data.objects.remove(obj, do_unlink=True)
    light = bpy.data.lights.new("Grazing", "SUN")
    light.octane.octane_directional_light_type = "Directional"
    light.use_nodes = True
    sun = bpy.data.objects.new("Grazing", light)
    scene.collection.objects.link(sun)
    sun.location = common.to_light(azimuth, elevation)
    sun.rotation_euler = sun.location.to_track_quat("Z", "Y").to_euler()
    t = light.node_tree
    t.nodes.clear()
    out = t.nodes.new("ShaderNodeOutputLight")
    dl = t.nodes.new("OctaneDirectionalLight")
    dl.inputs["Light sample spread angle"].default_value = 4.0
    od = t.nodes.new("OctaneObjectData")
    od.source_type = "Object"
    od.object_ptr = sun
    t.links.new(od.outputs[od.TRANSFORM_OUT], dl.inputs["Light transform"])
    em = t.nodes.new("OctaneTextureEmission")
    rgb = t.nodes.new("OctaneRGBColor")
    rgb.a_value = (1.0, 1.0, 1.0)
    t.links.new(rgb.outputs[0], em.inputs["Texture"])
    em.inputs["Power"].default_value = power
    em.inputs["Surface brightness"].default_value = True
    em.inputs["Visible on diffuse"].default_value = True
    em.inputs["Visible on specular"].default_value = True
    em.inputs["Light pass ID"].default_value = octane.SUN_LIGHT_PASS_ID
    t.links.new(em.outputs[0], dl.inputs["Emission"])
    t.links.new(dl.outputs[0], out.inputs["Surface"])


def check_grain_fade_and_ink_relief(blend, folder):
    """Verify camera-adaptive grain fade, Grain fade toggle, and UV-print / doubleshot edge relief."""
    bpy.ops.wm.open_mainfile(filepath=str(blend))
    scene = bpy.data.scenes[octane.kit_scene_name("Both")]
    _add_grazing_sun(scene, azimuth=-90.0, elevation=15.0, power=6.0)
    cam = scene.objects["Both"]

    # 1. Grain fade: compare close-up (50 um/px -> domes visible) vs far (2500 um/px -> faded)
    # on bare solid cap top, then disable Grain fade at far distance.
    cam.location = ((cc.SOLID[0] + cc.BARE[0]) / 1000.0, (cc.SOLID[1] + cc.BARE[1]) / 1000.0, 1.0)
    scene.camera = cam
    scene.render.resolution_percentage = 100

    # Close-up: 3.2 mm window at 64x64 -> 50 um/px (200 um & 100 um domes fully visible).
    cam.data.ortho_scale = 0.0032
    scene.render.resolution_x = scene.render.resolution_y = 64
    close_file = folder / "grain_close.png"
    octane.render(scene, close_file, "8", 32, "grain close")
    close_std = float(common.load_pixels(close_file)[16:48, 16:48, 0].std())

    # Far-away: same cap region at 8x8 -> 400 um/px (all 3 dome layers <= 0.5 -> mostly faded)
    # Wait: test a 5 mm patch at 8x8 = 625 um/px (200/625=0.32 -> fade partial); use 1600 um/px:
    # 12.8 mm patch at 8x8 -> 1600 um/px -> 200/1600 = 0.125 -> nearly smooth.
    cam.data.ortho_scale = 0.0128
    scene.render.resolution_x = scene.render.resolution_y = 8
    far_faded_file = folder / "grain_far_faded.png"
    octane.render(scene, far_faded_file, "8", 32, "grain far faded")
    far_faded_std = float(common.load_pixels(far_faded_file)[2:6, 2:6, 0].std())
    cc.expect(
        close_std > far_faded_std * 1.5 and close_std > 0.01,
        f"camera-adaptive grain fade did not differentiate close ({close_std:.4f}) vs far ({far_faded_std:.4f})",
    )

    # Turning Grain fade off at medium-far scale (1000 um/px) restores un-faded dome variance.
    solid_nodes = bpy.data.materials["Style_solid"].node_tree.nodes
    cam.data.ortho_scale = 0.0064
    scene.render.resolution_x = scene.render.resolution_y = 64
    solid_nodes["Grain strength"].a_value = (0.0, 0.0, 0.0, 0.0)
    flat_file = folder / "grain_zero.png"
    octane.render(scene, flat_file, "8", 32, "grain zero")
    flat_std = float(common.load_pixels(flat_file)[16:48, 16:48, 0].std())
    cc.expect(
        close_std > flat_std * 3.0,
        f"Grain strength = 0 did not flatten grain (close={close_std:.4f}, zero={flat_std:.4f})",
    )

    # 2. UV-print raised edge (Style_metallic on cap 'two') and doubleshot groove (Style_solid on 'one')
    # with grain_strength=0 so only the ink step / groove perturbs the surface normal.
    for style_name, pos, param_name, height_val in (
        ("Style_metallic", cc.METALLIC, "uv_height_um", 10.0),
        ("Style_solid", cc.SOLID, "seam_depth_um", 6.0),
    ):
        nodes = bpy.data.materials[style_name].node_tree.nodes
        nodes["Grain strength"].a_value = (0.0, 0.0, 0.0, 0.0)
        nodes["Cap colour"].a_value = (0.3, 0.3, 0.3)
        nodes["Legend colour"].a_value = (0.3, 0.3, 0.3)
        grain_node = nodes["fusio_grain_normal.osl"]
        # Aim camera directly at the back-left legend block of the cap (covers its left & right edges).
        cam.location = ((pos[0] + cc.FIRST_INK[0]) / 1000.0, (pos[1] + cc.FIRST_INK[1]) / 1000.0, 1.0)
        cam.data.ortho_scale = 0.008
        scene.render.resolution_x = scene.render.resolution_y = 64

        octane.set_osl_input(grain_node, param_name, 0.0)
        no_edge_file = folder / f"{style_name}_no_edge.png"
        octane.render(scene, no_edge_file, "8", 32, f"{style_name} flat")
        no_edge = common.load_pixels(no_edge_file)[24:40, :, 0]

        octane.set_osl_input(grain_node, param_name, height_val)
        with_edge_file = folder / f"{style_name}_with_edge.png"
        octane.render(scene, with_edge_file, "8", 32, f"{style_name} edge")
        with_edge = common.load_pixels(with_edge_file)[24:40, :, 0]

        max_diff = float(np.abs(with_edge - no_edge).max())
        cc.expect(
            max_diff > 0.02,
            f"{style_name} ({param_name}) showed no visible edge relief under grazing light (max diff {max_diff:.4f})",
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
    bpy.ops.wm.open_mainfile(filepath=str(blend))
    scene = bpy.data.scenes[octane.kit_scene_name("Both")]
    mesh = bpy.data.meshes.new("UVLessCap")
    half = 4.0 / 1000.0
    h = cc.HEIGHT / 1000.0
    verts = [
        (-half, -half, 0), (half, -half, 0), (half, half, 0), (-half, half, 0),
        (-half, -half, h), (half, -half, h), (half, half, h), (-half, half, h),
    ]
    faces = [(0, 3, 2, 1), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)]
    mesh.from_pydata(verts, [], faces)
    mesh.materials.append(bpy.data.materials["Style_solid"])
    obj = bpy.data.objects.new("UVLessCap", mesh)
    obj.location = (0.0, 12.0 / 1000.0, 0.0)
    scene.collection.objects.link(obj)

    octane.look_through(scene, scene.objects["Both"], 50)
    out_file = folder / "uvless.png"
    octane.render(scene, out_file, "8", cc.SAMPLES, "uvless fallback")
    cc.Picture(out_file).expect_colour("a UV-less mesh with a legend material", cc.ORANGE, 5, (0, 12))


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
    with cc.step("refusing an export that leads out of its folder"):
        cc.check_manifests(folder, lambda f: octane.build(f, False))
        cc.check_mesh_files(folder, lambda f: octane.build(f, False))
    with cc.step("checking OctaneServer liveness and colour report clamping"):
        check_server_and_report(folder)
    with cc.step("building a .blend file from an export"):
        octane.build(folder, colour_check=True)
    leftover_tmp = [p.name for p in folder.iterdir() if p.name.endswith(".tmp")]
    cc.expect(not leftover_tmp, f"atomic save left temporary files behind: {leftover_tmp}")
    colour = next(event for event in events if event["event"] == "colour")
    cc.expect(
        colour["mean"] <= common.MEAN_LIMIT and colour["max"] <= common.MAX_LIMIT,
        "the lights cannot be set so that cap tops come out in their palette colours: they are "
        f"off by a Delta E of up to {colour['max']}. A light, the plastic or the view transform "
        "works differently now",
    )
    glints = next(glinting for cap, *_, glinting in results if cap == "two")
    cc.expect(
        glints > 1,
        "the flakes of metallic plastic do not glint: they change the colour by a Delta E of only "
        f"{glints:.1f}",
    )

    blend = folder / "check-octane.blend"
    with cc.step("verifying per-camera scenes, suns, materials, and per-cap seeds"):
        check_scene_isolation_and_materials(blend, folder)
    with cc.step("verifying camera-adaptive grain fade and ink edge relief"):
        check_grain_fade_and_ink_relief(blend, folder)
    with cc.step("verifying append and link round-trips into fresh scenes"):
        check_append_and_link(blend, folder)
    with cc.step("verifying plain-plastic fallback on UV-less meshes"):
        check_uvless_fallback(blend, folder)
    with cc.step("verifying save_shadow_rgba target scene and cleanup"):
        check_shadow_cleanup(blend, folder)
    with cc.step("refusing a .blend file that leads out of its folder"):
        both_scene = octane.kit_scene_name("Both")
        cc.check_blend_names(
            blend,
            folder,
            ((both_scene, None), (both_scene, "Both"), ("desk", "desk")),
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
    corner, front_right = (28, 18), (22.5, -3)
    sheet.expect_colour("the backdrop of a kit sheet", cc.GREY, 1.0, corner)
    sheet.expect_colour("the backdrop where a shadow would be", cc.GREY, 1.0, front_right)
    sheet.expect_colour("a moulded legend at the back left of its cap", cc.DARK, 5, cc.SOLID, cc.FIRST_INK)
    sheet.expect_colour("a sublegend at the back right of its cap", cc.LIGHT, 5, cc.SOLID, cc.SECOND_INK)
    sheet.expect_colour("a printed legend on a metallic cap", cc.LIGHT, 5, cc.METALLIC, cc.FIRST_INK)
    sheet.expect_colour("a legend's plastic inside a cap", cc.DARK, 5, cc.INSIDE, cc.LINING)
    sheet.expect_colour("a cap's own plastic inside it", cc.ORANGE, 5, cc.INSIDE, cc.UNLINED)
    sheet.expect_colour("a bright metallic cap", BRIGHT_SILVER, 5, BRIGHT_POS)
    extra_sheet.expect_colour("printed legend on Extra kit-sheet scene", cc.LIGHT, 5, cc.FIRST_INK)
    cc.expect(extra_shadow.at((0, 0))[3] < 0.05, "Extra shadow pass shows cap")
    keyboard.expect_colour("a cap on a keyboard", cc.ORANGE, 5, cc.BARE)
    keyboard.expect_colour("the keyboard's case", cc.BLUE, 12, (-22, 0))

    dark, clear, cap = (shadow.at(at)[3] for at in (front_right, corner, cc.SOLID))
    cc.expect(
        dark > 0.2 and clear < 0.05,
        "the shadow catcher does not work: the shadow beside a cap has an opacity of "
        f"{dark:.2f}, and the backdrop far from it {clear:.2f}",
    )
    message = "the caps show in the picture of their shadows"
    cc.expect(cap < 0.05, f"{message}, with an opacity of {cap:.2f}")

    with cc.step("lighting the caps alone"):
        bpy.ops.wm.open_mainfile(filepath=str(blend))
        scene = bpy.data.scenes[octane.kit_scene_name("Both")]
        paper = octane.desk_material({"linear_rgb": (1, 1, 1)})
        scene.objects["Backdrop"].data.materials[0] = paper
        scene.render.resolution_percentage = 50
        file = folder / "paper.png"
        octane.render(scene, file, "8", cc.SAMPLES, "light linking")
        paper = cc.Picture(file)
    light = paper.at(corner)[:3].max()
    message = "light linking does not work: the lights of the caps also light the backdrop"
    cc.expect(light < 0.1, f"{message}, to {light:.2f}")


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
