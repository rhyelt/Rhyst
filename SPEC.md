# Rhyst v0.5

All-purpose fast compiled programming language. Runs on Linux x86_64 and Windows x86_64, and either compiler builds programs for both
(`-f elf64`, `-f exe64`). The day-to-day documents are `RhystLib/READ.md` (how an AI agent uses the language) and `RhystLib/SYNTAX.md` (the whole
syntax, including the short forms). This file is the reference for how the compiler and runtime work.

## Build and use

```sh
sh build.sh                       # builds build/rhyst and installs RhystLib
build/rhyst run examples/hello.rhy
build/rhyst build examples/hello.rhy -o hello
cargo test --release              # the tests, run against build/rhyst
bench/run.sh
```

The compiler is written in Rhyst. Rust is used only for the runtime (`runtime/`) and the test harness (`tests/`).

## Syntax

- `word: a, b` calls a function. `word:; other: 1` calls it with calls as parameters.
- Parameters end at `|`, `;` or the end of the line. `|` closes the innermost call.
- A call with no parameters directly before `;` needs `|`: `box= channel: |; print: "ready"`
- `;` separates statements. A trailing `;` continues a block. A line without it closes the block.
- `end:` closes a nested block and leaves the outer block open.
- `x= 5, stc, cst` assigns. Flags: `dyn`/`stc` (type), `var`/`cst` (value). Default `dyn, var`.
- Inside a function `x=` is local. `global x= 5` changes a global.
- `// comment //`, or `//` to the end of the line.

```
use: console.rhl

define: add, a, b;
return: a + b

run:
print:; add: 3, 5
end:
```

See `examples/` for conditions, loops, structs, enums, `match:`, `none`, errors, decimals and tasks.

## Libraries

Enable with `u: name` (`use: name.rhl` is the old spelling and still works). `standard` is always on.

- `standard`: len push text number type read write channel send receive
- `console`:
  - output: print (with newline), put (without), error (to stderr), rule (full-width line)
  - input: input, secret (hidden typing), confirm (y/n, gives true or false)
  - color: color, background (by name: red, bright_blue, gray...), rgb, background_rgb (0-255)
  - style: style (bold, dim, italic, underline, blink, reverse, strike)
  - terminal: clear, cursor (row, column), hide_cursor, show_cursor, title, beep, width, height, terminal
- `math`: abs min max floor ceil round sqrt pow
- `text`: upper lower trim split join replace contains starts ends slice code_of char_of
  - `code_of: "A"` is 65, and `char_of: 65` is `"A"`
- `bytes`: binary data. A bytes value grows, and `b[i]` reads or sets one byte (0-255). `len:` and `for:` work on it.
  - `bytes:` makes an empty one, `bytes: 16` sixteen zeros, `bytes: x` a copy of text, a list or other bytes
  - `add_bytes: b, x` appends a byte, text, a list or bytes
  - `add_int: b, n, size`, `set_int: b, at, n, size`, `get_int: b, at, size` handle little-endian numbers of 1, 2, 4 or 8
    bytes. `get_int` is unsigned for 1, 2 and 4 and signed for 8; 8 bytes that don't fit a 63-bit int are an error.
  - `slice_bytes: b, from, to`, `text_of: b` or `text_of: b, from, to` (a fail value if not UTF-8)
  - `add_hex: b, "4889e2"` appends bytes written as hex pairs
  - `skip_bytes: b, from, set` is the first index at or after `from` whose byte is not in the text `set`; `find_byte: b, from, set` is the first whose byte is. A fourth argument `true` counts bytes of 128 and up as in the set. Both give the length of `b` when nothing qualifies
  - `cut_bytes: b, n` drops everything after the first `n` bytes
  - `read_bytes: path`, `write_bytes: path, b` (also in `storage`)
