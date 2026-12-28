use std::{fs, process::Command};

/// The compiler under test. RHYST_BIN points it at another build, such as a release binary.
fn rhyst() -> String {
    // Tests do not fill the build cache of whoever runs them. The cache test turns it back on.
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::env::set_var("RHYST_NOCACHE", "1");
        // A compiler that was copied out of the repo has no library folder beside it.
        if std::env::var_os("RHYST_LIB").is_none() {
            std::env::set_var("RHYST_LIB", std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("RhystLib"));
        }
    });
    std::env::var("RHYST_BIN").unwrap_or_else(|_| format!("{}/build/rhyst{}", env!("CARGO_MANIFEST_DIR"), std::env::consts::EXE_SUFFIX))
}

/// True when a Windows build is being tested on Linux, where links and permission bits are Linux's.
#[cfg_attr(not(unix), allow(dead_code))]
fn under_wine() -> bool {
    rhyst().contains("wine")
}

/// True when the compiler under test makes programs for Windows: wine on Linux, or a real Windows machine.
fn windows_compiler() -> bool {
    under_wine() || cfg!(windows)
}

fn run(path: &str) -> (bool, String, String) {
    let o = Command::new(rhyst()).args(["run", path]).output().unwrap();
    (o.status.success(), String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap())
}

fn example(name: &str) {
    let (ok, out, err) = run(&format!("examples/{name}.rhy"));
    assert!(ok, "{err}");
    assert_eq!(out, fs::read_to_string(format!("tests/{name}.out")).unwrap());
}

