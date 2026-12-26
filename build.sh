#!/bin/sh
# One command: sh build.sh  -> build/rhyst, and RhystLib installed for you.
set -e
cd "$(dirname "$0")"
sh scripts/build.sh
# The Windows runtime too, if the Rust target is installed (rustup target add x86_64-pc-windows-msvc).
if [ -d "$(rustc --print sysroot)/lib/rustlib/x86_64-pc-windows-msvc" ]; then sh scripts/build-windows.sh; fi
build/rhyst setup