- `gui`: windows, drawn into each frame. Linux uses X11 (XWayland on Wayland), Windows uses Win32. See `examples/gui.rhy`.
  - window: `window: title, width, height`, `window_open:`, `frame:` (shows what was drawn, reads input, waits for the next
    frame), `close_window:`, `window_title: text`, `window_width:`, `window_height:`
  - drawing: `fill: color`, `rect: x, y, w, h, color`, `circle: x, y, radius, color`, `line: x1, y1, x2, y2, color, thickness`,
    `triangle: x1, y1, x2, y2, x3, y3, color`, `pixel: x, y, color`, `label: x, y, text, color, size`, `text_width: text, size`,
    `screenshot: path` (saves a .bmp)
  - widgets, called every frame: `button: x, y, w, h, text` is true when clicked, `checkbox: x, y, text, on`,
    `slider: x, y, w, value, min, max` and `textbox: x, y, w, text` return the new value
  - more widgets: `switch: x, y, text, on`, `radio: x, y, text, this_choice, chosen`, `dropdown: x, y, w, choices, chosen`,
    `tabs: x, y, w, names, chosen`, `textarea: x, y, w, h, text`, `progress: x, y, w, percent`, `link: x, y, text` (true when
    clicked), `paragraph: x, y, w, text` (wraps), `tooltip: text` (for the thing drawn just before it)
  - layout: between `column: x, y, width` or `row: x, y` and `end_layout:`, widgets place themselves, so leave out x, y and
    the size: `button: "Save"`, `slider: volume, 0, 100`, `textarea: height, text`. Rows and columns nest (`column: width`
    inside a row). `spacer: pixels` adds room. `gap` and `padding` are theme settings. See `examples/app.rhy`.
  - scrolling: everything between `scroll_area: x, y, w, h` and `end_scroll:` is clipped to that box and scrolls
  - shading and pictures: `gradient: x, y, w, h, color, color, "down"` (or `"right"`), `image: x, y, path, w, h` (.png or
    .bmp, the size is optional)
  - time: `animate: name, target, ms` glides to the target and returns the value for this frame, `every: ms` is true once
    each time that long has passed, `delta:` is ms since the last frame, `elapsed:` is ms since the window opened
  - dialogs: `alert: text`, `ask: text` (Yes or No, true for Yes)
  - `resizable:` lets the person resize the window. `window_width:` and `window_height:` follow it.
  - text boxes and text areas support the caret, selecting with the mouse or shift + arrows, and ctrl + A, C, X, V.
    `copy_text: text` and `paste_text:` use the clipboard from code.
  - several windows: `window:` gives back the window's number. `use_window: n` makes drawing and input go to that window,
    `frame:` updates all of them, and `window_open: n` and `close_window: n` take the number.
  - menu bar: `choice= menu: "File", ["Open", "Save", "-", "Quit"]` each frame, one call per menu. It gives the item that
    was just clicked, or `""`. `"-"` is a separator.
  - file pickers: `pick_file:`, `save_file:` and `pick_folder:` show a chooser in the window and give the path, or `""` if
    cancelled. They take an optional starting folder.
  - input: `mouse_x:`, `mouse_y:`, `mouse_down: button`, `clicked: button` (left by default), `scroll:`, `typed:`,
    `key_down: key`, `key_pressed: key` (keys: letters, digits, space, enter, escape, backspace, tab, delete, up, down,
    left, right, shift, ctrl, alt)
  - colors are names like `"green"` or hex like `"#ff8800"`. The color and size of `label:` are optional.
  - `theme: {radius: 12, accent: "purple"}` changes how everything drawn after it looks. `theme: "dark"` and `theme: "light"`
    are ready-made, and `theme:` alone resets. Settings:
    - `font`: the name of an installed TrueType font (`"arial"`, `"open sans"`), a path to a `.ttf`, or `"default"` for the
      built-in pixel font
    - `text_size`, `text_color`
    - `background`, `hover`, `pressed`: button colors. `field`: inside of text boxes and unticked checkboxes
    - `border`, `border_width`, `radius` (corner radius, also for `rect:`)
    - `accent`: sliders, ticked checkboxes, the focused text box. `track`: the empty part of a slider
    - `opacity` (0 to 100), `shadow` (size in pixels, 0 is none)
  - `RHYST_GUI=headless` draws without opening a window, for tests
