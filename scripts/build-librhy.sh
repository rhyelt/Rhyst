#!/bin/sh
# Builds librhy from RhystLib/librhy/*.rhy:
#   RhystLib/librhy.rhh          the header, the same for both systems
#   RhystLib/librhy.rha          the code for Linux
#   RhystLib/librhy-windows.rha  the code for Windows (win: calls to kernel32 and ws2_32 in place of system calls)
# The Windows archive takes every file except the ones that talk to the system, and uses RhystLib/librhy/windows/ for those.
# Needs build/rhyst (scripts/build.sh).
set -e
cd "$(dirname "$0")/.."
RHYST_LIB="$PWD/RhystLib"; export RHYST_LIB
cd RhystLib/librhy
../../build/rhyst header ../librhy.rhh top.txt *.rhy
cd ../..
build/rhyst build RhystLib/librhy/*.rhy -rha -o RhystLib/librhy.rha
# Windows: portable files, then the Windows ones.
win=""
for f in RhystLib/librhy/*.rhy; do
    case "$(basename "$f")" in os_*|sig.rhy|mmap.rhy) ;; *) win="$win $f" ;; esac
done
win="$win RhystLib/librhy/windows/*.rhy"
# The Windows files see the names of all of them through this header (it is not for programs: they use librhy.rhh).
build/rhyst header RhystLib/librhy-windows.rhh RhystLib/librhy/top.txt $win
build/rhyst build $win -rha -o RhystLib/librhy-windows.rha
rm -f RhystLib/librhy-windows.rhh
echo "built RhystLib/librhy.rha and RhystLib/librhy-windows.rha"
