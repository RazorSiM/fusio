#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 Fusio Contributors
#
# Writes the licences of all that is in the fusio program, which every download of it has to have:
#
#     licences/collect.sh > THIRD-PARTY-LICENSES.txt
#
# and those of the fusio-studio program:
#
#     licences/collect.sh fusio-ui > THIRD-PARTY-LICENSES.txt
#
# It needs cargo-about, and fails for a crate whose licence is not in about.toml.
set -eu
cd "$(dirname "$0")/.."

crate=${1:-fusio-cli}
case $crate in
fusio-cli) fonts= ;;
fusio-ui) fonts=crates/fusio-ui/assets/fonts ;;
*)
    echo "there is no program in $crate: fusio-cli or fusio-ui" >&2
    exit 2
    ;;
esac

part() { printf '\n--------------------------------------------------------------------------------\n'; }

cargo about --color never generate --fail --locked --config licences/about.toml \
    --manifest-path "crates/$crate/Cargo.toml" licences/about.hbs
part
cat licences/manifold.txt
for text in assets/fonts/*/OFL.txt assets/fonts/*/LICENSE ${fonts:+"$fonts"/*/OFL.txt}; do
    [ -f "$text" ] || continue
    part
    echo "The font $(basename "$(dirname "$text")")"
    echo
    cat "$text"
done
