# The Octane backend

`fusio_octane.py` turns an export of Fusio into colour-true OctaneRender path-traced renders,
inside Blender with the OctaneRender addon enabled and `OctaneServer` running.

`check_octane.py` verifies end-to-end that colour calibration, OSL legends, undersides, metallic
flakes, shadow catching, light linking, and export path validation all work:

```sh
blender -b --python-exit-code 1 -P backends/octane/check_octane.py
```

## Usage

Make sure `OctaneServer` is running, then build and render any `fusio export` folder:

```sh
blender -b --python-exit-code 1 -P backends/octane/fusio_octane.py -- build build
blender -b --python-exit-code 1 -P backends/octane/fusio_octane.py -- render build/<slug>_octane.blend -o renders --preset preview
```

Outputs use the same file naming as `backends/blender/fusio_cycles.py`, so `fusio sheet` and
`fusio web` work with them directly.
