#!/bin/sh
# Builds the Rhyst compiler. The compiler is written in Rhyst, so a working compiler is needed to start from:
# the one in seed/ (or the one named by RHYST_SEED). Rust is only needed for the runtime.
#   scripts/build.sh   -> build/rhyst
set -e
cd "$(dirname "$0")/.."
seed="${RHYST_SEED:-seed/rhyst-linux-x86_64}"
sh scripts/build-runtime.sh
# stage1: the seed compiles the sources. stage2: stage1 compiles them again onto the freshly built runtime.
"$seed" build bootstrap/rhyst.rhy -o build/stage1
RHYST_RUNTIME=build/runtime-linux build/stage1 build bootstrap/rhyst.rhy -o build/stage2
# stage3 must equal stage2, or the compiler does not reproduce itself.
build/stage2 build bootstrap/rhyst.rhy -o build/stage3
cmp build/stage2 build/stage3
mv build/stage3 build/rhyst
rm -f build/stage1 build/stage2
echo "built build/rhyst"
