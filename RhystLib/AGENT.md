# Rhyst for AI agents

Read this first. It is short on purpose. Full guides: READ.md and SYNTAX.md in this folder (`rhyst libdir`).

## Loop

1. Write the program. 2. `rhyst check --json x.rhy` (errors as JSON with a stable `code`, `line`, `source`, `fix`). 3. `rhyst run --timeout 10 --no-net x.rhy`. 4. `rhyst test --json`.

Commands made for tools: `check --json`, `symbols x.rhy` (functions with params and lines), `doc name` (which library, usage, argument counts; it also finds short names like `sw` and suggests `did_you_mean`), `fmt [--check] x.rhy`, `test --json [dir]`, `mcp` (all of these as MCP tools over stdio).
`--json` works on any command. `rhyst mcp` tools: rhyst_check, rhyst_run, rhyst_symbols, rhyst_doc, rhyst_fmt, rhyst_test.

## Syntax in 10 lines

```
u: console, math          // libraries first: u: name. A function from a library you did not name is error E011 //
define: area, w, h;       // functions: define: name, params; ... end:   (indentation means nothing) //
  return: w * h
end:
x= area: 3, 4             // x= sets a variable; name: a, b calls a function. No parentheses anywhere //
p: "area is ", x          // p: prints and adds a newline //
if: x > 10; p: "big"; end:
for: i, 1 to 5; p: i; end:    // also: for: item, list;  while: cond;  break;  continue; //
list= [1, 2]             // lists and maps; push: list, 3 adds; list[0] and map.a read //
map= {a: 1}
push: list, 3
p: list[0], map.a
```

## Things that go wrong

- **No parentheses.** Never write `f(x)` or `(a + b) * c`. Use a variable: `t= a + b` then `t * c`.
- **A call as the last parameter takes the rest of the line**: `p: max: 3, 5` works. A call that is not last needs `:;` and `|`: `p:; max: 3, 5 |, " units"`.
- **In conditions use a variable**: `n= len: list` then `if: n == 0`. `if: len: list == 0` means `len: (list == 0)`.
- `/` gives a decimal when the division is not exact (`7 / 2` is `3.5`). Whole-number division is `dvd: a, b` (library librhy: `u: librhy`).
- Ints are 63 bits and overflow is an error. Decimals are exact (`0.1 + 0.2` is `0.3`).
- Text is one line. Escapes `\n \t \" \\`. Use `/` in file paths: a backslash starts an escape.
- Globals: inside a function write `global NAME= value`. Without `global` a name is local.
- Reserved: `ext nat alias lnk` as names. `u:` `t:` `x:` `q:` are short forms of use/try/fail/requires only at the start of a statement.
- Indexing past the end is an error with the line: `index 9 is outside 4 bytes`.
- `rhyst --json run x.rhy` (Linux) prints a run-time error as JSON too: `{"error":true,"runtime":true,"message","file","line","source"}`. `sort:` and `reverse:` change the list you give them (and give it back). `split: s, ""` gives the characters.
- Compact signs `@ ? ?? ## ~ ^ $` exist; prefer the long words (`define: if: for: end: return: global`), which `rhyst fmt` can format.

## Proofs (use them to state what the code must do)

`q: claim` or `q: value, expected` or `q: n, from, to, claim` is checked when the program is built. A wrong claim is a build error (`E040`) with the value it got. Put proofs next to the functions they check:

```
define: fact, n;
  if: n < 2; return: 1; end:
  rest= fact: n - 1;
  return: n * rest
end:
q:; fact: 5 |, 120
q:; n, 1, 10, fact: n | >= n
```

## Tests

```
u: console, test
same: 2 + 2, 4, "add"
check: 1 < 2, "order"
finish: |
```
Name the file `x_test.rhy`. `rhyst test --json` gives `{"tests":[{"file","ok","code","output","error"}],"passed","failed"}`.

## Errors you can match on

E010 unknown function (has a suggestion) · E011 library not used (fix: add `u: lib`) · E012 unknown function, no suggestion · E020 call placement (older) · E030 text not closed · E031 int too big · E032 unexpected character · E040 proof failed · E050 command needs a .rhy file · E000 anything else. Runtime errors print the message and the line.

## Limits and safety

`rhyst run --timeout N --no-net x.rhy` (Linux): stops the program after N seconds (exit 142) and makes network calls fail. Programs can still read and write files: run untrusted code in a container.
