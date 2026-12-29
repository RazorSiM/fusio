#!/bin/sh
# A Blender for tests: leaves a copy of `picture.png` beside it for every picture that it is asked for.
here=$(dirname "$0")
while [ "$1" != -- ]; do shift; done
shift
command=$1 folder=$2
shift 2
if [ "$command" = build ]; then
    slug=$(sed -n 's/^  "slug": "\(.*\)",$/\1/p' "$folder/manifest.json")
    date > "$folder/$slug.blend"; date > "$folder/colour-report.txt"
    echo 'FUSIO {"event": "progress", "task": "calibration", "done": 5, "of": 10}'
    echo 'FUSIO {"event": "colour", "mean": 0.3, "max": 0.9, "worst": "base.Esc", "file": "x"}'
    echo 'FUSIO {"event": "built", "file": "x", "caps": 60, "seconds": 1.5}'
    exit
fi
out=$2 preset=$4
slug=$(basename "$folder" .blend)
mkdir -p "$out"
for argument; do
    case $argument in
    --camera=*) name=${argument#--camera=}; pictures="$pictures $name ${name}_shadow" ;;
    --placement=desk) pictures="$pictures layout_desk_front layout_desk_left" ;;
    --placement=*) pictures="$pictures layout_${argument#--placement=}" ;;
    esac
done
for name in $pictures; do
    echo "FUSIO {\"event\": \"progress\", \"task\": \"$name\", \"done\": 64, \"of\": 256}"
    cp "$here/picture.png" "$out/${slug}_${name}_$preset.png"
    printf 'FUSIO {"event": "rendered", "file": "%s", "seconds": 0.5}\n' "$out/${slug}_${name}_$preset.png"
done
