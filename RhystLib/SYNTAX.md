# Rhyst syntax

The whole language. Every `rhyst` block is a complete program: save it as `x.rhy` and run `rhyst run x.rhy`.
The functions of each library are listed at the top of that library's file in this folder. Read [READ.md](READ.md) first.

## The idea

Everything hangs off the end of a word. There are no parentheses and no braces around code.

| Written | Means |
|---|---|
| `word` | a variable |
| `word=` | define or update a variable |
| `word:` | call a function; its parameters follow, separated by `,` |
| `word:;` | call a function whose parameters contain other calls |
| `;` | end of a statement, the block goes on |
| `\|` | end of a call's parameters |

Indentation means nothing. `//` starts a comment and ends at the next `//` or the end of the line.

## Short forms

Statements start with a short sign. The long words (`define:` `return:` `if:` ...) still work and mean the same.

| Short | Long | Use |
|---|---|---|
| `@` | `define:` | `@ name, a, b;` |
| `^` | `return:` | `^ a + b` |
| `?` | `if:` | `? cond;` |
| `??` | `elif:` | `?? cond;` |
| `?!` | `else` | `?!;` |
| `#` | `while:` | `# cond;` |
| `##` | `for:` | `## i, 1..5;` or `## x, list;` |
| `~` | `end:` | closes a block |
| `$` | `global` | `$total= 5` |
| `..` | `to` | `1..5` |
| `!` | `not` | `! done` |
| `&&` | `and` | `a && b` |
| `bk` `ct` | `break` `continue` | |
| `u:` | `use:` | `u: console, math` |
| `t:` | `try:` | `x= t:; f: 1` |
| `x:` | `fail:` | `x: "message"` |
| `sp:` | `spawn:` | `sp:; work: box` |
| `mt:` | `match:` | |
| `st:` `en:` | `struct:` `enum:` | |
| `q:` | `requires:` | see Proofs |

`u:` `t:` `x:` `sp:` `mt:` `st:` `en:` `q:` are short forms only where a statement starts or right after `name=`. Anywhere else, such as a map key
`{x: 1}`, they are ordinary names. A `?` `#` `@` `^` `~` `$` `!` outside text is always a sign.

Short function names, available once the library is used: `p` print, `pu` put, `er` error, `in` input, `l` len, `a` push, `tx` text,
`nu` number, `ty` type, `ch` channel, `sn` send, `rc` receive, `rd` read, `wr` write, `ab` abs, `mn` min, `mx` max, `fl` floor,
`ce` ceil, `ro` round, `sq` sqrt, `pw` pow, `up` upper, `lo` lower, `tr` trim, `sv` split, `jn` join, `rp` replace, `ci` contains,
`sw` starts, `ew` ends, `sc` slice, `co` code_of, `cf` char_of, `so` sort, `rv` reverse, `rg` range, `pp` pop, `ks` keys,
`vs` values, `ck` clock, `zz` sleep. A function you define with the same name wins.

## Program layout

Statements at the top level run from top to bottom. Functions, structs and enums can come before or after the code that uses them.

```rhyst
u: console
p: "Hello, World!"
```

## Values

| Type | Examples | Notes |
|---|---|---|
| int | `42` `-7` | 63-bit. Overflow is an error. |
| decimal | `3.14` | 128-bit exact: `0.1 + 0.2` is `0.3`. |
| text | `"hi"` | One line. Escapes: `\n` `\t` `\r` `\"` `\\` |
| bool | `true` `false` | |
| none | `none` | no value |
| list | `[1, 2, 3]` | |
| map | `{name: "Ana", age: 30}` | keys are plain words |

```rhyst
u: console
p:; ty: 42
p: 0.1 + 0.2
p: "a \"quoted\" word"
```

## Variables

`name= value` defines and updates. The `=` touches the name. After the value, flags separated by commas:
`dyn` any type (default), `stc` keeps the type of its first value, `var` can change (default), `cst` cannot change
(lists, maps and structs become read-only).

```rhyst
u: console
score= 10
score= score + 5
limit= 100, cst
count= 1, stc
p: score, " ", limit, " ", count
```

## Operators

