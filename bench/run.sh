#!/bin/sh
# Compile and run each benchmark in Rhyst, C (gcc -O3) and Rust (rustc -O).
# Times are best of N runs (default 10), interleaved. Outputs must match or the run fails.
# Usage: bench/run.sh [fib loops primes]
set -e
cd "$(dirname "$0")"
out=$(mktemp -d)
trap 'rm -r "$out"' EXIT
python3 - "$out" "$@" <<'PY'
import os, subprocess, sys, time
o, names = sys.argv[1], sys.argv[2:] or ["fib", "loops", "primes"]
N = int(os.environ.get("N", "10"))
def timed(cmd):
    t = time.perf_counter()
    r = subprocess.run(cmd, check=True, capture_output=True)
    return (time.perf_counter() - t) * 1000, r.stdout
for b in names:
    langs = {
        "rhyst": ["../target/release/rhyst", "build", f"{b}.rhy", "-o", f"{o}/rhyst"],
        "c": ["gcc", "-O3", f"{b}.c", "-o", f"{o}/c"],
        "rust": ["rustc", "-O", f"{b}.rs", "-o", f"{o}/rust"],
    }
    comp = {l: min(timed(cmd)[0] for _ in range(3)) for l, cmd in langs.items()}
    run, outputs = {l: [] for l in langs}, {}
    for _ in range(N):
        for l in langs:
            t, outputs[l] = timed([f"{o}/{l}"])
            run[l].append(t)
    if len(set(outputs.values())) != 1:
        sys.exit(f"{b}: outputs differ: {outputs}")
    print(b)
    for l in langs:
        print(f"  {l:6} compile {comp[l]:6.1f} ms   run {min(run[l]):7.1f} ms   size {os.path.getsize(f'{o}/{l}') // 1024:5} KB")
PY
