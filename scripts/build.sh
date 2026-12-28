#!/bin/sh
# Builds the Rhyst compiler: sh scripts/build.sh  ->  build/rhyst
# The compiler is written in Rhyst, so a working compiler is needed to start from: the one in seed/
# (or the one named by RHYST_SEED). Rust (rustc) is only needed for the runtime.
set -e
cd "$(dirname "$0")/.."
seed="${RHYST_SEED:-seed/rhyst-linux-x86_64}"
# The libraries the compiler is built with are the ones in this checkout.
RHYST_LIB="$PWD/RhystLib"; export RHYST_LIB
# The seed was built before the hash op existed, so the first stage does not use the build cache.
RHYST_NOCACHE=1; export RHYST_NOCACHE
# --fast: the compiler already in build/ compiles the new sources once. No seed stages, no fixed point check, no Windows.
# The runtime is rebuilt only if its Rust files changed. Run the full build (no --fast) before a release.
if [ "$1" = "--fast" ]; then
  [ -x build/rhyst ] || { echo "run: sh build.sh   once first" >&2; exit 1; }
  if [ ! -f build/runtime-linux-core ] || [ -n "$(find runtime -newer build/runtime-linux-core -name '*.rs' | head -1)" ]; then
    sh scripts/build-runtime.sh
    mkdir -p RhystLib/runtime
    cp build/runtime-linux RhystLib/runtime/elf64
    cp build/runtime-linux-core RhystLib/runtime/elf64-core
  fi
  RHYST_RUNTIME=build/runtime-linux-core build/rhyst build bootstrap/rhyst.rhy -o build/rhyst.new
  mv build/rhyst.new build/rhyst
  sh scripts/build-librhy.sh
  echo "built build/rhyst (fast)"
  exit 0
fi
sh scripts/build-runtime.sh
mkdir -p RhystLib/runtime
cp build/runtime-linux RhystLib/runtime/elf64
cp build/runtime-linux-core RhystLib/runtime/elf64-core
# stage1: the seed compiles the sources. stage2: stage1 compiles them again onto the freshly built runtime.
# The seed may be older than the header split (x.rhh + x.rhy), so it gets the libraries joined into one x.rhy each.
rm -rf build/seedlib; mkdir -p build/seedlib
for f in RhystLib/*.rhy; do cp "$f" build/seedlib/; done
for h in RhystLib/*.rhh; do
  n=$(basename "$h" .rhh)
  if [ -f "RhystLib/$n.rhy" ]; then cat "$h" "RhystLib/$n.rhy" > "build/seedlib/$n.rhy"; else cp "$h" "build/seedlib/$n.rhy"; fi
done
RHYST_LIB="$PWD/build/seedlib" "$seed" build bootstrap/rhyst.rhy -o build/stage1
RHYST_RUNTIME=build/runtime-linux-core build/stage1 build bootstrap/rhyst.rhy -o build/stage2
# stage3 must equal stage2, or the compiler does not reproduce itself.
build/stage2 build bootstrap/rhyst.rhy -o build/stage3
cmp build/stage2 build/stage3
mv build/stage3 build/rhyst
rm -f build/stage1 build/stage2
sh scripts/build-librhy.sh
echo "built build/rhyst"