`+ - * / %`, unary `-`, `&` joins into text, `== != < <= > >=`, `!` (not), `&&` (and), `or`, `xor`.
Strongest to weakest: `-x`, `* / %`, `+ -`, `&`, comparisons, `!`, `&&`, `or xor`. There is no grouping:
put the part that goes first in a variable.

```rhyst
u: console
sum= 2 + 3
p: sum * 4
p: "total: " & 2 + 3
```

## Calling functions

`name: a, b, c`. Parameters end at `|`, `;` or the end of the line. A call that is the last parameter needs nothing special and takes the rest of the line: `p: mx: 3, mn: 9, 5` is `p: (mx: 3, (mn: 9, 5))`. If a call is not last, the outer call takes `:;` and the parameters end at `|`. Careful in conditions: `if: len: x == 0` is `len: (x == 0)`; put the call in a variable first.
A `|` closes the innermost open call, so the outer call can go on. A call with no parameters needs `|` unless it ends the line.

```rhyst
u: console, math
p:; mx: 3, 9
p:; "bigger: ", mx: 3, 9 | , "!"
p:; mx:; 1, mn: 8, 5
```

`p:` prints all its parameters joined with nothing between them, so write the spaces yourself.

## Blocks

`@ ? ?? ?! # ## mt: st: en:` open a block. Three rules:

1. A statement ending in `;` means the block goes on.
2. A statement **without** `;` is the last of the block.
3. `~` closes a block explicitly. After a nested block closed with `~`, the outer block is still open.

```rhyst
u: console
## i, 1..3;
  ? i == 2;
    p: "two"
  ~
  p: i
```

A block fits on one line: `? x == 1; p: "yes"; ~`

## Conditions and loops

```rhyst
u: console
n= 7
? n < 0;
  p: "negative";
?? n == 0;
  p: "zero";
?!;
  p: "positive";
~
## fruit, ["apple", "mango"];
  p: fruit;
~
k= 0
# true;
  k= k + 1;
  ? k == 2;
    ct
  ~
  ? k > 4;
    bk
  ~
  p: k;
~
```

`## i, 1..5;` includes both ends. `## x, list;` walks a list, and a map walks its keys.

## Functions

`@ name, params;` then the body. `^ value` returns; a function that never returns gives `none`.
Inside a function `x=` is local; read globals freely and write one with `$`.

```rhyst
u: console
total= 0
@ add, a, b;
^ a + b
@ bump, n;
$total= total + n
bump: 5
bump: 2
p:; add: 3, 5
p: total
```

## Lists and maps

Indexes start at 0. `l:` length, `a:` push; `so: pp: rv: rg: ks: vs:` and `has:` are in `list`.
Map keys are read and set with `.name` or `["name"]`; a missing key is `none`.

```rhyst
u: console, list
nums= [10, 20, 30]
nums[0]= 99
a: nums, 40
p:; nums, " ", l: nums |
user= {name: "Ana", age: 30}
user.age= 31
user["city"]= "Cebu"
p: user.name, " ", user["city"], " ", user["none_here"]
grid= [[1, 2], [3, 4]]
p: grid[1][0]
```

## Structs

`st: name;` declares fields with defaults. Call the name with values in field order.

```rhyst
u: console
st: point;
x= 0;
y= 0
~
a= point: 3, 4
b= point: 3
a.x= 10
p: a.x, " ", a.y, " ", b.y
```

## Enums and match

A variant can carry fields. Make one with `enum.variant`; take it apart with `mt:`, which needs an arm for every variant.

```rhyst
u: console
en: shape;
circle: radius;
rect: w, h;
dot
~
@ area, s;
mt: s;
  circle: r;
    ^ r * r * 3;
  rect: w, h;
    ^ w * h;
  dot;
    ^ 0
p:; area:; shape.circle: 2
p:; area:; shape.rect: 3, 4
```

`none` can be matched with `some: v;` and `none;` arms.

## Errors

Operations that can fail give a fail value. `mt:` it with `ok: v;` and `fail: why;` arms, `t:` it (value on success, otherwise the function returns the failure), or make one with `x: "message"`.
A call used as a statement that fails stops the program with its message.

