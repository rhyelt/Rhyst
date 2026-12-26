#!/bin/sh
# Makes the one-file installs in dist/: rhyst-linux-x86_64 and rhyst-windows-x86_64.exe, each with RhystLib inside.
# Needs the result of: sh build.sh
set -e
cd "$(dirname "$0")/.."
mkdir -p dist
RHYST_LIB="$PWD/RhystLib"; export RHYST_LIB
build/rhyst bundle dist/rhyst-linux-x86_64
build/rhyst bundle dist/rhyst-windows-x86_64.exe build/rhyst.exe
(cd dist && sha256sum rhyst-linux-x86_64 rhyst-windows-x86_64.exe > SHA256SUMS)
