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
    with cc.step("refusing an export that leads out of its folder"):
        cc.check_manifests(folder, lambda f: cycles.build(f, False, False))
        cc.check_mesh_files(folder, lambda f: cycles.build(f, False, False))
    with cc.step("building a .blend file from an export"):
        cycles.build(folder, colour_check=True, cpu=False)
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

    blend = folder / "check.blend"
    with cc.step("refusing a .blend file that leads out of its folder"):
        cc.check_blend_names(
            blend,
            folder,
            (("Kit sheet", None), ("Kit sheet", "Both"), ("desk", "desk")),
            lambda b, p: cycles.render_pictures(b, p, [], [], "preview", 1, False),
        )
    with cc.step("rendering pictures"):
        cycles.render_pictures(blend, folder, [], [], "preview", cc.SAMPLES, cpu=False)
    with cc.step("reading pictures"):
        sheet, shadow, keyboard = (
            cc.Picture(folder / f"check_{name}_preview.png")
            for name in ("Both", "Both_shadow", "layout_desk")
        )
    # In the kit sheet: a bare corner, and right where the shadow of the second cap falls.
    corner, front_right = (28, 18), (22.5, -3)
    sheet.expect_colour("the backdrop of a kit sheet", cc.GREY, 1.0, corner)
    sheet.expect_colour("the backdrop where a shadow would be", cc.GREY, 1.0, front_right)
    sheet.expect_colour("a moulded legend at the back left of its cap", cc.DARK, 5, cc.SOLID, cc.FIRST_INK)
    sheet.expect_colour("a sublegend at the back right of its cap", cc.LIGHT, 5, cc.SOLID, cc.SECOND_INK)
    sheet.expect_colour("a printed legend on a metallic cap", cc.LIGHT, 5, cc.METALLIC, cc.FIRST_INK)
    sheet.expect_colour("a legend's plastic inside a cap", cc.DARK, 5, cc.INSIDE, cc.LINING)
    sheet.expect_colour("a cap's own plastic inside it", cc.ORANGE, 5, cc.INSIDE, cc.UNLINED)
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

    # Light linking: the lights of the kit sheet must not reach the backdrop. Paint it white, render
    # it and see whether it stays dark.
    with cc.step("lighting the caps alone"):
        bpy.ops.wm.open_mainfile(filepath=str(blend))
        scene = bpy.data.scenes["Kit sheet"]
        scene.objects["Backdrop"].data.materials[0] = cycles.desk_material({"linear_rgb": (1, 1, 1)})
        scene.render.resolution_percentage = 50
        file = folder / "paper.png"
        cycles.render(scene, file, "8", cc.SAMPLES, "light linking")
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
        print(f"broken in Blender {bpy.app.version_string}: {broken}", flush=True)
        sys.exit(1)
    seconds = time.monotonic() - started
    print(f"ok: Blender {bpy.app.version_string} does what is needed ({seconds:.1f} s)", flush=True)


if __name__ == "__main__":
    main()
