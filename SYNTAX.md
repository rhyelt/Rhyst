# Rhyst syntax

The complete syntax of Rhyst. Every block marked `rhyst` below is a whole program: save it as `x.rhy` and run it with
`rhyst run x.rhy`. For what each library function does, see [SPEC.md](SPEC.md#libraries).

- [The four symbols](#the-four-symbols)
- [Program layout](#program-layout)
- [Comments](#comments)
- [Values](#values)
- [Variables](#variables)
- [Operators](#operators)
- [Calling functions](#calling-functions)
- [Printing](#printing)
- [Blocks](#blocks)
- [Conditions](#conditions)
- [Loops](#loops)
- [Defining functions](#defining-functions)
- [Scope](#scope)
- [Lists](#lists)
- [Maps](#maps)
- [Structs](#structs)
- [Enums and match](#enums-and-match)
- [none](#none)
- [Errors](#errors)
- [Tasks and channels](#tasks-and-channels)
- [Libraries and other files](#libraries-and-other-files)
- [Reserved words](#reserved-words)
- [Common mistakes](#common-mistakes)

## The four symbols

Most of the syntax is what is attached to the end of a word.

| You write | It means |
|---|---|
| `word` | a variable or a keyword |
| `word=` | define or update a variable |
| `word:` | call a function; the parameters follow |
| `word:;` | call a function whose parameters contain other calls |

And two that end things:

| You write | It means |
|---|---|
| `;` | end of a statement, and the block continues |
| `\|` | end of a call's parameters |

There are no parentheses and no braces around code.

## Program layout

Statements at the top level run from top to bottom. `run:` and `end:` can wrap them, but are optional.
Functions, structs and enums can be defined before or after the code that uses them.

```rhyst
use: console.rhl

run:
print: "Hello, World!"
end:
```

This is the same program:

```rhyst
use: console.rhl
print: "Hello, World!"
```

Source files end in `.rhy`. Libraries end in `.rhl`. Indentation has no meaning.

## Comments

```rhyst
use: console.rhl
// a comment to the end of the line
x= 5 // a comment after code
// a comment closed early // print: x
```

A comment starts at `//` and ends at the next `//` or at the end of the line, whichever comes first.
`//` inside text is just text: `"https://example.com"` is fine.

## Values

| Type | Examples | Notes |
|---|---|---|
| int | `42`, `-7` | 63-bit. Overflow is an error. |
| decimal | `3.14`, `0.1` | 128-bit, exact: `0.1 + 0.2` is `0.3`. |
| text | `"hello"` | Double quotes, on one line. |
| bool | `true`, `false` | |
| none | `none` | No value. |
| list | `[1, 2, 3]` | See [Lists](#lists). |
| map | `{name: "Ana", age: 30}` | See [Maps](#maps). |

Escapes in text: `\n` new line, `\t` tab, `\r` carriage return, `\"` quote, `\\` backslash.

`type:` gives the name of a value's type.

```rhyst
use: console.rhl
print:; type: 42
print:; type: 3.14
print:; type: "hi"
print: 0.1 + 0.2
print: "a \"quoted\" word\non two lines"
```

## Variables

Attach `=` to the name. The same form defines and updates.

```rhyst
use: console.rhl
score= 10
score= score + 5
print: score
```

The `=` must touch the name: `score= 10`, not `score = 10`.

After the value you can add flags, separated by commas:

| Flag | Meaning |
|---|---|
| `dyn` | the variable can hold any type (default) |
| `stc` | the variable keeps the type of its first value |
| `var` | the value can change (default) |
| `cst` | the value can't change. Lists, maps and structs become read-only. |

```rhyst
use: console.rhl
anything= 5
anything= "now text"

count= 1, stc
count= 2

limit= 100, cst
both= 7, stc, cst
print: anything, count, limit, both
```

## Operators

| Operator | Meaning |
|---|---|
| `+` `-` `*` `/` `%` | add, subtract, multiply, divide, remainder |
| `-x` | negative |
| `&` | join into text |
| `==` `!=` `<` `<=` `>` `>=` | compare |
| `not` | logical not |
| `and` | logical and, stops early if the left side is false |
| `or` | logical or, stops early if the left side is true |
| `xor` | logical exclusive or |

From strongest to weakest:

1. `-x`
2. `*` `/` `%`
3. `+` `-`
4. `&`
5. `==` `!=` `<` `<=` `>` `>=`
6. `not`
7. `and`
8. `or` `xor`

There are no parentheses for grouping. Use a variable for the part that must happen first:

```rhyst
use: console.rhl
// (2 + 3) * 4
sum= 2 + 3
print: sum * 4

age= 20
banned= false
print: age >= 18 and not banned
print: "total: " & 2 + 3
```

## Calling functions

Put `:` after the name, then the parameters separated by commas.

```rhyst
use: console.rhl
use: math.rhl
x= max: 3, 9
print: x
```

Parameters end at `|`, at `;`, or at the end of the line.

If any parameter contains a call, the outer call takes `:;` instead of `:`. A `|` closes the innermost call that
is still open, so the outer call can go on with more parameters.

```rhyst
use: console.rhl
use: math.rhl
print:; max: 3, 9
print:; "bigger:", max: 3, 9 | , "done"
print:; max:; 1, min: 8, 5
```

A call with no parameters needs nothing after the `:` when it is the last thing on the line. Anywhere else,
close it with `|`.

```rhyst
use: console.rhl
define: greeting;
return: "hi"

a= greeting:
b= greeting: |; print: a, b
```

## Printing

`print:` is in `console.rhl`. Several parameters print on one line, joined with nothing between them, so add the spaces yourself: `print: "Output ", a`. `&` builds the line the same way.

```rhyst
use: console.rhl
name= "Ana"
print: "Hello", name, 1 + 2
print: "Hello " & name
```

Output:

```
Hello, Ana, 3
Hello Ana
```

## Blocks

`if:`, `elif:`, `else`, `while:`, `for:`, `match:`, `define:`, `struct:`, `enum:` and `run:` open a block.
Three rules decide where it ends:

1. A statement ending in `;` means the block continues.
2. A statement **without** `;` is the last one in the block.
3. `end:` closes a block explicitly. After a nested block closed with `end:`, the outer block is still open.

```rhyst
use: console.rhl
if: true;
print: "one";
print: "two";
print: "three, and the block ends here"
print: "outside the block"
```

Without `end:`, a nested block that finishes also finishes the block around it. Use `end:` when the outer block
has more to do:

```rhyst
use: console.rhl
for: i, 1 to 3;
  if: i == 2;
    print: "two!"
  end:
  print: i
```

A block can be written on one line:

```rhyst
use: console.rhl
x= 1
if: x == 1; print: "yes"; end:
```

## Conditions

```rhyst
use: console.rhl
n= 7
if: n < 0;
  print: "negative";
elif: n == 0;
  print: "zero";
else;
  print: "positive";
end:
```

`else` is a keyword with no colon. The branch before an `elif:` or `else` ends its statements with `;`.

## Loops

`for:` over a range. Both ends are included.

```rhyst
use: console.rhl
for: i, 1 to 5;
  print: i
```

`for:` over the items of a list:

```rhyst
use: console.rhl
for: fruit, ["apple", "mango"];
  print: fruit
```

`while:` runs as long as the condition is true. `break` leaves a loop and `continue` skips to the next pass.
Both are keywords with no colon.

```rhyst
use: console.rhl
n= 0
while: true;
  n= n + 1;
  if: n == 2;
    continue
  end:
  if: n > 4;
    break
  end:
  print: n;
end:
```

## Defining functions

`define:`, the name, then the parameter names. `return:` gives back a value; a function that never returns one gives `none`.

```rhyst
use: console.rhl

define: add, a, b;
return: a + b

define: factorial, n;
if: n < 2;
  return: 1;
end:
rest= factorial:; n - 1;
return: n * rest

print:; add: 3, 5
print:; factorial: 5
```

A function without parameters is just `define: name;`.

## Scope

Inside a function, `x=` makes a local variable. Globals can be read. To change one, write `global` before it.

```rhyst
use: console.rhl
total= 0

define: add_to_total, n;
global total= total + n

add_to_total: 5
add_to_total: 2
print: total
```

## Lists

Indexes start at 0. `len:` and `push:` are always available; `sort:`, `pop:` and more are in `list.rhl`.

```rhyst
use: console.rhl
nums= [10, 20, 30]
nums[0]= 99
push: nums, 40
print: nums
print: nums[1]
print:; len: nums

grid= [[1, 2], [3, 4]]
print: grid[1][0]
```

A list or map literal can span several lines.

## Maps

Keys are written like `name: value`. Read and set them with `.name` or `["name"]`. A missing key gives `none`.

```rhyst
use: console.rhl
user= {name: "Ana", age: 30}
user.age= 31
user["city"]= "Cebu"
print: user.name, user.age, user["city"]
print: user["missing"]
```

## Structs

`struct:` declares fields with their default values. Call the struct's name to make one, giving values in field order.
Fields you leave out keep their default.

```rhyst
use: console.rhl

struct: point;
x= 0;
y= 0
end:

p= point: 3, 4
q= point: 3
p.x= 10
print: p.x, p.y, q.y
```

## Enums and match

An enum is a set of variants. A variant can carry values: give it `:` and the names of its fields.
Make one with `enum_name.variant`, and take it apart with `match:`. A `match:` must have an arm for every variant.

```rhyst
use: console.rhl

enum: shape;
circle: radius;
rect: w, h;
dot
end:

define: area, s;
match: s;
  circle: r;
    return: r * r * 3;
  rect: w, h;
    return: w * h;
  dot;
    return: 0

print:; area:; shape.circle: 2
print:; area:; shape.rect: 3, 4
print:; area: shape.dot
```

## none

`none` means no value. Compare with `==`, or use `match:` with `some:` and `none` arms.

```rhyst
use: console.rhl
m= {a: 1}
found= m["b"]
if: found == none;
  print: "nothing there";
end:

match: m["a"];
  some: v;
    print: "got", v;
  none;
    print: "nothing";
end:
```

## Errors

An operation that can fail gives a fail value. There are no exceptions. You can do three things with one:

- `match:` on it, with `ok:` and `fail:` arms
- `try:` it, which gives the value on success and returns the failure from the current function otherwise
- create your own with `fail: "message"`

A call used as a statement that fails, with nobody looking at the result, stops the program with the message.

```rhyst
use: console.rhl

define: half, n;
if: n % 2 != 0;
  fail: "not even";
end:
return: n / 2

define: quarter, n;
h= try:; half: n;
q= try:; half: h;
return: q

match:; quarter: 12;
  ok: v;
    print: "ok", v;
  fail: why;
    print: "failed:", why;
end:

match:; quarter: 6;
  ok: v;
    print: "ok", v;
  fail: why;
    print: "failed:", why;
end:
```

## Tasks and channels

`spawn:; f: args` runs `f` on another thread. Tasks talk through a channel: `channel:` makes one, `send:` puts a value in
and `receive:` waits for one. A spawned function can only read globals that are `cst`; pass it what it needs.

```rhyst
use: console.rhl

define: square, box, n;
send:; box, n * n

box= channel:
spawn:; square: box, 7
print:; receive: box
```

## Libraries and other files

`use:` at the top of a file enables a built-in library or loads another file.

```
use: console.rhl     // a built-in library
use: helpers.rhl     // helpers.rhl from the same folder as this file
```

The built-in libraries:

| Library | For |
|---|---|
| `standard` | `len` `push` `text` `number` `type` `read` `write` `channel` `send` `receive`. Always on. |
| `console` | printing, input, colors, terminal control |
| `math` | `abs` `min` `max` `floor` `ceil` `round` `sqrt` `pow` |
| `text` | `upper` `lower` `trim` `split` `join` `replace` `contains` `starts` `ends` `slice` |
| `list` | `sort` `reverse` `range` `pop` `keys` `values` `has` |
| `bytes` | binary data |
| `bits` | bitwise operations on ints |
| `storage` | files and folders |
| `file` | older file functions |
| `time` | `now` `clock` `sleep` |
| `random` | `random` `pick` |
| `system` | arguments, environment, exit, running programs |
| `http` | `get` `post` |
| `json` | `to_json` `parse_json` |
| `gui` | windows, drawing, widgets |

All functions of each are listed in [SPEC.md](SPEC.md#libraries).

## Reserved words

- Keywords: `to` `else` `break` `continue` `global` `and` `or` `xor` `not` `true` `false` `none`
- Flags: `dyn` `stc` `var` `cst`
- Built-in forms: `use:` `define:` `struct:` `enum:` `run:` `end:` `if:` `elif:` `while:` `for:` `match:` `return:` `try:` `fail:` `spawn:`

## Common mistakes

| Wrong | Right | Why |
|---|---|---|
| `x = 5` | `x= 5` | `=` attaches to the name. |
| `if: x= 5;` | `if: x == 5;` | `=` assigns, `==` compares. |
| `print: len: l` | `print:; len: l` | A call inside the parameters needs `:;`. |
| `print:; len: l, "items"` | `print:; len: l \| , "items"` | Without `\|`, `"items"` is a parameter of `len:`. |
| `a= f:; print: a` | `a= f: \|; print: a` | `:;` starts a call with nested calls. An empty call before `;` needs `\|`. |
| `2 * (a + b)` | `s= a + b` then `2 * s` | There are no parentheses. |
| `print: "a"` then `print: "b"` in a block | `print: "a";` then `print: "b"` | A statement without `;` is the last one in its block. |
