#!/bin/sh
# Builds the freestanding runtime that sits at the front of every compiled Rhyst program.
# The runtime is the only part of Rhyst written in Rust. Needs rustc.
#   scripts/build-runtime.sh          -> build/runtime-linux (with windows and drawing) and build/runtime-linux-core (without)
#   scripts/build-runtime.sh windows  -> build/runtime-windows.exe and build/runtime-windows-core.exe  (needs: rustup target add x86_64-pc-windows-msvc)
set -e
cd "$(dirname "$0")/.."
mkdir -p build
common="-A warnings --edition 2021 -C opt-level=3 -C panic=abort -C strip=symbols -C lto=fat -C codegen-units=1"
# The runtime comes in two sizes: with the window code (programs that say u: gui) and without it.
if [ "$1" = windows ]; then
    for v in gui core; do
        flag=""; name=build/runtime-windows-core.exe
        if [ $v = gui ]; then flag="--cfg gui"; name=build/runtime-windows.exe; fi
        rustc $common $flag --target x86_64-pc-windows-msvc --crate-type bin -C linker=rust-lld \
            -C link-arg=/entry:start -C link-arg=/subsystem:console -C link-arg=/nodefaultlib \
            runtime/rt.rs -o $name
        echo "built $name"
    done
else
    for v in gui core; do
        flag=""; name=build/runtime-linux-core
        if [ $v = gui ]; then flag="--cfg gui"; name=build/runtime-linux; fi
        rustc $common $flag -C relocation-model=static -C link-arg=-nostartfiles -C link-arg=-nostdlib -C link-arg=-static \
            runtime/rt.rs -o $name
        echo "built $name"
    done
fi
