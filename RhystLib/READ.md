# READ THIS FIRST (instructions for AI agents)

Rhyst is a compiled language: `.rhy` source becomes a native executable (Linux ELF or Windows EXE, 64-bit) with no other tools needed.
Its syntax is tiny and unlike other languages, so do not guess it. Read [SYNTAX.md](SYNTAX.md) (in this folder) before writing code.

## Where things are

- RhystLib is this folder. `rhyst libdir` prints where it is. It holds:
  - `*.rhy` libraries. **Each one starts with comment lines listing every function it has. Read the header of a library before you use it.**
  - `READ.md` (this file) and `SYNTAX.md` (the whole syntax).
- It is usually `~/Documents/RhystLib`. `RHYST_LIB=/path` or `rhyst setup /path` puts it somewhere else.

## Workflow

1. Read SYNTAX.md and the headers of the libraries you need.
2. Write the program as `name.rhy`. Start with `u: console` (and any other libraries). `p: ...` prints.
3. Write a `q:` proof for every function that computes something: the value you expect, or a claim over a range (see Proofs below).
4. `rhyst check name.rhy` finds errors and checks the proofs without building. `rhyst run name.rhy` builds and runs.
5. If it says `Rejected line N, output: X`, your function or your expectation is wrong. The output is what the proof computed. Fix the code, not the proof, unless the proof is wrong.

## Commands

```
rhyst run a.rhy [b.rhy ...] [args]    build and run; several files make one program
rhyst build a.rhy [b.rhy ...] [x.rho x.rha ...] [-o out] [-f format]
rhyst check a.rhy                     errors and proofs only
rhyst test [folder]                   run every *_test.rhy
rhyst setup [folder]                  install or move RhystLib
rhyst libdir | version | help
```

The format is `-f elf64` (Linux program, the default on Linux), `-f exe64` (Windows program), `-f rho` (one object file) or `-f rha` (an archive of objects, one per .rhy).
`-elf64`, `-exe64`, `-rho` and `-rha` are short for the same. A `-o` name ending in `.rho` or `.rha` picks that format. 32-bit (elf32, exe32) is not supported.

## Files

`.rhy` is source, `.rhh` is a header (the usage comment, then declarations), `.rho` is the compiled code of one program, `.rha` is a bundle of `.rho`.
`u: name` reads `RhystLib/name.rhh` and, if there is one, `RhystLib/name.rhy` next to it. Headers hold `nat:`, `alias:`, `ext:` and `lnk:` lines.
`ext: name, count` says a function exists in an object, and `lnk: name` links `RhystLib/name.rha`. `rhyst header out.rhh top.txt a.rhy b.rhy` writes
the `ext:` lines for you. Only the objects a program calls are linked in.

## librhy (libc, in Rhyst)

`u: librhy` gives the C library's jobs with short names: memory (`mal`, `fre`, `mcp`), C strings (`sln`, `scm`), characters (`isd`), numbers (`ato`, `ita`),
files and printf (`opn`, `rma`, `pnt: "%d\n", [42]`), processes (`run`, `shl`), time (`gmt`, `fmt`), sockets (`dns`, `con`) and plain http (`hget`).
Read the comment at the top of `librhy.rhh` for every name. It is Linux only (it makes system calls itself) and has no https.
Seven calls let a library be written in Rhyst: `sys: n, a, b, ...` (Linux system call), `addr: bytes`, `peek: address, size`, `poke: address, size, value`,
`fnp: name` (address of a function in this file), `callp:; address, a, b |` (call it) `win: "dll", "Function", a, ...` and `winctl:` (Windows programs only: call Windows libraries) and `cas: address, old, new` (one-step compare and swap).

## Your own libraries

A library is a `.rhy` file in RhystLib holding real Rhyst code (see `math.rhy` and `list.rhy`). Put it there and `u: mylib` works in every program.
Start the file with comment lines that say what each function does, because the next agent will only read that header. The library files that
come with Rhyst also bind names to the runtime with `nat: name, op, least, most` and `alias: short, name`. You do not need those for your own libraries.

```
// mylib: use: u: mylib
// double: n -> n times 2
@ double, n;
^ n * 2
```

A `.rhy` file is loaded by path instead: `u: ./helpers.rhy`. A library that is not in RhystLib is never found.

## Proofs

`q:` states what must be true. The compiler proves it at build time by evaluating your functions, and refuses to build if it is false.

```
q:; double: 4 | , 8              // double: 4 gives 8
q:; double: 0 | == 0             // the claim is true
q:; n, 0, 1000, double: n | >= n // true for every n from 0 to 1000
```

Rules: a `q:` line needs `:;` because it contains calls. Only functions are run, never top-level code, so proofs cannot print or read files. A range holds at most 10,000,000 values.
Use ranges that cover the inputs the program really uses, including the edges (0, 1, the largest value). `integer overflow` inside a proof is a rejection.

## The syntax in 20 lines

```
u: console, math              // libraries
x= 5                          // variable
@ add, a, b;                  // function: @ name, params;
^ a + b                       // return
? x > 3;  p: "big";  ?!;  p: "small";  ~     // if / else, ~ closes
## i, 1..5;  p: i;  ~         // for, both ends included
# x > 0;  x= x - 1;  ~        // while
y= add: 1, 2                  // call: name: params
p:; add: 1, add: 2, 3 | |      // calls inside a call: use :;  and | closes the inner call
```

SYNTAX.md has the rest: lists, maps, structs, enums, errors, tasks.

## Mistakes agents make

- `x = 5` (space before `=`). Write `x= 5`.
- Parentheses. There are none; put the inner part in a variable.
- `p: f: x`. Write `p:; f: x`.
- A `;` after the last statement of a block, or a missing `;` after one that is not last.
- `p: "a", b` and expecting a space between them. `p:` joins with nothing: write `p: "a ", b`.
- Using a library without `u:`.
- Defining a function named `u`, `t`, `x`, `sp`, `mt`, `st`, `en` or `q`.