- `bits`: bit_and bit_or bit_xor bit_not shift_left shift_right, on ints
- `list`: sort reverse range pop keys values has
- `storage`: files and folders. Each gives a fail value if it can't be done.
  - files: read, write (replaces), append, lines, exists, create_file (never replaces), delete_file, read_bytes,
    write_bytes, make_executable
  - folders: list_folder (the names inside, sorted), create_folder (with any missing parents), delete_folder (empty only; `delete_folder: path, true` deletes
    everything inside, without following links)
- `file`: append exists remove lines (older, all but `remove` are also in `storage`)
- `time`: now clock sleep
- `random`: random pick
- `system`: args env exit run_command run_program self_path
  - `code= run_program: "vim", "notes.txt"` runs a program on this terminal and gives its exit code. A list stands for its
    items, so `run_program: "vim", files` passes every name in `files`. `self_path:` is the
    path of the running program.
  - `r= run_command: "git", "status"` runs a program and waits for it. A list stands for its items. No shell is involved: each parameter is one
    argument. Gives `r.code`, `r.output` and `r.error`, or a fail value if the program can't be started.
- `http`: get post
  - `r= get: url` and `r= post: url, body` give `r.status` and `r.body`, or a fail value if the server can't be reached.
    A list, map or record body is sent as JSON; a third parameter sets the content type. Redirects are followed.
  - HTTPS uses `curl` on Linux (it must be installed) and WinHTTP on Windows.
- `json`: to_json parse_json

`use: name` loads `name.rhy` from RhystLib, always: there is no other place libraries are looked up. RhystLib is found from
`RHYST_LIB`, else the folder named in `~/.config/rhyst/lib` (`%APPDATA%\rhyst\lib` on Windows), else `~/Documents/RhystLib`, else the
`RhystLib` folder beside (or one above) the compiler. `rhyst setup [folder]` copies it into place and records the folder. A use of
`.rhy` file or of a path (`u: ./helpers.rhy`) loads that file, relative to the file that names it. The built-in libraries need no file but have one, whose
comment header lists their functions; `use:` takes a comma list. `rhyst build a.rhy b.rhy` makes one program from several files.

## Proofs

`q: ...` (`requires:`) statements are removed from the program and checked at build time by a second run of the compiler (`rhyst proof`), which
builds a program of just the proofs, plus the program's functions and `cst` globals, and runs it. `q: claim`, `q: value, expected` and
`q: n, from, to, claim` (every int in the range, at most 10,000,000) each print a result that the build reads. A wrong claim, or a failure such as
overflow, stops the build with `Rejected line N, output: ...`. Setting `RHYST_NOPROOF=1` skips them.

## The compiler

`bootstrap/` holds the compiler, written in Rhyst. It compiles itself. A first compiler is needed to start from, so
`seed/` holds a built one for each system. `scripts/build.sh` does this:

```sh
seed/rhyst-linux-x86_64 build bootstrap/rhyst.rhy -o stage1     # the seed builds the sources
RHYST_RUNTIME=build/runtime-linux stage1 build bootstrap/rhyst.rhy -o stage2   # onto the runtime just built from runtime/
stage2 build bootstrap/rhyst.rhy -o stage3                       # stage2 and stage3 are identical
```

A compiler takes the runtime from its own executable, so it needs nothing else installed. `RHYST_RUNTIME=file` makes
it use another runtime instead, which is how `scripts/build-windows.sh` makes `rhyst.exe` on Linux. The seeds are
ordinary compilers: when the sources start to use something a seed does not have, such as a new built-in, copy a
freshly built `build/rhyst` over `seed/rhyst-linux-x86_64` (and `build/rhyst.exe` over the Windows one).

## How it works

`bootstrap/lexer.rhy` and `bootstrap/parser.rhy` build the syntax tree. `bootstrap/codegen.rhy` emits x86_64 machine
code directly. `runtime/rt.rs` is a freestanding runtime (no libc) that is prepended to the generated code,
so compiling a program needs no assembler, linker or C compiler. The built-in functions are listed in
`nat:` lines in the library files; the runtime implements them by number.

## Optimizer

