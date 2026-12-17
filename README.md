# Rhyst

All-purpose fast compiled programming language. Compiles straight to x86_64 machine code: no LLVM, no C, no assembler.

```
use: console.rhl

define: fib, n;
if: n < 2; return: n; end:
return:; fib:; n - 1 | + fib:; n - 2

print:; fib: 32
```

## Install

Download from [Releases](https://github.com/rhyelt/Rhyst/releases). Each is a single file with nothing to install.

- Linux x86_64: `rhyst-0.4.0-linux-x86_64` (static ELF). Run `chmod +x` on it first.
- Windows x86_64: `rhyst-0.4.0-windows-x86_64.exe`. Tested on Windows by CI.

Rhyst is self-hosted: `rhyst-self-0.4.0-*` is the same compiler written in Rhyst, compiled by itself. It doesn't have the
optimizer yet, so use the builds above if you want the fastest programs. Its source is in [bootstrap/](bootstrap/).

## Use

```sh
rhyst run app.rhy              # compile and run
rhyst build app.rhy -o app     # compile to a native executable
rhyst check app.rhy            # report errors without building
rhyst new myapp                # create a new project
rhyst help
```

The language is described in [SPEC.md](SPEC.md), and there are programs to read in [examples/](examples).

## Speed

Best of 25 runs on an i5-7300U (2 cores, 4 threads), Linux, against `gcc -O3` and `rustc -O`:

| | Rhyst | C | Rust |
|---|---|---|---|
| fib(32) | 0.9 ms | 6.8 ms | 9.4 ms |
| loops | 8.5 ms | 42.5 ms | 41.1 ms |
| primes | 161 ms | 1054 ms | 327 ms |

Read these with care. These are three small integer programs that Rhyst's optimizer handles well. On fib it wins by
sharing repeated recursive calls, so it makes far fewer of them. On loops and primes it uses all cores, while the C and
Rust versions are single-threaded. Other programs can be slower than C or Rust. Run `bench/run.sh` to measure yourself.

## Build from source

Needs Rust.

```sh
cargo build --release          # Linux
cargo test --release
scripts/build-windows.sh       # rhyst.exe, cross-compiled from Linux
```

## Status

0.4.0 is an early release. Expect bugs and breaking changes. What is missing is listed under "Not built yet" and
"Known limits" in [SPEC.md](SPEC.md).

## License

[MIT](LICENSE)
