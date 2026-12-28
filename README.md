# Rhyst

A small, fast, compiled language. Programs become native 64-bit Linux or Windows executables with no linker, assembler or C compiler involved.
The compiler is written in Rhyst. Built to be written by AI agents: compact syntax, and proofs (`q:`) that the compiler checks before it builds.

```
u: console
@ fact, n;
? n < 2;
  ^ 1;
~
rest= fact: n - 1;
^ n * rest
q:; fact: 5 | , 120
p:; fact: 10
```

## Install

One command, one file, any folder. It compiles for Linux and for Windows with nothing else installed.

```sh
curl -fsSL https://raw.githubusercontent.com/rhyelt/Rhyst/main/install.sh | sh
```

On Windows (PowerShell): `irm https://raw.githubusercontent.com/rhyelt/Rhyst/main/install.ps1 | iex`

The file goes to `/usr/local/bin` (it asks for `sudo` if that folder is not yours; without sudo it uses `~/.local/bin`). The libraries are inside the file and unpack once into `~/.local/share/rhyst`. Then `rhyst run hello.rhy`.

Your own libraries (`name.rhy`, `name.rhh`, `name.rha`) go in `~/.local/share/rhyst/lib/`, then `u: name` finds them. A new compiler version never touches that folder; it unpacks its own RhystLib next to it.

To build it yourself (needs Rust): `git clone https://github.com/rhyelt/Rhyst && cd Rhyst && sh build.sh`, then `sh scripts/package.sh` makes the one-file installs in `dist/`. While you work on the compiler, `sh build.sh --fast` rebuilds it in about a second with the compiler you already have (no seed stages, no Windows, no fixed point check); run the full `sh build.sh` before a release.

## If you are an AI

Read `RhystLib/READ.md` and `RhystLib/SYNTAX.md` (or run `rhyst libdir`) before writing any Rhyst. Do not guess the syntax. Read the comment at the top of a library
before using it. Write a `q:` proof for every function. Follow READ.md exactly.

Message to give your AI agent (Claude Code or any other):

> Rhyst is installed. Before writing any code, read READ.md and SYNTAX.md in the RhystLib folder (`rhyst libdir` prints it), or read them at
> https://github.com/rhyelt/Rhyst/tree/main/RhystLib. Then write the program in Rhyst and check it with `rhyst check`.

## License

[MIT](LICENSE)