Functions that are provably all-int, and loops whose work is all-int (including top-level loops), are compiled by
`bootstrap/ir.rhy`: an IR with basic blocks, live-range renaming, graph-coloring register allocation with move
coalescing, common subexpression elimination, loop-invariant code motion, recursive inlining, accumulator
recursion-to-loop, range analysis, loop unrolling, modulo induction and float-unit divisibility tests.
`bootstrap/native.rhy` holds the exact version of an int function. If optimized code hits overflow, division by
zero or the stack limit, it reruns the call or loop in the exact or generic version, so results and error messages
do not change. This relies on the optimized code having no side effects.

A one-parameter recurrence such as `fib` has its nearest self-call expanded once, so that self-calls with the same
argument are made once and shared.

Two loop shapes get more:

- An outermost loop that only adds non-negative ints to one variable is split across CPU cores, if a timed sample
  says it will run for at least about 15 ms. If any part fails, the loop is rerun in order on one core.
- A loop that is exactly `s= s + k * j % c`, with a constant `c`, is summed with AVX2 when the CPU has it.

## Memory

Text and decimal temporaries that only feed an operator, `print:`, `put:` or `len:` are freed by compiled-in calls
as soon as that operation finishes. Everything else is handled by the GC.

## Not built yet

- Optimization of general code on globals, decimals, text and lists: it is still tagged and checked at runtime.
- Compile-time freeing beyond expression temporaries (variables, lists, maps and records are left to the GC).
- Targets `elf32` and `exe32`: the code generator and runtime are 64-bit only.
- Flags `--release`, `--pgo`, `--small`, `--native`, `--debug`.
- Commands `fmt`, `add`, `remove`, and the REPL.

## Known limits

- Ints are 63-bit (overflow is an error). Decimals are 128-bit.
- `cst` stops reassignment, and binds a deep read-only copy of lists, maps and records.
- Each `spawn:` is an OS thread, and its stack is not reclaimed until the program exits.

## Objects, archives, headers, librhy

Files: `.rhy` source, `.rhh` header (usage comment, `nat:` `alias:` `ext:` `lnk:` lines), `.rho` object, `.rha` archive. `-f rho` writes an object: the
machine code of one program with relocations (kind 1 code address, 2 data address, 3 global slot, 4 call to a name another file defines). `-f rha` writes one object
per source file, bundled. A build links the objects it was given and the archives named by `lnk:` in the headers it loaded, pulling only the members that the
program calls, and runs each pulled object's top-level code first. Calls across objects use the generic entry of a function: nothing is inlined across files.

The runtime comes in two sizes: with the window code (programs that load gui) and without (about 200 KB instead of 445 KB).

`librhy` (RhystLib/librhy.rhh, RhystLib/librhy/*.rhy, built into librhy.rha) is the C library's work written in Rhyst on top of `sys:`, `addr:`, `peek:` and `poke:`:
memory, C strings, characters, numbers, files, printf, processes, time, sockets, DNS, plain http, decimal math (libm, about 10 digits), qsort and bsearch (through `fnp:` and `callp:`),
signals (ignore, default or a Rhyst handler), and locks and semaphores for threads (`cas:` and futex). On Windows it is a second archive, `librhy-windows.rha`, picked automatically for `-f exe64`: the same names, written with `win:` calls to kernel32 and ws2_32. No fork family (`fok exv wtp dp2`) and no `alm` there; signals are Ctrl+C and close.

`win: "dll", "Function", a, b, ...` calls a Windows library function (up to 8 values; gives the whole 64-bit rax, so mask a 32-bit result with `% 4294967296`). `winctl: fnp, ignore` runs a Rhyst function on Ctrl+C. Both are for Windows programs only; `sys:` is for Linux only. Not in it: https (it would need TLS).

Builds are cached: `~/.cache/rhyst` (or RHYST_CACHE) keeps each finished program with the hash of every file it was built from, the files it looked for and did not find, the compiler itself
and the options. A build with the same inputs is a file copy. Set RHYST_NOCACHE=1 to turn it off. Programs under /tmp are not cached.
