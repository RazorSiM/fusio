# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 Fusio Contributors
"""Turns caps over in a .blend file of Fusio, each where it is, and saves it under another name.

    blender -b --factory-startup --python-exit-code 1 -P turn.py -- FROM.blend TO.blend [CAP ...]

Without names it turns all of them. `make.mjs` takes the documents' pictures of undersides with it.
"""

import sys
from math import pi

import bpy
from mathutils import Matrix

source, target, *names = sys.argv[sys.argv.index("--") + 1 :]
bpy.ops.wm.open_mainfile(filepath=source)
caps = {}
for item in bpy.data.objects:
    if "cap" in item:
        caps.setdefault(item["cap"], []).append(item)
if missing := sorted(set(names) - set(caps)):
    sys.exit(f"there is no cap '{missing[0]}' (there are: {', '.join(sorted(caps))})")
for name in names or caps:
    # A cap is in the scene of the kits as well as in that of its keyboard.
    for item in caps[name]:
        middle = max(corner[2] for corner in item.bound_box) / 2
        turn = Matrix.Rotation(pi, 4, "X")
        # Not `matrix_world`, which is only up to date in the scene that is open.
        item.matrix_basis @= Matrix.Translation((0, 0, middle)) @ turn
        item.matrix_basis @= Matrix.Translation((0, 0, -middle))
bpy.ops.wm.save_as_mainfile(filepath=target, copy=True)