macro_rules! examples {
    ($($name:ident)*) => { $( #[test] fn $name() { example(stringify!($name)) } )* };
}
examples!(console hello add fizzbuzz syntax shapes money workers errors collections gc storage);

#[test]
fn libraries() {
    let (ok, out, err) = run("examples/libraries.rhy");
    assert!(ok, "{err}");
    assert!(out.contains(r#"{"lang":"rhyst","v":[1,2.5,true,null]}"#));
}

fn fails(name: &str, src: &str, message: &str) {
    let path = std::env::temp_dir().join(format!("rhyst-{}-{name}.rhy", std::process::id()));
    fs::write(&path, format!("use: console.rhl\n{src}")).unwrap();
    let (ok, _, err) = run(path.to_str().unwrap());
    let _ = fs::remove_file(&path);
    assert!(!ok && err.contains(message), "wanted '{message}', got: {err}");
}

macro_rules! failures {
    ($($name:ident: $src:expr => $msg:expr;)*) => { $( #[test] fn $name() { fails(stringify!($name), $src, $msg) } )* };
}
failures! {
    literal_too_big: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nprint: 170141183460469231731687303715884105727.0 * 2" => "too big for an int";
    range_too_long: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nprint:; len:; range: 1, 4000000000000" => "a list can't be that long";
    fail_cause_in_len: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nuse: storage.rhl\nx= read: \"/rhyst-nope/missing.txt\"\nprint:; len: x" => "unhandled fail: can't read /rhyst-nope/missing.txt: there is no such file or folder";
    fail_cause_in_index: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nx= number: \"abc\"\nprint: x[0]" => "unhandled fail: 'abc' is not a number";
    fail_cause_in_loop: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nfor: x, parse_json: \"{\";\nprint: x" => "unhandled fail: invalid json";
    did_you_mean_function: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nprnt: 1" => "Did you mean print: ?";
    did_you_mean_own_function: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\ndefine: greet;\nreturn: 1\n\nprint:; geret:" => "Did you mean greet: ?";
    did_you_mean_variable: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\ncount= 1\nprint: coutn" => "Did you mean count?";
    did_you_mean_library: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nuse: maths.rhl\nprint: 1" => "Did you mean math.rhh?";
    parameter_range: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nb= bytes: 1, 2" => "bytes: takes 0 to 1 parameters, got 2";
    byte_out_of_range: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nb= bytes: [1]\nb[0]= 300" => "a byte is a number from 0 to 255, got 300";
    bytes_index_outside: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nb= bytes: [1]\nprint: b[4]" => "index 4 is outside 1 bytes";
    int_does_not_fit: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nb= bytes:\nadd_int: b, 70000, 2" => "70000 doesn't fit in 2 bytes";
    bytes_cst: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nb= bytes: [1], cst\nb[0]= 2" => "this bytes is cst";
    shift_overflow: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nprint:; shift_left: 1, 62" => "integer overflow";
    constant: "x= 1, cst\nx= 2" => "is cst and can't be changed";
    static_type: "x= 1, stc\nx= \"a\"" => "it can't become text";
    missing_arm: "enum: S;\nA;\nB\n\ns= S.A\nmatch: s;\nA; print: 1" => "doesn't handle B";
    missing_none: "x= 1\nmatch: x;\nsome: v; print: v" => "doesn't handle none";
    shared_var: "n= 1\ndefine: f;\nprint: n\n\nspawn:; f:" => "uses the global 'n'";
    overflow: "x= 4611686018427387903\nprint: x + 1" => "integer overflow";
    divide_by_zero: "print: 1 / 0" => "division by zero";
    out_of_bounds: "x= [1]\nprint: x[5]" => "outside a list";
    unhandled_failure: "define: f;\nfail: \"boom\"\n\nf:" => "unhandled fail: boom";
    deadlock: "b= channel:\nprint:; receive: b" => "deadlock";
    infinite_recursion: "define: f;\nreturn:; f:\n\nf:" => "stack overflow";
    missing_library: "print:; sqrt: 4" => "Add  u: math  at the top";
    unknown_function: "nope: 1" => "no function called 'nope'";
    unclosed_text: "print: \"abc" => "missing its closing";
}

failures! {
    cst_record_field: "struct: P;\nx= 1\n\np= P: |, cst\np.x= 2" => "this record is cst and can't be changed";
    cst_record_in_list: "struct: P;\nx= 1\n\nl= [P:], cst\np= l[0]\np.x= 2" => "this record is cst and can't be changed";
    cst_list_in_record: "struct: P;\nx= [1]\n\np= P: |, cst\npush: p.x, 2" => "this list is cst and can't be changed";
    cst_for_range: "x= 100, cst\nfor: x, 1 to 3;\nprint: x" => "'x' is cst and can't be changed";
    cst_for_list: "x= 100, cst\nfor: x, [1, 2];\nprint: x" => "'x' is cst and can't be changed";
    cst_for_local: "define: f;\nx= 1, cst;\nfor: x, 1 to 3;\nprint: x\n\nf:" => "'x' is cst and can't be changed";
    cst_match_binding: "v= 5, cst\nx= 1\nmatch: x;\nsome: v; print: v;\nnone; print: 0" => "'v' is cst and can't be changed";
    cst_list_push: "x= [1], cst\npush: x, 2" => "this list is cst and can't be changed";
    cst_list_pop: "use: list.rhl\nx= [1], cst\npop: x" => "this list is cst and can't be changed";
    cst_empty_list_pop: "use: list.rhl\nx= [], cst\npop: x" => "this list is cst and can't be changed";
    cst_list_set: "x= [1], cst\nx[0]= 2" => "this list is cst and can't be changed";
    cst_map_index: "x= {a: 1}, cst\nx[\"b\"]= 2" => "this map is cst and can't be changed";
    cst_map_field: "x= {a: 1}, cst\nx.a= 2" => "this map is cst and can't be changed";
    cst_nested_list: "x= [[1]], cst\npush: x[0], 2" => "this list is cst and can't be changed";
    cst_nested_map: "x= {a: [{b: 1}]}, cst\ny= x.a[0]\ny.b= 2" => "this map is cst and can't be changed";
    cst_alias: "x= [1], cst\ny= x\npush: y, 2" => "this list is cst and can't be changed";
    cst_parameter: "define: f, l;\npush: l, 2\n\nx= [1], cst\nf: x" => "this list is cst and can't be changed";
    cst_local: "define: f;\nl= [1], cst;\npush: l, 2\n\nf:" => "this list is cst and can't be changed";
    cst_stc: "x= [1], stc, cst\npush: x, 2" => "this list is cst and can't be changed";
    cst_through_channel: "b= channel:\nx= [1], cst\nsend: b, x\ny= receive: b\npush: y, 2" => "this list is cst and can't be changed";
}

fn prints(name: &str, src: &str, expected: &str) {
    let path = std::env::temp_dir().join(format!("rhyst-{}-{name}.rhy", std::process::id()));
    fs::write(&path, format!("use: console.rhl\n{src}")).unwrap();
    let (ok, out, err) = run(path.to_str().unwrap());
    let _ = fs::remove_file(&path);
    assert!(ok, "{err}");
    assert_eq!(out, expected);
}

macro_rules! outputs {
    ($($name:ident: $src:expr => $out:expr;)*) => { $( #[test] fn $name() { prints(stringify!($name), $src, $out) } )* };
}
failures! {
    ir_bails_to_exact_error: "define: f, n;\nif: n < 1; return: 2305843009213693951; end:\nreturn:; 2305843009213693951 + f:; n - 1\n\nprint:; f: 5" => "integer overflow";
    int_add_overflow: "define: f, n;\nreturn: n + 1\n\nprint:; f: 4611686018427387903" => "integer overflow";
    int_sub_overflow: "define: f, n;\nreturn: n - 2\n\nprint:; f: -4611686018427387903" => "integer overflow";
    int_mul_overflow: "define: f, n;\nreturn: n * n\n\nprint:; f: 3000000000" => "integer overflow";
    int_mod_zero: "define: f, a, b;\nreturn: a % b\n\nprint:; f: 5, 0" => "division by zero";
    int_recursion: "define: f, n;\nreturn:; f:; n + 1\n\nf: 1" => "stack overflow";
}

outputs! {
    int_mod_constant: "define: f, n;\nreturn: n % 7\n\nprint:; f: 17 | , f: -17 | , f: 0 | , f: 4611686018427387903" => "3-303\n";
    int_mod_wide: "define: f, a, b;\nreturn: a % b\n\nprint:; f: 5000000007, 1000003 | , f: 1000007, 1000003 | , f: -5000000007, 9" => "9850104-3\n";
    int_inlined_loop_exit: "define: g, n;\nfor: i, 1 to 10;\nif: i == n; return: i * 2; end:\nend:\nreturn: 0\n\ndefine: f, n;\ns= 0;\nfor: k, 1 to n;\ns= s + g: k | ;\nend:\nreturn: s\n\nprint:; f: 12" => "110\n";
    int_recursion_past_inline_depth: "define: fib, n;\nif: n < 2; return: n; end:\nreturn:; fib:; n - 1 | + fib:; n - 2\n\nprint:; fib: 20" => "6765\n";
    ir_accumulator_recursion: "define: f, n;\nif: n < 1; return: 0; end:\nreturn:; n + f:; n - 1\n\nprint:; f: 100000" => "5000050000\n";
    ir_modulo_induction: "define: f, k, n;\ns= 0;\nfor: j, 1 to n;\ns= s + k * j % 7;\nend:\nreturn: s\n\nprint:; f: 3, 23 | , f: -3, 23 | , f: 5, 0" => "72-720\n";
    ir_divisibility: "define: f, a, b;\nif: a % b == 0; return: 1; end:\nreturn: 0\n\nprint:; f: 91, 7 | , f: 92, 7 | , f: -91, 7 | , f: 9007199254740993, 3 | , f: 9007199254740992, 3" => "10110\n";
    int_guard_falls_back: "define: f, n;\nreturn: n + 1\n\nprint:; f: 2 | , f: 2.5 | , f: \"v\"" => "33.5v1\n";
    int_loops_and_locals: "define: f, n;\ns= 0;\nfor: i, 1 to n;\nif: i % 2 == 0; continue; end:\ns= s + i;\nend:\nk= 0;\nwhile: true;\nk= k + 1;\nif: k >= 5; break; end:\nend:\nreturn: s * 10 + k\n\nprint:; f: 9" => "255\n";
    int_six_params: "define: f, a, b, c, d, e, g;\nreturn: a - b + c * d - e % g\n\nprint:; f: 1, 2, 3, 4, 17, 5" => "9\n";
    int_unassigned_stays_generic: "define: f, n;\nif: n > 5;\nx= 1;\nend:\nreturn: x\n\nprint:; f: 9 | , f: 1" => "1none\n";
    int_fallthrough_returns_none: "define: f, n;\nif: n > 5; return: n; end:\nend:\n\nprint:; f: 9 | , f: 1" => "9none\n";
    int_mutual_recursion: "define: even, n;\nif: n == 0; return: 1; end:\nreturn:; odd:; n - 1\n\ndefine: odd, n;\nif: n == 0; return: 0; end:\nreturn:; even:; n - 1\n\nprint:; even: 10 | , odd: 10" => "10\n";
    map_many_keys: "m= {}\nfor: i, 1 to 5000;\nm[\"k\" & i]= i\n\ns= 0\nfor: i, 1 to 5000;\ns= s + m[\"k\" & i]\n\nprint:; s, len: m | , m[\"nope\"]" => "125025005000none\n";
    map_overwrite_after_growth: "m= {}\nfor: i, 1 to 100;\nm[i]= i\n\nfor: i, 1 to 100;\nm[i]= i * 2\n\nprint:; len: m | , m[1], m[100]" => "1002200\n";
    map_keeps_insertion_order: "use: list.rhl\nm= {}\nfor: i, 1 to 12;\nm[13 - i]= i\n\nprint:; keys: m" => "[12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1]\n";
    map_key_kinds: "m= {}\nfor: i, 1 to 20;\nm[i]= i\n\nm[2.5]= \"dec\"\nm[true]= \"bool\"\nm[none]= \"none\"\nm[[1, 2]]= \"list\"\nm[\"7\"]= \"text\"\nprint: m[1.25 + 1.25], m[true], m[none], m[[1, 2]], m[7], m[\"7\"]" => "decboolnonelist7text\n";
    map_equality_ignores_order: "a= {}\nb= {}\nfor: i, 1 to 50;\na[i]= i\n\nfor: i, 1 to 50;\nb[51 - i]= 51 - i\n\nprint: a == b" => "true\n";
    map_cst_large: "use: list.rhl\na= {}\nfor: i, 1 to 50;\na[i]= i\n\nb= a, cst\na[99]= 1\nprint:; b[37], has: b, 99" => "37false\n";
    map_through_channel: "use: list.rhl\nc= channel:\na= {}\nfor: i, 1 to 50;\na[\"k\" & i]= i\n\nsend: c, a\nb= receive: c\nprint:; b[\"k42\"], has: b, \"k7\"" => "42true\n";
    map_from_json: "use: json.rhl\nm= parse_json: \"[1]\"\nt= {}\nfor: i, 1 to 30;\nt[\"k\" & i]= i\n\nj= to_json: t\nu= parse_json: j\nprint: u[\"k29\"], u == t" => "29true\n";
    cst_record_copies_its_source: "struct: P;\nx= 1\n\na= P:\nb= a, cst\na.x= 2\nprint: a.x, b.x" => "21\n";
    cst_copies_its_source: "a= [[1]]\nb= a, cst\npush: a[0], 2\npush: a, 3\nprint: a, b" => "[[1, 2], 3][[1]]\n";
    cst_is_readable: "x= {a: [1, 2]}, cst\nprint:; x.a[1], len: x.a" => "22\n";
    cst_self_reference: "a= [1]\npush: a, a\nb= a, cst\nprint:; len: b[1]" => "2\n";
    loop_region_top_level: "s= 0\nfor: i, 1 to 100000;\ns= s + i % 7\n\nprint: s, i" => "300000100000\n";
    loop_region_non_int_falls_back: "s= 0.5\nfor: i, 1 to 10;\ns= s + i\n\nprint: s" => "55.5\n";
    split_ranges_reused_name: "define: f, n;\nx= n * 2;\ny= x + 1;\nx= n + 10;\nreturn: x * y\n\nprint:; f: 3" => "91\n";
    loop_invariant_in_loop: "define: f, a, n;\ns= 0;\nfor: i, 1 to n;\ns= s + a * 3 + i;\nend:\nreturn: s\n\nprint:; f: 5, 100" => "6550\n";
    free_temporaries_under_gc: "n= 0\nkeep= \"\"\nfor: i, 1 to 300000;\nt= \"a\" & i & \"-\" & i;\nif: i == 7; keep= t; end:\nif: \"x\" & i == \"x300000\"; n= n + 1; end:\nend:\nprint: keep, t, n" => "a7-7a300000-3000001\n";
    parallel_sum: "define: w, v;\nt= 0;\nfor: q, 1 to 3000;\nt= t + v * q % 97;\nend:\nreturn: t\n\ns= 0\nfor: i, 1 to 4000;\ns= s + w: i | ;\nend:\nprint: s" => "570272191\n";
    parallel_descending: "s= 5\nfor: i, 1 to 0;\nif: i % 3 == 1;\ns= s + i;\nelse;\ns= s + 2;\nend:\nend:\nprint: s" => "5\n";
    unfolded_recurrence: "define: f, n;\nif: n < 2; return: n; end:\nreturn:; f: n - 1 | + f: n - 2\n\nprint:; f: -3 | , f: 1 | , f: 2 | , f: 3 | , f: 40" => "-3112102334155\n";
    bytes_build: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nb= bytes:\nadd_bytes: b, \"AB\"\nadd_bytes: b, 255\nadd_bytes: b, [1, 2]\nprint: b\nprint:; len: b | , b[2], type: b" => "bytes[41 42 ff 01 02]\n5255bytes\n";
    bytes_numbers: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nb= bytes: 8\nset_int: b, 0, -2, 4\nprint:; get_int: b, 0, 4\nset_int: b, 0, -123456789012, 8\nprint:; get_int: b, 0, 8\nadd_int: b, 4660, 2\nprint:; get_int: b, 8, 1 | , get_int: b, 9, 1" => "4294967294\n-123456789012\n5218\n";
    bytes_grow: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nb= bytes:\nfor: i, 1 to 200000;\nadd_int: b, i, 4;\nend:\nprint:; len: b | , get_int: b, 799996, 4" => "800000200000\n";
    bytes_compare_slice: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nb= bytes: \"hello\"\nc= slice_bytes: b, 1, 4\nprint:; text_of: c | , c == bytes: \"ell\"\nb[0]= 72\nprint:; text_of: b" => "elltrue\nHello\n";
    bytes_bad_utf8: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nprint:; text_of:; bytes: [104, 255]" => "fail: these bytes are not valid text (the byte at 1 is not UTF-8)\n";
    bytes_loop_json: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nb= bytes: [7, 8]\nfor: x, b;\nprint: x;\nend:\nprint:; to_json: b" => "7\n8\n[7,8]\n";
    bytes_cst_copies: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\na= bytes: [1]\nb= a, cst\na[0]= 9\nprint: a, b" => "bytes[09]bytes[01]\n";
    bytes_channel: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nc= channel:\nsend:; c, bytes: [1, 2, 3]\nprint:; receive: c" => "bytes[01 02 03]\n";
    bits: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nprint:; bit_and: 12, 10 | , bit_or: 12, 10 | , bit_xor: 12, 10 | , bit_not: 0 | , shift_left: 1, 40 | , shift_right: -16, 2" => "8146-11099511627776-4\n";
    characters: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nprint:; code_of: \"A\" | , code_of: \"é\" | , char_of: 9731" => "65233☃\n";
    print_self_list: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\na= [1]\npush: a, a\nprint: a" => "[1, [...]]\n";
    print_self_map: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nm= {a: 1}\nm.me= m\nprint: m" => "{a: 1, me: {...}}\n";
    print_shared_not_cycle: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\na= [1]\nprint: [a, a]" => "[[1], [1]]\n";
    json_self: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\na= [1]\npush: a, a\nprint:; to_json: a" => "fail: to_json: the value contains itself\n";
    json_surrogates: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nprint:; parse_json: \"\\\"\\\\ud83d\\\\ude00\\\"\"" => "😀\n";
    pow_huge_exponent: "use: list.rhl\nuse: math.rhl\nuse: text.rhl\nuse: json.rhl\nuse: bytes.rhl\nuse: bits.rhl\nprint:; pow: 1, 4000000000000 | , pow: -1, 4000000000001 | , pow: 3, 13 | , pow: 1.5, 3" => "1-115943233.375\n";
    eq_self_containing: "a= []\npush: a, a\nb= []\npush: b, b\nc= [1]\npush: c, c\nprint: a == b, a == c" => "truefalse\n";
    number_too_big_is_a_fail: "print:; number: \"99999999999999999999\"" => "fail: '99999999999999999999' is too big for an int\n";
    decimal_many_places: "print: 0.000000000000000123 * 0.000000000000000001 * 0.000000000000000001" => "0.000000000000000000000000000000000000000000000000000123\n";
    simd_modsum: "s= 0\nk= 3\nfor: j, 1 to 100003;\ns= s + k * j % 97\n\nprint: s" => "4800063\n";
}

#[test]
fn lexer_and_parser_edge_cases() {
    let src = "x= 5\nif: x==5;\nprint: \"a // not a comment\", [1,\n 2], {k: 1}\n";
    let path = std::env::temp_dir().join(format!("rhyst-{}-edge.rhy", std::process::id()));
    fs::write(&path, format!("use: console.rhl\n{src}")).unwrap();
    let (ok, out, err) = run(path.to_str().unwrap());
    let _ = fs::remove_file(&path);
    assert!(ok, "{err}");
    assert_eq!(out, "a // not a comment[1, 2]{k: 1}\n");
}

#[test]
fn print_needs_console_library() {
    let path = std::env::temp_dir().join(format!("rhyst-{}-noconsole.rhy", std::process::id()));
    fs::write(&path, "print: 1").unwrap();
    let (ok, _, err) = run(path.to_str().unwrap());
    let _ = fs::remove_file(&path);
    assert!(!ok && err.contains("Add  u: console  at the top"), "{err}");
}

#[test]
fn build_never_overwrites_the_source() {
    let dir = std::env::temp_dir().join(format!("rhyst-{}-overwrite", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("keep.rhy"), "x= 1").unwrap();
    for out in ["keep.rhy", "./keep.rhy"] {
        let status = std::process::Command::new(rhyst()).current_dir(&dir).args(["build", "keep.rhy", "-o", out]).output().unwrap();
        assert!(!status.status.success());
        assert_eq!(fs::read_to_string(dir.join("keep.rhy")).unwrap(), "x= 1");
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn storage_library() {
    let dir = std::env::temp_dir().join(format!("rhyst-{}-storage", std::process::id()));
    let (inside, outside) = (dir.join("inside"), dir.join("outside"));
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("precious.txt"), "keep").unwrap();
    let d = inside.display().to_string().replace('\\', "/");
    let setup = format!("use: console.rhl\nuse: storage.rhl\nd= \"{d}\"\n");
    let go = |body: &str| {
        let path = dir.join("t.rhy");
        fs::write(&path, format!("{setup}{body}")).unwrap();
        let (ok, out, err) = run(path.to_str().unwrap());
        assert!(ok, "{err}");
        out
    };
    assert_eq!(go("print:; create_folder: d & \"/a/b\""), "true\n");
    assert!(inside.join("a/b").is_dir());
    assert_eq!(go("print:; create_file: d & \"/a/f.txt\""), "true\n");
    fs::write(inside.join("a/f.txt"), "data").unwrap();
    // create_file: never replaces, and delete_folder: without true never removes contents.
    go("x= create_file: d & \"/a/f.txt\"\ny= delete_folder: d\nprint: 1");
    assert_eq!(fs::read_to_string(inside.join("a/f.txt")).unwrap(), "data");
    #[cfg(unix)]
    if !under_wine() {
        std::os::unix::fs::symlink(&outside, inside.join("a/link")).unwrap();
    }
    assert_eq!(go("print:; delete_folder: d, true"), "true\n");
    assert!(!inside.exists());
    assert_eq!(fs::read_to_string(outside.join("precious.txt")).unwrap(), "keep");
    fs::remove_dir_all(&dir).unwrap();
}

fn scratch(name: &str) -> (std::path::PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("rhyst-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let text = dir.display().to_string().replace('\\', "/");
    (dir, text)
}

#[test]
fn list_folder() {
    let (dir, d) = scratch("list");
    fs::create_dir_all(dir.join("in/sub")).unwrap();
    fs::write(dir.join("in/b.txt"), "").unwrap();
    fs::write(dir.join("in/a.txt"), "").unwrap();
    let path = dir.join("t.rhy");
    fs::write(&path, format!("use: console.rhl\nuse: storage.rhl\nprint:; list_folder: \"{d}/in\"\nprint:; list_folder: \"{d}/in/sub\"\nprint:; list_folder: \"{d}/nope\"")).unwrap();
    let (ok, out, err) = run(path.to_str().unwrap());
    assert!(ok, "{err}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(&lines[..2], [r#"["a.txt", "b.txt", "sub"]"#, "[]"]);
    assert!(lines[2].contains("can't list"), "{out}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn run_command() {
    let (dir, d) = scratch("command");
    // The program being run is itself a Rhyst program, so the test is the same on every system.
    fs::write(dir.join("child.rhy"), "use: console.rhl\nuse: system.rhl\nprint:; args:\nerror: \"to stderr\"\nexit: 7").unwrap();
    let exe = format!("{d}/child{}", if cfg!(windows) { ".exe" } else { "" });
    let built = Command::new(rhyst()).args(["build", &format!("{d}/child.rhy"), "-o", &exe]).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let path = dir.join("t.rhy");
    fs::write(&path, format!(r#"use: console.rhl
use: system.rhl
r= run_command: "{exe}", "plain", "two words", "a & b; $HOME", "say \"hi\"", "", 42
print: r.code
put: r.output
put: r.error
print:; run_command: "rhyst-no-such-program""#)).unwrap();
    let (ok, out, err) = run(path.to_str().unwrap());
    assert!(ok, "{err}");
    let out = out.replace('\r', "");
    assert!(out.starts_with("7\n[\"plain\", \"two words\", \"a & b; $HOME\", "), "{out}");
    assert!(out.contains(r#"hi"#) && out.contains(r#""42"]"#), "{out}");
    assert!(out.contains("to stderr\n"), "{out}");
    assert!(out.contains("can't find a program called rhyst-no-such-program"), "{out}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn http_get_and_post() {
    use std::io::{Read, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in server.incoming().take(4) {
            let mut stream = stream.unwrap();
            let (mut got, mut buf) = (Vec::new(), [0u8; 2048]);
            let request = loop {
                let n = stream.read(&mut buf).unwrap();
                got.extend_from_slice(&buf[..n]);
                let t = String::from_utf8_lossy(&got).into_owned();
                if let Some((head, body)) = t.split_once("\r\n\r\n") {
                    let head = head.to_ascii_lowercase();
                    let want = head.lines().find_map(|l| l.strip_prefix("content-length:")).map_or(0, |x| x.trim().parse::<usize>().unwrap());
                    if body.len() >= want || n == 0 { break t }
                }
                if n == 0 { break t }
            };
            let (head, body) = request.split_once("\r\n\r\n").unwrap_or((&request, ""));
            let kind = head.lines().find(|l| l.to_ascii_lowercase().starts_with("content-type:")).map_or("-", |l| l.split_once(':').unwrap().1.trim());
            let first = head.lines().next().unwrap_or("");
            let (status, reply) = if first.contains("/missing") {
                ("404 Not Found", "nothing here".to_string())
            } else if first.starts_with("POST") {
                ("201 Created", format!("{kind} {body}"))
            } else {
                ("200 OK", "line one\nline two".to_string())
            };
            let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len());
        }
    });
    let (dir, _) = scratch("http");
    let path = dir.join("t.rhy");
    let base = format!("http://127.0.0.1:{port}");
    fs::write(&path, format!(r#"use: console.rhl
use: http.rhl
a= get: "{base}/"
print: a.status, a.body
b= get: "{base}/missing"
print: b.status, b.body
c= post: "{base}/", {{name: "rhyst"}}
print: c.status, c.body
e= post: "{base}/", "x=1", "application/x-www-form-urlencoded"
print: e.status, e.body
print:; get: "file:///etc/passwd""#)).unwrap();
    let (ok, out, err) = run(path.to_str().unwrap());
    assert!(ok, "{err}");
    let expected = "200line one\nline two\n404nothing here\n201application/json {\"name\":\"rhyst\"}\n201application/x-www-form-urlencoded x=1\n";
    assert!(out.starts_with(expected), "{out}");
    assert!(out.contains("is not a web address"), "{out}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn binary_files() {
    let (dir, d) = scratch("binary");
    let path = dir.join("t.rhy");
    fs::write(&path, format!("use: console.rhl\nuse: bytes.rhl\nuse: storage.rhl\nwrite_bytes:; \"{d}/o.bin\", bytes: [0, 255, 128, 10, 13]\nprint:; read_bytes: \"{d}/o.bin\"\nprint:; make_executable: \"{d}/o.bin\"\nprint:; read: \"{d}\"")).unwrap();
    let (ok, out, err) = run(path.to_str().unwrap());
    assert!(ok, "{err}");
    assert_eq!(fs::read(dir.join("o.bin")).unwrap(), [0, 255, 128, 10, 13]);
    let out = out.replace('\r', "");
    assert!(out.starts_with("bytes[00 ff 80 0a 0d]\ntrue\n"), "{out}");
    assert!(out.contains("it is a folder"), "{out}");
    #[cfg(unix)]
    if !under_wine() {
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&fs::metadata(dir.join("o.bin")).unwrap().permissions()) & 0o777, 0o755);
    }
    fs::remove_dir_all(&dir).unwrap();
}

/// What bootstrapping needs: a Rhyst program that emits a working executable.
#[cfg(target_os = "linux")]
#[test]
fn rhyst_can_write_an_executable() {
    if under_wine() {
        return;
    }
    let (dir, d) = scratch("elf");
    let out = Command::new(rhyst()).args(["run", "examples/elf.rhy", &format!("{d}/answer")]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(Command::new(dir.join("answer")).status().unwrap().code(), Some(42));
    fs::remove_dir_all(&dir).unwrap();
}

/// Draws with no window on screen (RHYST_GUI=headless) and checks the pixels in a screenshot.
#[test]
fn gui_library() {
    if under_wine() {
        return;
    }
    let (dir, d) = scratch("gui");
    let src = dir.join("t.rhy");
    fs::write(&src, format!(r##"use: console.rhl
use: gui.rhl
window: "t", 100, 80
fill: "white"
circle: 50, 40, 20, "#00ff00"
rect: 0, 0, 10, 10, "#ff0000"
pixel: 99, 79, "#0000ff"
on= checkbox: 70, 60, "", true
size= slider: 0, 60, 60, 500, 20, 150
print:; screenshot: "{d}/a.bmp" | , on, size, clicked: | , window_width: | , window_height: |
fill: "black"
image: 0, 0, "{d}/a.bmp"
print:; screenshot: "{d}/b.bmp"
"##)).unwrap();
    let out = Command::new(rhyst()).arg("run").arg(&src).env("RHYST_GUI", "headless").output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace('\r', ""), "truetrue150false10080\ntrue\n", "{}", String::from_utf8_lossy(&out.stderr));
    let a = fs::read(dir.join("a.bmp")).unwrap();
    let at = |x: usize, y: usize| &a[54 + (y * 100 + x) * 4..][..3];
    assert_eq!(at(50, 40), [0, 255, 0]);
    assert_eq!(at(5, 5), [0, 0, 255]);
    assert_eq!(at(99, 79), [255, 0, 0]);
    assert_eq!(at(95, 5), [255, 255, 255]);
    assert_eq!(a, fs::read(dir.join("b.bmp")).unwrap());

    fs::write(&src, format!(r##"use: gui.rhl
window: "t", 100, 80
fill: "white"
theme: {{radius: 20}}
rect: 0, 0, 60, 60, "#ff0000"
theme: {{radius: 0, opacity: 50}}
rect: 70, 0, 20, 20, "#000000"
theme: {{opacity: 100, background: "#0000ff", border: "#00ff00", border_width: 4}}
ok= button: 0, 60, 40, 20, ""
theme:
rect: 60, 60, 10, 10, "#ff0000"
screenshot: "{d}/c.bmp"
"##)).unwrap();
    let out = Command::new(rhyst()).arg("run").arg(&src).env("RHYST_GUI", "headless").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let a = fs::read(dir.join("c.bmp")).unwrap();
    let at = |x: usize, y: usize| &a[54 + (y * 100 + x) * 4..][..3];
    assert_eq!(at(0, 0), [255, 255, 255], "rounded corner");
    assert_eq!(at(30, 30), [0, 0, 255], "rounded middle");
    assert_eq!(at(80, 10), [127, 127, 127], "half opacity");
    assert_eq!(at(1, 70), [0, 255, 0], "border");
    assert_eq!(at(20, 70), [255, 0, 0], "background");
    assert_eq!(at(60, 60), [0, 0, 255], "reset");

    fs::write(dir.join("junk.ttf"), "not a font").unwrap();
    let junk = format!("theme: {{font: \"{d}/junk.ttf\"}}");
    for (code, wanted) in [(junk.as_str(), "is not a TrueType font"), ("theme: {font: \"no such font at all\"}", "there is no font called"), ("theme: {sparkle: 1}", "no setting called 'sparkle'"), ("theme: \"neon\"", "no theme called 'neon'"), ("fill: \"white\"", "there is no window yet"), ("window: \"t\", 10, 10\nfill: \"blurple\"", "'blurple' is not a color"), ("window: \"t\", 0, 10", "a window can't be 0 by 10")] {
        fs::write(&src, format!("use: gui.rhl\n{code}\n")).unwrap();
        let out = Command::new(rhyst()).arg("run").arg(&src).env("RHYST_GUI", "headless").output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && err.contains(wanted), "{code}: {err}");
    }
    fs::remove_dir_all(&dir).unwrap();
}

/// Opens an actual window. CI's Windows machines have a desktop; Linux ones don't.
#[cfg(windows)]
#[test]
fn gui_real_window() {
    let (dir, _) = scratch("window");
    let src = dir.join("t.rhy");
    fs::write(&src, "use: console.rhl\nuse: gui.rhl\nwindow: \"t\", 200, 100\ntheme: {font: \"arial\"}\nlabel: 10, 10, \"Arial\"\nfor: i, 1 to 5;\nfill: \"green\";\nframe:\nprint:; window_open:\nclose_window:\nprint:; window_open:\n").unwrap();
    let out = Command::new(rhyst()).arg("run").arg(&src).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace('\r', ""), "true\nfalse\n", "{}", String::from_utf8_lossy(&out.stderr));
    fs::remove_dir_all(&dir).unwrap();
}

/// Layout, the newer widgets, scroll areas and PNG pictures, checked without a window on screen.
#[test]
fn gui_layout_and_widgets() {
    if under_wine() {
        return;
    }
    let (dir, d) = scratch("layout");
    let src = dir.join("t.rhy");
    // A 2x1 PNG: one red pixel, one blue.
    let png: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 2, 0, 0, 0, 123, 64, 232, 221,
        0, 0, 0, 18, 73, 68, 65, 84, 120, 1, 1, 7, 0, 248, 255, 0, 255, 0, 0, 0, 0, 255, 7, 249, 1, 255, 0, 0, 0, 0,
        0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    fs::write(dir.join("two.png"), png).unwrap();
    fs::write(dir.join("bad.png"), &png[..45]).unwrap();
    let run = |code: &str| {
        fs::write(&src, format!("use: console.rhl\nuse: gui.rhl\nwindow: \"t\", 300, 300\n{code}\n")).unwrap();
        Command::new(rhyst()).arg("run").arg(&src).env("RHYST_GUI", "headless").output().unwrap()
    };
    let out = run(&format!(r##"fill: "white"
theme: {{gap: 10, border_width: 0, background: "#ff0000", accent: "#00ff00"}}
column: 10, 10, 100
a= button: "one"
b= button: "two"
row:
c= progress: 100
end_layout:
end_layout:
theme:
print: a, b
print:; switch: 200, 200, "", true | , radio: 200, 230, "", "x", "y"
print:; dropdown: 150, 100, 100, ["p", "q"], "q" | , tabs: 150, 150, 100, ["m", "n"], "n"
print:; textarea: 150, 20, 100, 60, "hi" | , link: 250, 280, "go"
scroll_area: 10, 200, 50, 40
rect: 10, 200, 50, 500, "#0000ff"
end_scroll:
image: 120, 280, "{d}/two.png", 20, 10
print:; image: 0, 0, "{d}/bad.png"
print:; animate: "k", 7, 1000 | , every: 1000000 | , ask: "sure?"
screenshot: "{d}/a.bmp""##));
    let text = String::from_utf8_lossy(&out.stdout).replace('\r', "");
    assert_eq!(text, format!("falsefalse\ntruey\nqn\nhifalse\nfail: {d}/bad.png is not a picture that can be shown. Use a .png (not interlaced) or an uncompressed .bmp\n7falsefalse\n"), "{}", String::from_utf8_lossy(&out.stderr));
    let a = fs::read(dir.join("a.bmp")).unwrap();
    let at = |x: usize, y: usize| &a[54 + (y * 300 + x) * 4..][..3];
    assert_eq!(at(12, 12), [0, 0, 255], "first button fills the column");
    assert_eq!(at(105, 12), [0, 0, 255], "as wide as the column");
    assert_eq!(at(12, 47), [255, 255, 255], "gap between buttons");
    assert_eq!(at(12, 54), [0, 0, 255], "second button below the first");
    assert_eq!(at(20, 100), [0, 255, 0], "progress bar in a nested row");
    assert_eq!(at(20, 220), [255, 0, 0], "scroll area content");
    assert_eq!(at(20, 260), [255, 255, 255], "scroll area clips");
    assert_eq!(at(123, 285), [0, 0, 255], "png, red half scaled");
    assert_eq!(at(137, 285), [255, 0, 0], "png, blue half scaled");

    for (code, wanted) in [("button: \"x\"", "start a column: or a row: first"), ("end_layout:", "no row: or column: to end"), ("end_scroll:", "no scroll_area: to end"), ("button: 1, 2", "button: takes x, y, width, height, text"), ("dropdown: 0, 0, 90, 5, \"a\"", "the choices are a list")] {
        let out = run(code);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && err.contains(wanted), "{code}: {err}");
    }
    fs::remove_dir_all(&dir).unwrap();
}

/// Several windows each keep their own pixels, and the clipboard functions round-trip.
#[test]
fn gui_windows_menu_clipboard() {
    if under_wine() {
        return;
    }
    let (dir, d) = scratch("windows");
    let src = dir.join("t.rhy");
    let run = |code: String| {
        fs::write(&src, format!("use: console.rhl\nuse: gui.rhl\n{code}\n")).unwrap();
        Command::new(rhyst()).arg("run").arg(&src).env("RHYST_GUI", "headless").output().unwrap()
    };
    let out = run(format!(r##"a= window: "one", 40, 40
b= window: "two", 20, 20
print: a, b
fill: "#ff0000"
print:; window_width:
use_window: a
fill: "#0000ff"
print:; window_width:
screenshot: "{d}/a.bmp"
use_window: b
screenshot: "{d}/b.bmp"
close_window: b
print:; window_open: b | , window_open: | , window_width: |
copy_text: "kept"
print:; paste_text:
chosen= menu: "File", ["Open", "-", "Quit"]
picked= pick_file:
print:; "[" & chosen & picked & "]"
"##));
    let text = String::from_utf8_lossy(&out.stdout).replace('\r', "");
    assert_eq!(text, "12\n20\n40\nfalsetrue40\nkept\n[]\n", "{}", String::from_utf8_lossy(&out.stderr));
    let pixel = |name: &str| fs::read(dir.join(name)).unwrap()[54..57].to_vec();
    assert_eq!(pixel("a.bmp"), [255, 0, 0]);
    assert_eq!(pixel("b.bmp"), [0, 0, 255]);

    for (code, wanted) in [("window: \"t\", 9, 9\nuse_window: 7", "there is no window number 7"), ("a= window: \"t\", 9, 9\nb= window: \"t\", 9, 9\nclose_window: b\nuse_window: b", "that window has been closed")] {
        let out = run(code.to_string());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && err.contains(wanted), "{code}: {err}");
    }
    fs::remove_dir_all(&dir).unwrap();
}

/// The real Win32 clipboard, and two real windows at once.
#[cfg(windows)]
#[test]
fn gui_real_clipboard_and_windows() {
    let (dir, _) = scratch("clipboard");
    let src = dir.join("t.rhy");
    fs::write(&src, "use: console.rhl\nuse: gui.rhl\na= window: \"a\", 200, 100\nb= window: \"b\", 200, 100\nframe:\ncopy_text: \"through windows\"\nprint:; paste_text:\nprint:; window_open: a | , window_open: b\nclose_window: b\nclose_window: a\n").unwrap();
    let out = Command::new(rhyst()).arg("run").arg(&src).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace('\r', ""), "through windows\ntruetrue\n", "{}", String::from_utf8_lossy(&out.stderr));
    fs::remove_dir_all(&dir).unwrap();
}

/// The compiler in bootstrap/ is written in Rhyst. It must compile itself to a fixed point.
#[test]
fn bootstraps() {
    if under_wine() {
        return;
    }
    let (dir, _) = scratch("bootstrap");
    let exe = |name: &str| dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    let build = |compiler: &str, source: &str, out: &std::path::Path| {
        let o = Command::new(compiler).env("RHYST_LIB", repo_lib()).args(["build", source, "-o"]).arg(out).output().unwrap();
        assert!(o.status.success(), "{compiler} build {source}: {}", String::from_utf8_lossy(&o.stderr));
        fs::read(out).unwrap()
    };
    let path = |name: &str| exe(name).to_string_lossy().into_owned();
    let first = build(&rhyst(), "bootstrap/rhyst.rhy", &exe("stage1"));
    let second = build(&path("stage1"), "bootstrap/rhyst.rhy", &exe("stage2"));
    assert!(first == second, "the compiler doesn't reproduce itself");
    fs::remove_dir_all(&dir).unwrap();
}

fn run_in(dir: &std::path::Path, lib: Option<&std::path::Path>, args: &[&str]) -> (bool, String, String) {
    let mut c = Command::new(rhyst());
    c.current_dir(dir).args(args);
    if let Some(l) = lib {
        c.env("RHYST_LIB", l);
    }
    let o = c.output().unwrap();
    (o.status.success(), String::from_utf8_lossy(&o.stdout).replace('\r', ""), String::from_utf8_lossy(&o.stderr).replace('\r', ""))
}

#[test]
fn compact_syntax() {
    let (dir, _) = scratch("compact");
    fs::write(dir.join("t.rhy"), "u: console, math\n@ fact, n;\n? n < 2;\n  ^ 1;\n~\nrest= fact: n - 1;\n^ n * rest\n$total= 0\n## i, 1..5;\n  total= total + i\np:; fact: 5\np: total\nk= {x: 1, t: 2}\np: k.x, \" \", k.t\n? total > 100;\n  p: \"big\";\n?? total > 10;\n  p: \"mid\";\n?!;\n  p: \"small\";\n~\n").unwrap();
    let (ok, out, err) = run_in(&dir, None, &["run", "t.rhy"]);
    assert!(ok, "{err}");
    assert_eq!(out, "120\n15\n1 2\nmid\n");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn requires_proves_or_rejects() {
    let (dir, _) = scratch("requires");
    let head = "u: console\n@ fact, n;\n? n < 2;\n  ^ 1;\n~\nrest= fact: n - 1;\n^ n * rest\n";
    fs::write(dir.join("ok.rhy"), format!("{head}q:; fact: 5 | , 120\nq:; n, 1, 10, fact: n | >= n\nq:; fact: 3 | == 6\np: \"ran\"\n")).unwrap();
    let (ok, out, err) = run_in(&dir, None, &["run", "ok.rhy"]);
    assert!(ok, "{err}");
    assert_eq!(out, "ran\n");
    fs::write(dir.join("bad.rhy"), format!("{head}q:; fact: 5 | , 120\nq:; fact: 6 | , 719\np: \"ran\"\n")).unwrap();
    let (ok, out, err) = run_in(&dir, None, &["run", "bad.rhy"]);
    assert!(!ok);
    assert_eq!(out, "");
    assert!(err.starts_with("Rejected line 9, output: 720\n"), "{err}");
    fs::write(dir.join("all.rhy"), format!("{head}q:; n, 1, 25, fact: n | > 0\n")).unwrap();
    let (ok, _, err) = run_in(&dir, None, &["run", "all.rhy"]);
    assert!(!ok);
    assert!(err.starts_with("Rejected line 8, output: integer overflow"), "{err}");
    fs::write(dir.join("big.rhy"), format!("{head}q:; n, 1, 100000000, n > 0\n")).unwrap();
    let (ok, _, err) = run_in(&dir, None, &["run", "big.rhy"]);
    assert!(!ok);
    assert!(err.starts_with("Rejected line 8, output: more than 10000000 cases"), "{err}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn rhystlib_and_files() {
    let (dir, _) = scratch("rhystlib");
    let lib = dir.join("lib");
    fs::create_dir_all(&lib).unwrap();
    // A RhystLib folder holds every library, so this one starts as a copy of the real one.
    for f in fs::read_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("RhystLib")).unwrap() {
        let f = f.unwrap().path();
        if f.extension().map_or(false, |x| x == "rhy" || x == "rhh" || x == "rha") {
            fs::copy(&f, lib.join(f.file_name().unwrap())).unwrap();
        }
    }
    fs::write(lib.join("tools.rhy"), "// tools: double: n\n@ double, n;\n^ n * 2\n").unwrap();
    fs::write(dir.join("two.rhy"), "u: console\np: \"two\"\n").unwrap();
    fs::write(dir.join("one.rhy"), "u: console, tools\nu: ./two.rhy\np:; double: 21\n").unwrap();
    let (ok, out, err) = run_in(&dir, Some(&lib), &["run", "one.rhy"]);
    assert!(ok, "{err}");
    assert_eq!(out, "two\n42\n");
    // Libraries come from RhystLib only, never from the program's own folder.
    fs::write(dir.join("tools.rhy"), "@ double, n;\n^ 0\n").unwrap();
    let (ok, out, _) = run_in(&dir, Some(&lib), &["run", "one.rhy"]);
    assert!(ok);
    assert_eq!(out, "two\n42\n");
    let (ok, _, err) = run_in(&dir, Some(&dir.join("empty")), &["run", "one.rhy"]);
    assert!(!ok);
    assert!(err.contains("there is no library called"), "{err}");
    // Several files build into one program, and their top-level code runs in order.
    fs::write(dir.join("a.rhy"), "u: console\np: \"a\"\n").unwrap();
    fs::write(dir.join("b.rhy"), "u: console\np: \"b\"\np:; helper:\n").unwrap();
    fs::write(dir.join("c.rhy"), "@ helper;\n^ \"from c\"\n").unwrap();
    let (ok, out, err) = run_in(&dir, Some(&lib), &["run", "a.rhy", "b.rhy", "c.rhy"]);
    assert!(ok, "{err}");
    assert_eq!(out, "a\nb\nfrom c\n");
    let (ok, _, err) = run_in(&dir, Some(&lib), &["build", "a.rhy", "b.rhy", "c.rhy", "-o", "joined"]);
    assert!(ok, "{err}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cross_targets() {
    if under_wine() {
        return;
    }
    let (dir, _) = scratch("targets");
    let lib = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("RhystLib");
    if !lib.join("runtime").join("exe64").exists() {
        return;
    }
    fs::write(dir.join("h.rhy"), "u: console\np: \"hi\"\n").unwrap();
    let other = if cfg!(windows) { "elf64" } else { "exe64" };
    let (ok, _, err) = run_in(&dir, Some(&lib), &["build", "h.rhy", "-f", other, "-o", "cross"]);
    assert!(ok, "{err}");
    let name = if cfg!(windows) { "cross" } else { "cross.exe" };
    let bytes = fs::read(dir.join(name)).unwrap();
    assert_eq!(&bytes[..2], if cfg!(windows) { &b"\x7fE"[..] } else { &b"MZ"[..] });
    let (ok, _, err) = run_in(&dir, Some(&lib), &["build", "h.rhy", "-f", "elf32"]);
    assert!(!ok);
    assert!(err.contains("64-bit"), "{err}");
    fs::remove_dir_all(&dir).unwrap();
}

fn repo_lib() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("RhystLib")
}

#[test]
fn objects_and_archives() {
    let (dir, _) = scratch("objects");
    let lib = repo_lib();
    fs::write(dir.join("calc.rhy"), "u: console\nCOUNT= 0\n@ twice, n;\nglobal COUNT= COUNT + 1;\n^ n * 2\n@ calls;\n^ COUNT\np: \"calc init\"\n").unwrap();
    fs::write(dir.join("main.rhy"), "u: console\next: twice, 1\next: calls, 0\np:; twice: 21 |\np:; twice: 4 |, \" \", calls: |\n").unwrap();
    let want = "calc init\n42\n8 2\n";
    let ok = |args: &[&str]| {
        let (ok, _, err) = run_in(&dir, Some(&lib), args);
        assert!(ok, "{args:?}: {err}");
    };
    ok(&["build", "calc.rhy", "-rho"]);
    ok(&["build", "calc.rhy", "-rha", "-o", "lib.rha"]);
    ok(&["build", "calc.rhy", "-o", "named.rho"]);
    assert!(dir.join("named.rho").exists());
    for object in ["calc.rho", "lib.rha"] {
        ok(&["build", "main.rhy", object, "-o", "prog"]);
        // A Windows compiler makes prog.exe, which this test can not run.
        if dir.join("prog").exists() {
            let o = Command::new(dir.join("prog")).output().unwrap();
            assert_eq!(String::from_utf8(o.stdout).unwrap(), want, "{object}");
        } else {
            assert!(dir.join("prog.exe").exists());
            let _ = fs::remove_file(dir.join("prog.exe"));
        }
    }
    // A function nobody defines is an error that names it.
    fs::write(dir.join("bad.rhy"), "u: console\next: nope, 0\np:; nope: |\n").unwrap();
    let (ok, _, err) = run_in(&dir, Some(&lib), &["build", "bad.rhy", "lib.rha", "-o", "bad"]);
    assert!(!ok && err.contains("there is no function called 'nope'"), "{err}");
    // One format at a time, and 32-bit is not built.
    let (ok, _, err) = run_in(&dir, Some(&lib), &["build", "calc.rhy", "-rho", "-elf64"]);
    assert!(!ok && err.contains("only one format at a time"), "{err}");
    let (ok, _, err) = run_in(&dir, Some(&lib), &["build", "calc.rhy", "-elf32"]);
    assert!(!ok && err.contains("not supported"), "{err}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn librhy() {
    use std::io::{Read, Write};
    let (dir, _) = scratch("librhy");
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut s, _) = server.accept().unwrap();
        let mut buf = [0u8; 1024];
        let _ = s.read(&mut buf).unwrap();
        s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello").unwrap();
    });
    let file = dir.join("data.txt");
    let src = format!(
        r#"u: console, librhy
a= mal: 64
mst: a, 65, 5
poke: a + 5, 1, 0
t= c2t: a
p: t
q= t2c: "hello world"
needle= t2c: "wor"
w= ssr: q, needle
d= w - q
p: d
n= pnt: "%05d|%-4d|%x|%s|%c\n", [42, 7, 255, "ok", 65]
wra: "{path}", "one\ntwo\n"
fd= opn: "{path}", "r"
l1= gts: fd
l2= gts: fd
l3= gts: fd
cls: fd
p: l1
p: l2
p: l3
date= gmt: 1700000000
f= fmt: "%Y-%m-%d %H:%M:%S %a", date
p: f
r= shl: "exit 3"
p: r
h= hget: "http://127.0.0.1:{port}/"
p: h["status"]
p: h["body"]
s= hget: "https://example.com/"
k= type: s
p: k
"#,
        // Forward slashes: a backslash starts an escape in Rhyst text.
        path = file.display().to_string().replace('\\', "/")
    );
    fs::write(dir.join("t.rhy"), src).unwrap();
    let (ok, out, err) = run_in(&dir, Some(&repo_lib()), &["run", "t.rhy"]);
    assert!(ok, "{err}");
    assert_eq!(
        out,
        "AAAAA\n6\n00042|7   |ff|ok|A\none\ntwo\nnone\n2023-11-14 22:13:20 Tue\n3\n200\nhello\nfail\n"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn build_cache() {
    // A build is kept with the files it came from, used while they are the same, and dropped when one changes.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("cache-test-{}", std::process::id()));
    let cache = dir.join("cache");
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("c.rhy");
    let build = |text: &str| {
        fs::write(&src, text).unwrap();
        let o = Command::new(rhyst()).current_dir(&dir).env_remove("RHYST_NOCACHE").env("PWD", &dir).env("RHYST_CACHE", &cache)
            .args(["run", "c.rhy"]).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).replace('\r', "")
    };
    let kept = || fs::read_dir(&cache).map_or(0, |d| d.count());
    assert_eq!(build("u: console\np: \"one\"\n"), "one\n");
    assert_eq!(kept(), 2, "a program and its list of files");
    assert_eq!(build("u: console\np: \"one\"\n"), "one\n");
    assert_eq!(kept(), 2);
    assert_eq!(build("u: console\np: \"two\"\n"), "two\n", "an edited file is built again");
    assert_eq!(kept(), 2, "the same program replaces its old entry");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn librhy_math_sort_threads() {
    let (dir, _) = scratch("librhy2");
    let src = r#"u: console, librhy
@ cmpint, a, b;
x= peek: a, 4;
y= peek: b, 4;
^ x - y
@ worker, m, counter, n;
i= 0;
while: i < n;
  mxl: m;
  v= peek: counter, 8;
  poke: counter, 8, v + 1;
  mxu: m;
  i= i + 1;
end:
^ 0
s= sni: 1
c= csn: 1
e= exo: 1
l= lgn: 2
close= s > 0.84147098 and s < 0.84147099 and c > 0.54030230 and c < 0.54030231 and e > 2.7182818 and e < 2.7182819 and l > 0.6931471 and l < 0.6931472
p: close
arr= cal: 6, 4
vals= [50, 3, 99, 7, 1, 20]
i= 0
for: v, vals;
  poke: arr + i * 4, 4, v;
  i= i + 1;
end:
f= fnp: cmpint
qso: arr, 6, 4, f
out= []
i= 0
while: i < 6;
  item= peek: arr + i * 4, 4;
  push: out, item;
  i= i + 1;
end:
p: out
m= mxn: |
counter= cal: 1, 8
spawn:; worker: m, counter, 5000 |
spawn:; worker: m, counter, 5000 |
slp: 300
total= peek: counter, 8
p: total
"#;
    // Signals 10 and 12 and kill are Linux's; Windows has Ctrl+C only.
    let signals = r#"r= sgi: 10
p: r
flag= cal: 1, 8
@ onsig, n;
poke: flag, 8, n;
^ 0
h= fnp: onsig
sgh: 12, h
me= pid: |
kil: me, 12
slp: 50
got= peek: flag, 8
p: got
"#;
    let src = if windows_compiler() { src.to_string() } else { format!("{src}{signals}") };
    fs::write(dir.join("t.rhy"), src).unwrap();
    let (ok, out, err) = run_in(&dir, Some(&repo_lib()), &["run", "t.rhy"]);
    assert!(ok, "{err}");
    assert_eq!(out, if windows_compiler() { "true\n[1, 3, 7, 20, 50, 99]\n10000\n" } else { "true\n[1, 3, 7, 20, 50, 99]\n10000\n0\n12\n" });
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn librhy_portable() {
    // memory, numbers and text helpers make no system calls, so they run on every target.
    let (dir, _) = scratch("librhy3");
    let src = "u: console, librhy\np= mal: 64\npoke: p, 8, 12345\nq= cal: 1, 16\nmcp: q, p, 8\nv= peek: q, 8\nprint: v\nh= ita: 255, 16\nprint: h\nr= isq: 144\nprint: r\n";
    fs::write(dir.join("t.rhy"), src).unwrap();
    let (ok, out, err) = run_in(&dir, Some(&repo_lib()), &["run", "t.rhy"]);
    assert!(ok, "{err}");
    assert_eq!(out, "12345\nff\n12\n");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn one_file_install() {
    // `rhyst bundle` puts RhystLib inside a copy of the compiler; that copy works with no library folder anywhere.
    if under_wine() {
        return;
    }
    let (dir, _) = scratch("onefile");
    let exe = dir.join(format!("rhyst{}", std::env::consts::EXE_SUFFIX));
    let o = Command::new(rhyst()).env("RHYST_LIB", repo_lib()).args(["bundle"]).arg(&exe).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    fs::write(dir.join("t.rhy"), "u: console, math\nx= sqrt: 16\np: x\n").unwrap();
    let home = dir.join("home");
    fs::create_dir_all(&home).unwrap();
    let run = |args: &[&str]| {
        Command::new(&exe).current_dir(&dir).env_clear().env("HOME", &home).env("PATH", "/usr/bin:/bin").env("RHYST_NOCACHE", "1").args(args).output().unwrap()
    };
    let o = run(&["run", "t.rhy"]);
    assert_eq!(String::from_utf8_lossy(&o.stdout), "4\n", "{}", String::from_utf8_lossy(&o.stderr));
    assert!(home.join(".local/share/rhyst").exists(), "the libraries are unpacked once, in the user's data folder");
    let o = run(&["build", "t.rhy", "-f", "exe64", "-o", "t.exe"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(dir.join("t.exe").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn agent_json_errors_and_nesting() {
    let (dir, _) = scratch("agentjson");
    fs::write(dir.join("a.rhy"), "u: console\nx= nope: 1\n").unwrap();
    let (ok, _, err) = run_in(&dir, None, &["check", "--json", "a.rhy"]);
    assert!(!ok);
    assert!(err.starts_with("{\"error\":true,\"code\":\"E012\"") && err.contains("\"line\":2"), "{err}");
    fs::write(dir.join("c.rhy"), "u: console\nt= bytes: \"a\"\n").unwrap();
    let (_, _, err) = run_in(&dir, None, &["check", "--json", "c.rhy"]);
    assert!(err.contains("\"code\":\"E011\"") && err.contains("add the line  u: bytes"), "{err}");
    fs::write(dir.join("ok.rhy"), "u: console\n").unwrap();
    let (ok, out, _) = run_in(&dir, None, &["check", "--json", "ok.rhy"]);
    assert!(ok);
    assert_eq!(out, "{\"ok\":true}\n");
    // A call as the last parameter takes the rest of the line.
    fs::write(dir.join("b.rhy"), "u: console, math\np: max: 3, min: 9, 5\ny= [1, 2]\np: len: y\n").unwrap();
    let (ok, out, err) = run_in(&dir, None, &["run", "b.rhy"]);
    assert!(ok, "{err}");
    assert_eq!(out, "5\n2\n");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn agent_fmt_symbols_doc() {
    let (dir, _) = scratch("agentcmds");
    fs::write(dir.join("f.rhy"), "u: console\ndefine: f, x;\n    if: x > 1;\n  p: \"a\";\n      else;\n   p: \"b\";\n  end:\n    return: x   \nend:\nf: 2\n").unwrap();
    let (ok, _, _) = run_in(&dir, None, &["fmt", "--check", "f.rhy"]);
    assert!(!ok, "fmt --check must fail on an untidy file");
    let (ok, _, err) = run_in(&dir, None, &["fmt", "f.rhy"]);
    assert!(ok, "{err}");
    assert_eq!(fs::read_to_string(dir.join("f.rhy")).unwrap(), "u: console\ndefine: f, x;\n  if: x > 1;\n    p: \"a\";\n  else;\n    p: \"b\";\n  end:\n  return: x\nend:\nf: 2\n");
    let (ok, _, _) = run_in(&dir, None, &["fmt", "--check", "f.rhy"]);
    assert!(ok, "a formatted file is stable");
    let (ok, out, err) = run_in(&dir, None, &["run", "f.rhy"]);
    assert!(ok, "{err}");
    assert_eq!(out, "a\n");
    let (ok, out, err) = run_in(&dir, None, &["symbols", "f.rhy"]);
    assert!(ok, "{err}");
    assert!(out.starts_with("{\"functions\":[{\"name\":\"f\",\"params\":[\"x\"]") && out.contains("\"line\":2"), "{out}");
    let (ok, out, err) = run_in(&dir, None, &["doc", "sw"]);
    assert!(ok, "{err}");
    assert!(out.contains("\"name\":\"starts\"") && out.contains("\"min\":2"), "{out}");
    let (_, out, _) = run_in(&dir, None, &["doc", "spliit"]);
    assert!(out.contains("\"did_you_mean\":\"split\""), "{out}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn agent_test_runner_json() {
    let (dir, _) = scratch("agenttests");
    fs::write(dir.join("a_test.rhy"), "u: console, test\nx= 2 + 2\nsame: x, 4, \"add\"\nsame: x, 5, \"wrong\"\nfinish: |\n").unwrap();
    fs::write(dir.join("b_test.rhy"), "u: console, test\ncheck: true, \"ok\"\nfinish: |\n").unwrap();
    let (ok, out, _) = run_in(&dir, None, &["test", "--json", "."]);
    assert!(!ok);
    assert!(out.contains("\"passed\":1,\"failed\":1") && out.contains("FAIL wrong: got 4, want 5"), "{out}");
    let (ok, out, _) = run_in(&dir, None, &["test", "."]);
    assert!(!ok);
    assert!(out.contains("FAIL a_test.rhy") && out.contains("ok   b_test.rhy"), "{out}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn run_with_limits() {
    if under_wine() || windows_compiler() { return }
    let (dir, _) = scratch("limits");
    fs::write(dir.join("loop.rhy"), "u: console\np: \"hi\"\nx= 0\nwhile: true;\n  x= x + 1;\nend:\n").unwrap();
    let (ok, out, _) = run_in(&dir, None, &["run", "--timeout", "1", "loop.rhy"]);
    assert!(!ok, "the timer must stop it");
    assert_eq!(out, "hi\n");
    fs::write(dir.join("net.rhy"), "u: console\nr= sys: 41, 2, 1, 0, 0, 0\np: r\n").unwrap();
    let (ok, out, err) = run_in(&dir, None, &["run", "--no-net", "net.rhy"]);
    assert!(ok, "{err}");
    assert_eq!(out, "-1\n");
    let (_, out, _) = run_in(&dir, None, &["run", "net.rhy"]);
    assert_ne!(out, "-1\n");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn mcp_server_tools() {
    use std::io::Write;
    use std::process::Stdio;
    let (dir, _) = scratch("mcp");
    let mut c = Command::new(rhyst());
    c.current_dir(&dir).arg("mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = c.spawn().unwrap();
    let input = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\"}}\n",
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"rhyst_check\",\"arguments\":{\"source\":\"u: console\\nx= nope: 1\\n\"}}}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"tools/call\",\"params\":{\"name\":\"rhyst_doc\",\"arguments\":{\"name\":\"sw\"}}}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"nope\"}\n",
    );
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let o = child.wait_with_output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 5, "{out}");
    assert!(lines[0].contains("\"protocolVersion\":\"2025-06-18\"") && lines[0].contains("\"serverInfo\""), "{out}");
    assert!(lines[1].contains("rhyst_check") && lines[1].contains("rhyst_run") && lines[1].contains("rhyst_doc"), "{out}");
    assert!(lines[2].contains("E012") && lines[2].contains("\"isError\":true"), "{out}");
    assert!(lines[3].contains("starts") && lines[3].contains("\"isError\":false"), "{out}");
    assert!(lines[4].contains("-32601"), "{out}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn help_agent_guide() {
    let lib = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("RhystLib");
    let (ok, out, err) = run_in(&lib, Some(&lib), &["help", "--agent"]);
    assert!(ok, "{err}");
    assert!(out.starts_with("# Rhyst for AI agents") && out.contains("rhyst check --json"), "{out}");
}

#[test]
fn bytes_function_called_from_a_loop() {
    // A loop in another function is optimized on its own: it must not try to inline a function that takes bytes.
    let (dir, _) = scratch("bytesloop");
    fs::write(dir.join("a.rhy"), "u: console, bytes\ndefine: g, b, n;\n  x= 0;\n  i= 0;\n  while: i < n;\n    x= x + b[i];\n    i= i + 1;\n  end:\n  return: x\nend:\ndefine: h, b, n;\n  t= 0;\n  j= 0;\n  while: j < 3;\n    t= t + g: b, n;\n    j= j + 1;\n  end:\n  return: t\nend:\nd= bytes: [1, 2, 3]\np: h: d, 3\n").unwrap();
    let (ok, out, err) = run_in(&dir, None, &["run", "a.rhy"]);
    assert!(ok, "{err}");
    assert_eq!(out, "18\n");
    fs::write(dir.join("b.rhy"), "alias:\nu: console\n").unwrap();
    let (ok, _, err) = run_in(&dir, None, &["check", "b.rhy"]);
    assert!(!ok);
    assert!(err.contains("alias: takes 2 values"), "{err}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn mcp_and_cli_reject_bad_input_cleanly() {
    use std::io::Write;
    use std::process::Stdio;
    let (dir, _) = scratch("badinput");
    fs::write(dir.join("ok.rhy"), "u: console\np: 1\n").unwrap();
    // Command line mistakes give a message, never an internal error.
    for (args, want) in [
        (vec!["run", "--timeout", "abc", "ok.rhy"], "--timeout takes a whole number"),
        (vec!["run", "--timeout", "0", "ok.rhy"], "--timeout takes a whole number"),
        (vec!["test", "nodir"], "can't read the folder nodir"),
        (vec!["doc", ""], "doc needs a name"),
        (vec!["fmt"], "fmt needs a .rhy file"),
    ] {
        let (ok, _, err) = run_in(&dir, None, &args);
        assert!(!ok && err.contains(want) && !err.contains("bootstrap/"), "{args:?}: {err}");
    }
    let (ok, out, _) = run_in(&dir, None, &["check", "ok.rhy", "--json"]);
    assert!(ok && out == "{\"ok\":true}\n", "{out}");
    // The MCP server survives lines that are not requests.
    let mut child = Command::new(rhyst()).current_dir(&dir).arg("mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(b"not json\n[1,2]\n5\nnull\n{\"id\":1}\n{\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"nope\"}}\n{\"id\":3,\"method\":\"ping\"}\n").unwrap();
    let o = child.wait_with_output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    assert_eq!(out.lines().count(), 7, "{out}");
    assert!(out.contains("-32700") && out.contains("-32600") && out.contains("unknown tool nope") && out.lines().last().unwrap().contains("\"id\":3,\"result\":{}"), "{out}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn split_by_empty_text_gives_characters() {
    let (dir, _) = scratch("splitempty");
    fs::write(dir.join("a.rhy"), "u: console, text, json\np: to_json: split: \"aé😀\", \"\"\nx= split: \"\", \"\"\np: len: x\n").unwrap();
    let (ok, out, err) = run_in(&dir, None, &["run", "a.rhy"]);
    assert!(ok, "{err}");
    assert_eq!(out, "[\"a\",\"é\",\"😀\"]\n0\n");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn sort_and_reverse_change_the_list() {
    let (dir, _) = scratch("sortinplace");
    fs::write(dir.join("a.rhy"), "u: console, list, json\nl= [3, 1, 2]\nsort: l\na= to_json: l\np: a\nreverse: l\na= to_json: l\np: a\nm= [5, 4]\nn= sort: m\np: m == n\nk= [2, 1] , cst\nj= sort: k\na= to_json: j\nb= to_json: k\np: a, b\n").unwrap();
    let (ok, out, err) = run_in(&dir, None, &["run", "a.rhy"]);
    assert!(ok, "{err}");
    assert_eq!(out, "[1,2,3]\n[3,2,1]\ntrue\n[1,2][2,1]\n");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn json_runtime_errors_and_guards() {
    if under_wine() || windows_compiler() { return }
    let (dir, _) = scratch("jsonrun");
    fs::write(dir.join("re.rhy"), "u: console\nl= [1]\np: \"start\"\np: l[5]\n").unwrap();
    let (ok, out, err) = run_in(&dir, None, &["run", "re.rhy"]);
    assert!(!ok && out == "start\n" && err.starts_with("error: index 5 is outside a list of 1 items\n  --> re.rhy:4"), "{err}");
    let (ok, out, err) = run_in(&dir, None, &["--json", "run", "re.rhy"]);
    assert!(!ok && out == "start\n", "{out}");
    assert_eq!(err, "{\"error\":true,\"runtime\":true,\"message\":\"index 5 is outside a list of 1 items\",\"file\":\"re.rhy\",\"line\":4,\"source\":\"p: l[5]\"}\n");
    // A value that contains itself can't be sent to a task (it used to crash), and repeat is not quadratic or unbounded.
    fs::write(dir.join("cyc.rhy"), "u: console\nl= []\npush: l, l\nc= channel: |\nsend: c, l\n").unwrap();
    let (ok, _, err) = run_in(&dir, None, &["run", "cyc.rhy"]);
    assert!(!ok && err.contains("nested too deeply"), "{err}");
    fs::write(dir.join("rep.rhy"), "u: console, text\nx= repeat: \"xyz\", 100000\np: len: x\ny= repeat: \"x\", 1000000000000\np: y\n").unwrap();
    let (_, out, _) = run_in(&dir, None, &["run", "rep.rhy"]);
    assert_eq!(out, "300000\nfail: repeat: the text would be longer than 1000000000 characters\n");
    fs::remove_dir_all(&dir).unwrap();
}

// The loader lexes and parses files in parallel; RHYST_SEQ=1 turns that off. Both must give the same program and the same errors.
#[test]
fn parallel_loader_matches_sequential() {
    let (dir, _) = scratch("loader");
    let w = |n: &str, t: &str| fs::write(dir.join(n), t).unwrap();
    w("lib.rhy", "define: hi;\n  return: 7\nend:\n");
    w("l2.rhy", "define: second;\n  return: 8\nend:\n");
    w("bad.rhy", "define: g;\n  return: (\nend:\n");
    w("str.rhy", "define: g;\n  return: \"abc\nend:\n");
    w("ok.rhy", "u: console\nuse: ./lib.rhy\np: hi: |\n");
    w("oneline.rhy", "u: console\nuse: ./lib.rhy; use: ./l2.rhy\np: hi: |\np: second: |\n");
    w("late.rhy", "u: console\nx= 1; use: ./lib.rhy\np: hi: |\n");
    w("both.rhy", "u: console\nuse: ./lib.rhy, ./l2.rhy\np: hi: |\n");
    w("perr.rhy", "u: console\nuse: ./bad.rhy\np: g: |\n");
    w("serr.rhy", "u: console\nuse: ./str.rhy\np: g: |\n");
    w("missing.rhy", "u: console\nuse: ./nope.rhy\np: 1\n");
    w("comment.rhy", "u: console // use: ./nope.rhy\n// use: ./nope2.rhy\np: 1\n");
    for f in ["ok", "oneline", "late", "both", "perr", "serr", "missing", "comment"] {
        for json in [false, true] {
            let mut results = Vec::new();
            for seq in [true, false] {
                let mut c = Command::new(rhyst());
                c.current_dir(&dir);
                if json { c.arg("--json"); }
                c.args(["build", &format!("{f}.rhy"), "-o", "out"]);
                if seq { c.env("RHYST_SEQ", "1"); }
                let o = c.output().unwrap();
                let bin = if o.status.success() { fs::read(dir.join("out")).unwrap() } else { Vec::new() };
                results.push((o.status.code(), o.stdout, String::from_utf8_lossy(&o.stderr).replace('\r', ""), bin));
            }
            assert_eq!(results[0], results[1], "{f} (json {json}) differs between the sequential and the parallel loader");
        }
    }
    let (ok, out, _) = run_in(&dir, None, &["run", "oneline.rhy"]);
    assert!(ok && out == "7\n8\n", "{out}");
    let (ok, _, err) = run_in(&dir, None, &["check", "perr.rhy"]);
    assert!(!ok && err.contains("unexpected character '('") && err.contains("bad.rhy:2"), "{err}");
    fs::remove_dir_all(&dir).unwrap();
}