```rhyst
u: console
@ half, n;
? n % 2 != 0;
  x: "not even";
~
^ n / 2
@ quarter, n;
h= t:; half: n;
q= t:; half: h;
^ q
mt:; quarter: 12;
  ok: v;
    p: "ok ", v;
  fail: why;
    p: "failed: ", why;
~
mt:; quarter: 6;
  ok: v;
    p: "ok ", v;
  fail: why;
    p: "failed: ", why;
~
```

## Tasks

`sp:; f: args` runs `f` on another thread. Tasks talk through channels: `ch:` makes one, `sn:` puts a value in, `rc:` waits for one.
A spawned function may only read `cst` globals.

```rhyst
u: console
@ square, box, n;
sn:; box, n * n
box= ch: |
sp:; square: box, 7
p:; rc: box
```

## Libraries and files

`u: console, math` enables built-in libraries and loads libraries from RhystLib (the folder this file is in). A name with no folder is
looked up in RhystLib only: `u: mylib` loads `RhystLib/mylib.rhy`. A path, or a name ending in `.rhy`, is a file next to the program:
`u: ./helpers.rhy`, `u: parts/ui.rhy`. Each library file starts with comment lines that list its functions.

Several files make one program: `rhyst build a.rhy b.rhy -o app`. Top-level code runs file by file, in the order given.

A library is a header `name.rhh` (comment lines, then `nat: name, op, least, most`, `alias: short, name`, `ext: name, count`, `lnk: archive`) and optionally
code `name.rhy`. `rhyst build a.rhy -rho` writes `a.rho`, the compiled code with the places still open where it calls other files. `rhyst build a.rhy b.rhy -rha -o x.rha`
makes an archive. `rhyst build main.rhy x.rha -o app` links: only the archive members that `main.rhy` calls (through `ext:` functions) are added.

Seven calls compile to machine instructions and let a library be written in Rhyst: `sys: n, a, b, c, d, e, f` (Linux system call, gives the result),
`addr: bytes` (where the data starts), `peek: address, size` and `poke: address, size, value` (size is 1, 2, 4 or 8, written as a number),
`fnp: name` (the address of a function written in the same file), `callp:; address, a, b |` (calls it) `win: "dll", "Function", a, ...` and `winctl:` (Windows programs only: call Windows libraries) and `cas: address, old, new` (puts new at address if it holds old, in one step, and gives what was there).

## Proofs: requires

`q:` checks a claim when the program is built, and costs nothing when it runs. If a claim is wrong, the build stops with
`Rejected line N, output: what the proof computed`. Proofs run only functions: top-level code does not run, except `cst` assignments.

| Form | Proves |
|---|---|
| `q:; f: 5 \| , 120` | `f: 5` gives exactly `120` |
| `q:; f: 3 \| == 6` | the claim is true |
| `q:; n, 1, 10, f: n \| > 0` | the claim is true for every `n` from 1 to 10 |

The last form proves the claim for all ints in the range by checking each one, so it is a proof for that range only. A range may have up to 10,000,000 values.
A failure inside a proof, such as `integer overflow`, is a rejection with that message.

```rhyst
u: console
@ fact, n;
? n < 2;
  ^ 1;
~
rest= fact: n - 1;
^ n * rest
q:; fact: 5 | , 120
q:; n, 1, 20, fact: n | >= n
p:; fact: 10
```

## Reserved

Statement signs and short words in the tables above, the flags `dyn stc var cst`, `true false none`, `or xor`, and `ok fail some`.
Do not define functions named like a short form (`u` `t` `x` `sp` `mt` `st` `en` `q`).

## Common mistakes

| Wrong | Right | Why |
|---|---|---|
| `x = 5` | `x= 5` | `=` touches the name |
| `? x= 5;` | `? x == 5;` | `==` compares |
| `p: l: v` | `p:; l: v` | a call in the parameters needs `:;` |
| `p:; l: v, "x"` | `p:; l: v \| , "x"` | without `\|`, `"x"` belongs to `l:` |
| `a= f:; p: a` | `a= f: \|; p: a` | an empty call before `;` needs `\|` |
| `2 * (a + b)` | `s= a + b` then `2 * s` | no parentheses |
| two statements in a block, first without `;` | end the first with `;` | no `;` means last of the block |
| `p: "a", x` expecting a space | `p: "a ", x` | `p:` adds nothing between parameters |
