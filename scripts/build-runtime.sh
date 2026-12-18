#!/bin/sh
# Builds the freestanding runtime that sits at the front of every compiled Rhyst program.
# The runtime is the only part of Rhyst written in Rust. Needs rustc.
#   scripts/build-runtime.sh          -> build/runtime-linux
#   scripts/build-runtime.sh windows  -> build/runtime-windows.exe  (needs: rustup target add x86_64-pc-windows-msvc)
set -e
cd "$(dirname "$0")/.."
mkdir -p build
common="-A warnings --edition 2021 -C opt-level=3 -C panic=abort -C strip=symbols -C lto=fat -C codegen-units=1"
if [ "$1" = windows ]; then
    rustc $common --target x86_64-pc-windows-msvc --crate-type bin -C linker=rust-lld \
        -C link-arg=/entry:start -C link-arg=/subsystem:console -C link-arg=/nodefaultlib \
        runtime/rt.rs -o build/runtime-windows.exe
    echo "built build/runtime-windows.exe"
else
    rustc $common -C relocation-model=static -C link-arg=-nostartfiles -C link-arg=-nostdlib -C link-arg=-static \
        runtime/rt.rs -o build/runtime-linux
    echo "built build/runtime-linux"
fi
