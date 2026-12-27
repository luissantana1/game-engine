#!/bin/sh
# Build the latest code and start fighter mode.
#
#   ./play.sh                 play
#   ./play.sh --debug-ecb     extra options go to the game
#   ./play.sh --synctest      re-simulate every frame, report desyncs
#
# The renderer's per-frame debug lines are hidden; LOG=all shows them.
cd "$(dirname "$0")" || exit 1

# Build first, so a compile error stops here.
cargo build --quiet -p engine-core || exit 1

if [ "${LOG:-}" = all ]; then
    exec cargo run --quiet -p engine-core -- --fighter "$@"
fi
cargo run --quiet -p engine-core -- --fighter "$@" 2>&1 |
    grep --line-buffered -v "DEBUG: render_frame"
