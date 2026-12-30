# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 Fusio Contributors
"""Does this version of Blender still do what fusio_cycles.py needs? To find out takes seconds:

    blender -b --factory-startup --python-exit-code 1 -P backends/blender/check_blender.py

It makes a tiny export of its own, with two caps and a keyboard, has fusio_cycles.py build and
render that as it would a real one, and looks at the pictures. The last line it prints says `ok`, or
in plain words what is broken, and then the exit code is 1.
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
import fusio_cycles as cycles


def check(folder):
    events = []
    cycles.emit = lambda event, **fields: events.append({"event": event, **fields})
    results, calibrate = [], cycles.calibrate

    def noting(scene, plan):
        scale, found = calibrate(scene, plan)
        results.extend(found)
        return scale, found

    cycles.calibrate = noting
    cc.make_export(folder)
    with cc.step("ignoring planted Python modules and bytecode beside the script"):
        cc.check_planted_imports_ignored(Path(cycles.__file__))
    with cc.step("refusing an export that leads out of its folder"):
        cc.check_manifests(folder, lambda f: cycles.build(f, False, False))
        cc.check_mesh_files(folder, lambda f: cycles.build(f, False, False))
    with cc.step("building a .blend file from an export"):
        cycles.build(folder, colour_check=True, cpu=False)
    cc.check_calibration_and_sheen(events, results)

    blend = folder / "check.blend"
    with cc.step("verifying saved final sample count"):
        bpy.ops.wm.open_mainfile(filepath=str(blend))
        for scene_name in ("Kit sheet", "desk"):
            samples = bpy.data.scenes[scene_name].cycles.samples
            cc.expect(
                samples == common.PRESETS["final"]["samples"],
                f"{scene_name} saved with {samples} samples, expected {common.PRESETS['final']['samples']}",
            )
    with cc.step("refusing a .blend file that leads out of its folder"):
        cc.check_blend_names(
            blend,
            folder,
            (("Kit sheet", None), ("Kit sheet", "Both"), ("desk", "desk"), ("pair", "pair_aside")),
            lambda b, p: cycles.render_pictures(b, p, [], [], "preview", 1, False),
        )
    with cc.step("rendering pictures"):
        cycles.render_pictures(blend, folder, [], [], "preview", cc.SAMPLES, cpu=False)
    with cc.step("reading pictures"):
        sheet, shadow, keyboard = (
            cc.Picture(folder / f"check_{name}_preview.png")
            for name in ("Both", "Both_shadow", "layout_desk")
        )
    cc.check_standard_pictures(sheet, shadow, keyboard, backdrop_tolerance=0.7)
    cc.check_flow_line(sheet)
    with cc.step("taking a keyboard from all of its cameras"):
        cc.check_keyboard_cameras(folder)
        again = folder / "again"
        cycles.render_pictures(blend, again, [], ["pair"], "preview", 1, cpu=False)
        cc.expect(len(list(again.iterdir())) == 2, "--placement does not take all of its cameras")

    # Light linking: the lights of the kit sheet must not reach the backdrop. Paint it white, render
    # it and see whether it stays dark.
    with cc.step("lighting the caps alone"):
        bpy.ops.wm.open_mainfile(filepath=str(blend))
        scene = bpy.data.scenes["Kit sheet"]
        cc.check_light_linking(scene, cycles.desk_material({"linear_rgb": (1, 1, 1)}), cycles.render, folder)


def main():
    started = time.monotonic()
    try:
        with tempfile.TemporaryDirectory() as folder:
            check(Path(folder).resolve())
    except cc.Broken as broken:
        print(f"broken in Blender {bpy.app.version_string}: {broken}", flush=True)
        sys.exit(1)
    seconds = time.monotonic() - started
    print(f"ok: Blender {bpy.app.version_string} does what is needed ({seconds:.1f} s)", flush=True)


if __name__ == "__main__":
    main()
