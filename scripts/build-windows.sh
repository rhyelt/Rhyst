#!/bin/sh
# Cross-compiles rhyst.exe on Linux. Needs rustup and a built compiler (scripts/build.sh):
#   rustup target add x86_64-pc-windows-msvc
# rust-lld links the Windows runtime, and the Rhyst compiler puts its own code behind it.
set -e
cd "$(dirname "$0")/.."
sh scripts/build-runtime.sh windows
mkdir -p RhystLib/runtime
cp build/runtime-windows.exe RhystLib/runtime/exe64
cp build/runtime-windows-core.exe RhystLib/runtime/exe64-core
RHYST_RUNTIME=build/runtime-windows-core.exe build/rhyst build bootstrap/rhyst.rhy -o build/rhyst.exe
echo "built build/rhyst.exe"
