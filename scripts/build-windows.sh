#!/bin/sh
# Cross-compiles rhyst.exe on Linux. Needs only rustup:
#   rustup target add x86_64-pc-windows-msvc
# No Windows SDK or mingw: rust-lld links it, src/wincrt.rs supplies the few C runtime symbols,
# and the SDK import libraries are replaced by empty ones (imports are declared with raw-dylib).
set -e
cd "$(dirname "$0")/.."
libs=$(mktemp -d)
trap 'rm -r "$libs"' EXIT
for l in kernel32 ntdll userenv ws2_32 dbghelp synchronization msvcrt; do
    printf '!<arch>\n' > "$libs/$l.lib"
done
CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=rust-lld \
CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="--cfg rhyst_nocrt -C panic=abort -C link-arg=/entry:rhyst_start -C link-arg=/subsystem:console -C link-arg=/nodefaultlib -C link-arg=/LIBPATH:$libs" \
    cargo build --release --target x86_64-pc-windows-msvc
echo "built target/x86_64-pc-windows-msvc/release/rhyst.exe"
