# The Blender script

`fusio_cycles.py` turns an export of Fusio into colour-true Cycles renders. It is one script that
runs inside Blender 5.3 or newer, headless, and knows nothing of Fusio but the files that `fusio
export` writes. Blender is optional: nothing else in Fusio needs it.

## With `fusio`

`fusio blender build` and `fusio blender render` run the script, which is part of the `fusio`
program. [Pictures](pictures.md#renders) explains them.

## By hand

The script is `backends/blender/fusio_cycles.py`. Run these commands, and those further down, in the
root of the repository:

```sh
fusio export <project> -o out
blender -b --factory-startup --python-exit-code 1 -P backends/blender/fusio_cycles.py -- build out
blender -b --factory-startup --python-exit-code 1 -P backends/blender/fusio_cycles.py -- render out/<slug>.blend -o pictures
```

To turn caps over in Blender, add `--underside` to `fusio export`. The script needs no option for it:
it finds the plastics [inside the caps](export.md#the-inside-of-caps) in the export.

The top of the script documents its options and the lines that it prints for other programs. What it
reads is described in [The export](export.md). It refuses an export or a `.blend` file whose paths or
names lead to another folder, as either may come from somebody else.

To work on the script, have Fusio run your copy:

```sh
fusio blender build <project> --script backends/blender/fusio_cycles.py
```

## Upgrading Blender

New versions rename node sockets, and change what lights and settings do. Run this with the new one
first. It takes a few seconds, needs no project, and says in plain words what is broken:

```sh
blender -b --factory-startup --python-exit-code 1 -P backends/blender/check_blender.py
```

If it ends with `ok`, build a project of yours and see what `fusio blender build` says about its
colours: a mean difference of up to 0.6 and a largest one of up to 1.0 are fine. If the script now
needs a newer Blender than before, change `OLDEST_BLENDER` in it. A test in
`crates/fusio-core/src/blender/program.rs` then tells you to change it there as well.
