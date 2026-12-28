// Rhyst runtime: freestanding (no libc), x86_64. Direct syscalls on Linux; on Windows the same calls go through win.rs.
#![no_std]
#![no_main]
#![allow(static_mut_refs, clippy::missing_safety_doc)]
extern crate alloc;
use alloc::{collections::BTreeMap, format, string::String, string::ToString, vec::Vec};
use core::alloc::{GlobalAlloc, Layout};
use core::arch::{asm, global_asm};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};

#[cfg(gui)]
mod gui;
#[cfg(windows)]
mod win;
#[cfg(windows)]
use win::sys;
#[cfg(not(windows))]
unsafe fn sys(n: usize, a: usize, b: usize, c: usize, d: usize, e: usize, f: usize) -> isize {
    let r: isize;
    asm!("syscall", inlateout("rax") n as isize => r, in("rdi") a, in("rsi") b, in("rdx") c,
         in("r10") d, in("r8") e, in("r9") f, out("rcx") _, out("r11") _);
    r
}
// Memory with its pages already in place, which costs less than faulting them in one at a time.
#[cfg(not(windows))]
unsafe fn mmap_now(len: usize) -> usize {
    let p = sys(9, 0, len, 3, 0x22 | 0x8000, usize::MAX, 0);
    if p < 0 { die("out of memory") }
    p as usize
}
#[cfg(windows)]
unsafe fn mmap_now(len: usize) -> usize { mmap(len) }
unsafe fn mmap(len: usize) -> usize {
    let p = sys(9, 0, len, 3, 0x22, usize::MAX, 0);
    if p < 0 { die("out of memory") }
    p as usize
}
unsafe fn out(fd: usize, mut b: &[u8]) {
    while !b.is_empty() {
        let n = sys(1, fd, b.as_ptr() as usize, b.len(), 0, 0, 0);
        if n <= 0 { return }
        b = &b[n as usize..];
    }
}
fn die(msg: &str) -> ! {
    unsafe {
        out(2, b"error: "); out(2, msg.as_bytes()); out(2, b"\n");
        sys(231, 1, 0, 0, 0, 0, 0);
    }
    loop {}
}
// RHYST_JSON=1 in the environment (set by `rhyst --json run`): a run-time error is one JSON line, like the compile errors.
#[cfg(not(windows))]
unsafe fn json_errors() -> bool {
    let mut i = *(ARGV as *const usize) + 2;
    loop {
        let p = *(ARGV as *const usize).add(i) as *const u8;
        if p.is_null() { return false }
        let e = core::slice::from_raw_parts(p, strlen(p));
        if e.len() > 11 && e.starts_with(b"RHYST_JSON=") && e != b"RHYST_JSON=0" { return true }
        i += 1;
    }
}
#[cfg(windows)]
unsafe fn json_errors() -> bool { false }
fn json_str(t: &str, o: &mut alloc::string::String) {
    o.push('"');
    for ch in t.chars() {
        match ch {
            '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), '\n' => o.push_str("\\n"), '\t' => o.push_str("\\t"), '\r' => {}
            c if (c as u32) < 0x20 => o.push_str(&alloc::format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
}
// loc is "file:line" then a new line, three spaces, a bar, two spaces, and the source line.
unsafe fn die_json(msg: &str, loc: Option<&str>) -> ! {
    let mut o = alloc::string::String::from("{\"error\":true,\"runtime\":true,\"message\":");
    json_str(msg, &mut o);
    let (mut file, mut line, mut src) = ("", 0u64, "");
    if let Some(l) = loc {
        let (w, s) = l.split_once("\n   |  ").unwrap_or((l, ""));
        src = s;
        match w.rsplit_once(':') { Some((f, n)) => { file = f; line = n.parse().unwrap_or(0) } None => file = w }
    }
    o.push_str(",\"file\":"); json_str(file, &mut o);
    o.push_str(&alloc::format!(",\"line\":{},\"source\":", line)); json_str(src.trim(), &mut o);
    o.push_str("}\n");
    out(2, o.as_bytes());
    sys(231, 1, 0, 0, 0, 0, 0);
    loop {}
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { die("internal runtime error") }
#[no_mangle] pub extern "C" fn rust_eh_personality() {}
#[no_mangle] pub extern "C" fn _Unwind_Resume() -> ! { die("unwind") }
// Small copies and fills are done with plain moves: "rep movsb" has a start-up cost of dozens of cycles.
// Volatile accesses keep the compiler from turning these loops back into calls to themselves.
#[no_mangle] pub unsafe extern "C" fn memcpy(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    use core::ptr::{read_volatile as rd, write_volatile as wr};
    if n >= 512 {
        asm!("rep movsb", inout("rdi") d => _, inout("rsi") s => _, inout("rcx") n => _);
    } else if n >= 8 {
        let mut i = 0;
        while i + 8 <= n { wr(d.add(i) as *mut u64, rd(s.add(i) as *const u64)); i += 8 }
        // The last word overlaps the one before it, which is harmless.
        if i < n { wr(d.add(n - 8) as *mut u64, rd(s.add(n - 8) as *const u64)) }
    } else if n >= 4 {
        let (a, b) = (rd(s as *const u32), rd(s.add(n - 4) as *const u32));
        wr(d as *mut u32, a); wr(d.add(n - 4) as *mut u32, b);
    } else if n > 0 {
        let (a, b, c) = (rd(s), rd(s.add(n / 2)), rd(s.add(n - 1)));
        wr(d, a); wr(d.add(n / 2), b); wr(d.add(n - 1), c);
    }
    d
}
#[no_mangle] pub unsafe extern "C" fn memmove(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    if (d as usize) <= s as usize { return memcpy(d, s, n) }
    let mut i = n;
    while i > 0 { i -= 1; core::ptr::write_volatile(d.add(i), *s.add(i)) }
    d
}
#[no_mangle] pub unsafe extern "C" fn memset(d: *mut u8, c: i32, n: usize) -> *mut u8 {
    use core::ptr::write_volatile as wr;
    if n >= 512 {
        asm!("rep stosb", inout("rdi") d => _, inout("rcx") n => _, in("al") c as u8);
    } else if n >= 8 {
        let x = (c as u8 as u64) * 0x0101010101010101;
        let mut i = 0;
        while i + 8 <= n { wr(d.add(i) as *mut u64, x); i += 8 }
        if i < n { wr(d.add(n - 8) as *mut u64, x) }
    } else {
        for i in 0..n { wr(d.add(i), c as u8) }
    }
    d
}
#[no_mangle] pub unsafe extern "C" fn memcmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    let mut i = 0;
    // Whole words that match are skipped; the first that differs is looked at byte by byte.
    while i + 8 <= n && core::ptr::read_volatile(a.add(i) as *const u64) == core::ptr::read_volatile(b.add(i) as *const u64) { i += 8 }
    for i in i..n {
        let (x, y) = (core::ptr::read_volatile(a.add(i)), core::ptr::read_volatile(b.add(i)));
        if x != y { return x as i32 - y as i32 }
    }
    0
}
#[no_mangle] pub unsafe extern "C" fn bcmp(a: *const u8, b: *const u8, n: usize) -> i32 { memcmp(a, b, n) }
#[no_mangle] pub unsafe extern "C" fn strlen(a: *const u8) -> usize {
    let mut n = 0;
    while core::ptr::read_volatile(a.add(n)) != 0 { n += 1 }
    n
}

// Allocator for the runtime's own temporaries (not Rhyst values).
struct Heap;
static HEAP_LOCK: AtomicBool = AtomicBool::new(false);
static mut BINS: [usize; 13] = [0; 13];
fn bin(l: &Layout) -> usize { l.size().max(l.align()).max(16).next_power_of_two() }
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let s = bin(&l);
        if s > 65536 { return mmap(s) as *mut u8 }
        while HEAP_LOCK.swap(true, SeqCst) { core::hint::spin_loop() }
        let b = &mut BINS[s.trailing_zeros() as usize - 4];
        if *b == 0 {
            let c = mmap(262144);
            for p in (c..c + 262144).step_by(s) { *(p as *mut usize) = *b; *b = p }
        }
        let p = *b;
        *b = *(p as *const usize);
        HEAP_LOCK.store(false, SeqCst);
        p as *mut u8
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let s = bin(&l);
        if s > 65536 { sys(11, p as usize, s, 0, 0, 0, 0); return }
        while HEAP_LOCK.swap(true, SeqCst) { core::hint::spin_loop() }
        let b = &mut BINS[s.trailing_zeros() as usize - 4];
        *(p as *mut usize) = *b; *b = p as usize;
        HEAP_LOCK.store(false, SeqCst);
    }
}
#[global_allocator] static A: Heap = Heap;

// ---- values ----
type V = u64;
const NONE: V = 2; const FALSE: V = 4; const TRUE: V = 6;
const STR: u64 = 1; const DEC: u64 = 2; const LIST: u64 = 3; const MAP: u64 = 4;
const REC: u64 = 5; const FAIL: u64 = 6; const CHAN: u64 = 7; const BUF: u64 = 8;
// Bytes keep their data in a RAW object, which the collector doesn't look inside.
const BYTES: u64 = 9; const RAW: u64 = 10;
// Header of an object the compiler freed. It stays in `objs` until the next sweep.
const FREED: u64 = 0xff;
const IMAX: i128 = (1 << 62) - 1;
const IMIN: i128 = -(1 << 62);

#[repr(C)]
pub struct Ctx {
    rt: usize, globals: *mut V, loc: V, limit: usize, bail: usize, // offsets used by generated code
    top: usize, nglobals: usize,
    // Stack to unwind to on an error, while running loop passes ahead of their turn.
    speculating: usize,
    // Small objects live in 256 KB chunks of equal slots, sorted by address. Big ones are mapped on their own.
    chunks: Vec<(usize, usize)>, big: Vec<usize>,
    free: [Vec<usize>; 8], dirty: [Vec<usize>; 8], bump: [usize; 8], bump_end: [usize; 8], since: usize, threshold: usize,
    // Freed big blocks (8 KB to 1 MB, sizes are powers of two) wait here to be handed out again: no system call, no page faults.
    pool: [Vec<usize>; 8], pooled: usize,
    // Big blocks are counted on their own: a program that makes big texts in a loop collects often, but the sizes are scaled with what is alive.
    big_since: usize, big_limit: usize,
}
const CHUNK: usize = 1 << 18;
const BIG_POOL: usize = 1 << 20;
fn is_int(v: V) -> bool { v & 1 == 1 }
fn int(i: i64) -> V { ((i << 1) | 1) as u64 }
fn un(v: V) -> i64 { (v as i64) >> 1 }
fn b(x: bool) -> V { if x { TRUE } else { FALSE } }
unsafe fn kind(v: V) -> u64 { if v & 1 == 1 || v < 4096 { 0 } else { *(v as *const u64) } }
unsafe fn w(v: V, i: usize) -> u64 { *(v as *const u64).add(2 + i) }
unsafe fn setw(v: V, i: usize, x: u64) { *(v as *mut u64).add(2 + i) = x }

impl Ctx {
    unsafe fn new(globals: *mut V, n: usize, top: usize, limit: usize) -> Ctx {
        Ctx { rt: rt as usize, globals, loc: 0, limit, bail: 0, top, nglobals: n, speculating: 0,
              chunks: Vec::new(), big: Vec::new(), free: Default::default(), dirty: Default::default(), bump: [0; 8], bump_end: [0; 8], since: 0, threshold: 64 << 20, pool: Default::default(), pooled: 0, big_since: 0, big_limit: 32 << 20 }
    }
    unsafe fn alloc(&mut self, k: u64, words: usize) -> V {
        let bytes = ((words + 2) * 8 + 15) & !15;
        if self.since > self.threshold || self.big_since > self.big_limit { self.gc() }
        let size = if bytes <= 4096 { bytes.next_power_of_two().max(32) } else if bytes <= BIG_POOL { bytes.next_power_of_two() } else { (bytes + 4095) & !4095 };
        self.since += size;
        let mut fresh = false;
        let p = if size <= 4096 {
            let c = size.trailing_zeros() as usize - 5;
            // Slots in `free` are zero. Slots in `dirty` (released temporaries) are cleared when they are handed out.
            fresh = true;
            if let Some(q) = self.free[c].pop() { q }
            else if let Some(q) = self.dirty[c].pop() {
                memset(q as *mut u8, 0, size);
                *(q as *mut u64) = k;
                *(q as *mut u64).add(1) = size as u64;
                return q as V;
            } else {
                if self.bump[c] == self.bump_end[c] {
                    let chunk = mmap_now(CHUNK);
                    let at = self.chunks.partition_point(|x| x.0 < chunk);
                    self.chunks.insert(at, (chunk, size));
                    self.bump[c] = chunk;
                    self.bump_end[c] = chunk + CHUNK;
                }
                let q = self.bump[c];
                self.bump[c] = q + size;
                q
            }
        } else {
            self.big_since += size;
            let pooled = if size <= BIG_POOL { self.pool[size.trailing_zeros() as usize - 13].pop() } else { None };
            let p = match pooled {
                Some(q) => { self.pooled -= size; fresh = false; q }
                None => { fresh = true; mmap(size) }
            };
            self.big.push(p);
            p
        };
        // Pages from the system are already zero.
        if !fresh { memset(p as *mut u8, 0, size); }
        *(p as *mut u64) = k;
        *(p as *mut u64).add(1) = size as u64;
        p as V
    }
    /// Releases a temporary at the point where the compiler knows it died.
    unsafe fn release(&mut self, v: V) {
        let k = kind(v);
        if k != STR && k != DEC { return }
        let size = *(v as *const usize).add(1);
        if size > 4096 { return }
        *(v as *mut u64) = FREED;
        self.dirty[size.trailing_zeros() as usize - 5].push(v as usize);
        self.since = self.since.saturating_sub(size);
    }
    #[inline(never)]
    unsafe fn gc(&mut self) {
        let mut regs = [0usize; 8];
        asm!("mov [{p}], rbx", "mov [{p}+8], rbp", "mov [{p}+16], r12", "mov [{p}+24], r13",
             "mov [{p}+32], r14", "mov [{p}+40], r15", "mov [{p}+48], rdi", "mov [{p}+56], rsi", p = in(reg) regs.as_mut_ptr());
        let sp: usize;
        asm!("mov {}, rsp", out(reg) sp);
        self.big.sort_unstable();
        let mut marks: Vec<Vec<u64>> = self.chunks.iter().map(|c| alloc::vec![0u64; (CHUNK / c.1 + 63) / 64]).collect();
        let mut big_marked: Vec<bool> = alloc::vec![false; self.big.len()];
        let mut roots: Vec<usize> = Vec::new();
        roots.extend_from_slice(&regs);
        let mut p = sp & !7;
        while p < self.top { roots.push(*(p as *const usize)); p += 8 }
        for i in 0..self.nglobals { roots.push(*self.globals.add(i) as usize) }
        let chunks = &self.chunks;
        let big = &self.big;
        // The stack and registers may hold pointers into the middle of an object; object fields never do.
        let mut visit = |x: usize, roots: bool, work: &mut Vec<usize>| {
            if x < 4096 || (!roots && x & 15 != 0) { return }
            let i = chunks.partition_point(|c| c.0 <= x);
            let o;
            if i > 0 && x < chunks[i - 1].0 + CHUNK {
                let (base, size) = chunks[i - 1];
                let slot = (x - base) / size;
                o = base + slot * size;
                let k = *(o as *const u64);
                if k == 0 || k == FREED { return }
                let (word, bit) = (slot / 64, slot % 64);
                if marks[i - 1][word] >> bit & 1 == 1 { return }
                marks[i - 1][word] |= 1 << bit;
            } else {
                let j = big.partition_point(|&b| b <= x);
                if j == 0 { return }
                o = big[j - 1];
                if x >= o + *(o as *const usize).add(1) || big_marked[j - 1] { return }
                big_marked[j - 1] = true;
            }
            let k = *(o as *const u64);
            if k == STR || k == DEC || k == CHAN || k == RAW { return }
            let size = *(o as *const usize).add(1);
            for j in 2..size / 8 { work.push(*(o as *const usize).add(j)) }
        };
        let mut work: Vec<usize> = Vec::new();
        for x in roots {
            visit(x, true, &mut work);
            while let Some(y) = work.pop() { visit(y, false, &mut work) }
        }
        let mut live = 0;
        for f in self.free.iter_mut() { f.clear() }
        for f in self.dirty.iter_mut() { f.clear() }
        // Every slot not in use is now in `free`, the part of a chunk nobody has used yet included.
        self.bump = [0; 8]; self.bump_end = [0; 8];
        for (i, &(base, size)) in self.chunks.iter().enumerate() {
            let c = size.trailing_zeros() as usize - 5;
            let n = CHUNK / size;
            for slot in (0..n).rev() {
                let o = base + slot * size;
                if marks[i][slot / 64] >> (slot % 64) & 1 == 1 { live += size }
                else {
                    // A slot that held an object (or a released one) is cleared now, so every free slot is zero.
                    if *(o as *const u64) != 0 { memset(o as *mut u8, 0, size); }
                    self.free[c].push(o);
                }
            }
        }
        let mut j = 0;
        let (pool, pooled) = (&mut self.pool, &mut self.pooled);
        self.big.retain(|&o| {
            let keep = big_marked[j]; j += 1;
            let size = *(o as *const usize).add(1);
            if keep { live += size }
            else if size <= BIG_POOL && *pooled < (128 << 20) { pool[size.trailing_zeros() as usize - 13].push(o); *pooled += size; }
            else { sys(11, o, size, 0, 0, 0, 0); }
            keep
        });
        self.since = 0;
        self.big_since = 0;
        self.threshold = (live * 2).max(64 << 20);
        self.big_limit = (live * 2).max(32 << 20);
    }
    unsafe fn str(&mut self, s: &str) -> V {
        let v = self.alloc(STR, 1 + (s.len() + 7) / 8);
        setw(v, 0, s.len() as u64);
        memcpy((v as *mut u8).add(24), s.as_ptr(), s.len());
        v
    }
    unsafe fn list(&mut self, items: &[V]) -> V {
        // The first buffer lives inside the list's own slot, right after its four fields, so
        // `buf + 16` is where the items start. The slot is scanned whole, so the collector sees them.
        let l = self.alloc(LIST, 4 + items.len().max(2));
        let cap = (*(l as *const usize).add(1) - 48) / 8;
        let buf = l + 32;
        for (i, x) in items.iter().enumerate() { setw(buf, i, *x) }
        setw(l, 0, items.len() as u64); setw(l, 1, cap as u64); setw(l, 2, buf);
        l
    }
    unsafe fn push(&mut self, l: V, x: V) {
        let (n, cap) = (w(l, 0) as usize, w(l, 1) as usize);
        if n == cap {
            let nb = self.alloc(BUF, cap * 2);
            let old = w(l, 2);
            for i in 0..n { setw(nb, i, w(old, i)) }
            // An outgrown inline buffer is cleared so it keeps nothing alive.
            if old == l + 32 { memset((old as *mut u8).add(16), 0, n * 8); }
            setw(l, 2, nb); setw(l, 1, cap as u64 * 2);
        }
        setw(w(l, 2), n, x); setw(l, 0, n as u64 + 1);
    }
    unsafe fn bytes(&mut self, data: &[u8]) -> V {
        let cap = data.len().max(16);
        let buf = self.alloc(RAW, (cap + 7) / 8);
        memcpy((buf as *mut u8).add(16), data.as_ptr(), data.len());
        let v = self.alloc(BYTES, 4);
        setw(v, 0, data.len() as u64); setw(v, 1, cap as u64); setw(v, 2, buf);
        v
    }
    unsafe fn extend(&mut self, v: V, data: &[u8]) {
        let (n, cap) = (w(v, 0) as usize, w(v, 1) as usize);
        if n + data.len() > cap {
            let grown = (n + data.len()).max(cap * 2);
            let buf = self.alloc(RAW, (grown + 7) / 8);
            memcpy((buf as *mut u8).add(16), raw(v).as_ptr(), n);
            setw(v, 2, buf); setw(v, 1, grown as u64);
        }
        memcpy((w(v, 2) as *mut u8).add(16 + n), data.as_ptr(), data.len());
        setw(v, 0, (n + data.len()) as u64);
    }
    /// A deep copy of the lists, maps and records in `v`, marked read-only. What is already frozen is shared.
    unsafe fn freeze(&mut self, v: V, seen: &mut BTreeMap<V, V>) -> V {
        let k = kind(v);
        if !matches!(k, LIST | MAP | REC | BYTES) || is_frozen(v) { return v }
        if let Some(&done) = seen.get(&v) { return done }
        if k == BYTES {
            let new = self.bytes(raw(v));
            setw(new, 3, 1);
            seen.insert(v, new);
            return new
        }
        if k == REC {
            // A record is frozen when its field list is.
            let new = self.alloc(REC, 3);
            seen.insert(v, new);
            setw(new, 0, w(v, 0)); setw(new, 1, w(v, 1));
            let f = self.freeze(w(v, 2), seen); setw(new, 2, f);
            return new
        }
        let new = if k == LIST { self.list(items(v)) } else { self.alloc(MAP, 4) };
        seen.insert(v, new);
        if k == LIST {
            for i in 0..items(new).len() { let x = self.freeze(items(new)[i], seen); setw(w(new, 2), i, x) }
        } else {
            for i in 0..2 { let x = self.freeze(w(v, i), seen); setw(new, i, x) }
            self.reindex(new);
        }
        setw(new, 3, 1);
        new
    }
    unsafe fn err(&self, msg: &str) -> ! {
        // Which error is reported is decided by rerunning the loop in order.
        if self.speculating != 0 { give_up(self.speculating) }
        if json_errors() { die_json(msg, if self.loc != 0 { Some(s(self.loc)) } else { None }) }
        if self.loc != 0 { die(&format!("{}\n  --> {}", msg, s(self.loc))) }
        die(msg)
    }
    unsafe fn dec(&mut self, m: i128, scale: u32) -> V {
        let v = self.alloc(DEC, 3);
        setw(v, 0, m as u64); setw(v, 1, (m >> 64) as u64); setw(v, 2, scale as u64);
        v
    }
    unsafe fn num(&mut self, m: i128, mut scale: u32) -> V {
        let mut m = m;
        if let Ok(mut small) = i64::try_from(m) {
            // 128-bit division is a library call, so trim trailing zeros in 64 bits when possible.
            while scale > 0 && small % 10 == 0 { small /= 10; scale -= 1 }
            m = small as i128;
        }
        while scale > 0 && m % 10 == 0 { m /= 10; scale -= 1 }
        if scale == 0 {
            if m > IMAX || m < IMIN { self.err("integer overflow") }
            int(m as i64)
        } else { self.dec(m, scale) }
    }
    unsafe fn map(&mut self) -> V {
        let (k, v) = (self.list(&[]), self.list(&[]));
        let m = self.alloc(MAP, 4);
        setw(m, 0, k); setw(m, 1, v);
        m
    }
    unsafe fn put(&mut self, m: V, key: V, val: V) {
        if let Some(i) = mfind(m, key) { return setw(w(w(m, 1), 2), i, val) }
        self.push(w(m, 0), key); self.push(w(m, 1), val);
        let (n, idx) = (items(w(m, 0)).len(), w(m, 2));
        if idx != 0 && n * 2 <= w(idx, 0) as usize { index_add(idx, key, n - 1) } else { self.reindex(m) }
    }
    /// Small maps are scanned. Larger ones get an open-addressed table of key positions in word 2.
    unsafe fn reindex(&mut self, m: V) {
        let n = items(w(m, 0)).len();
        if n <= 8 { return }
        let cap = (n * 2).next_power_of_two();
        let idx = self.alloc(BUF, cap + 1);
        setw(idx, 0, cap as u64);
        for (i, k) in items(w(m, 0)).iter().enumerate() { index_add(idx, *k, i) }
        setw(m, 2, idx);
    }
    unsafe fn fail(&mut self, msg: &str) -> V {
        let t = self.str(msg);
        let f = self.alloc(FAIL, 1);
        setw(f, 0, t);
        f
    }
}
unsafe fn s<'a>(v: V) -> &'a str {
    core::str::from_utf8_unchecked(core::slice::from_raw_parts((v as *const u8).add(24), w(v, 0) as usize))
}
unsafe fn items<'a>(l: V) -> &'a [V] {
    core::slice::from_raw_parts((w(l, 2) as *const V).add(2), w(l, 0) as usize)
}
unsafe fn raw<'a>(v: V) -> &'a [u8] {
    core::slice::from_raw_parts((w(v, 2) as *const u8).add(16), w(v, 0) as usize)
}
unsafe fn find(l: V, key: V) -> Option<usize> { items(l).iter().position(|&x| eq(x, key)) }
static mut SEED: u64 = 0;
/// Values that are `eq` must hash the same. Mutable keys (lists, maps, records) hash by kind only.
unsafe fn hash(v: V) -> u64 {
    let k = kind(v);
    let mut h = SEED ^ match k {
        0 => v,
        STR => s(v).bytes().fold(SEED ^ 0xcbf29ce484222325, |h, x| (h ^ x as u64).wrapping_mul(0x100000001b3)),
        DEC => w(v, 0) ^ w(v, 1).rotate_left(21) ^ w(v, 2).rotate_left(42),
        _ => k,
    };
    h = (h ^ h >> 33).wrapping_mul(0xff51afd7ed558ccd);
    h ^ h >> 33
}
unsafe fn index_add(idx: V, key: V, pos: usize) {
    let mask = w(idx, 0) as usize - 1;
    let mut j = hash(key) as usize & mask;
    while w(idx, j + 1) != 0 { j = (j + 1) & mask }
    setw(idx, j + 1, int(pos as i64));
}
unsafe fn mfind(m: V, key: V) -> Option<usize> {
    let idx = w(m, 2);
    if idx == 0 { return find(w(m, 0), key) }
    let mask = w(idx, 0) as usize - 1;
    let keys = items(w(m, 0));
    let mut j = hash(key) as usize & mask;
    loop {
        let slot = w(idx, j + 1);
        if slot == 0 { return None }
        let i = un(slot) as usize;
        if eq(keys[i], key) { return Some(i) }
        j = (j + 1) & mask;
    }
}

fn parse_num(t: &str) -> Option<(i128, u32)> {
    let t = t.trim();
    let (neg, body) = match t.strip_prefix('-') { Some(r) => (true, r), None => (false, t) };
    let (mut m, mut scale, mut dot, mut any) = (0i128, 0u32, false, false);
    for c in body.bytes() {
        match c {
            b'0'..=b'9' => {
                m = m.checked_mul(10)?.checked_add((c - b'0') as i128)?;
                any = true;
                if dot { scale += 1 }
            }
            b'.' if !dot => dot = true,
            _ => return None,
        }
    }
    if !any || scale > 36 { return None }
    Some((if neg { -m } else { m }, scale))
}
unsafe fn as_num(v: V) -> Option<(i128, u32)> {
    if is_int(v) { return Some((un(v) as i128, 0)) }
    if kind(v) == DEC { return Some((w(v, 0) as i128 | (w(v, 1) as i128) << 64, w(v, 2) as u32)) }
    None
}
fn align(c: &Ctx, a: (i128, u32), b: (i128, u32)) -> (i128, i128, u32) {
    let sc = a.1.max(b.1);
    let up = |x: (i128, u32)| 10i128.checked_pow(sc - x.1).and_then(|p| x.0.checked_mul(p));
    match (up(a), up(b)) { (Some(x), Some(y)) => (x, y, sc), _ => unsafe { c.err("number overflow") } }
}
unsafe fn eq(a: V, b: V) -> bool {
    if a == b { return true }
    match (kind(a), kind(b)) {
        (STR, STR) => s(a) == s(b),
        (DEC, DEC) => as_num(a) == as_num(b),
        (BYTES, BYTES) => raw(a) == raw(b),
        (LIST, LIST) | (MAP, MAP) | (REC, REC) => eq_in(a, b, &mut Vec::new()),
        _ => false,
    }
}
/// `open` holds the pairs already being compared: meeting one again means the two values loop the same way so far.
unsafe fn eq_in(a: V, b: V, open: &mut Vec<(V, V)>) -> bool {
    if a == b { return true }
    let k = kind(a);
    if k != kind(b) || !matches!(k, LIST | MAP | REC) { return eq(a, b) }
    if open.contains(&(a, b)) { return true }
    open.push((a, b));
    let same = match k {
        LIST => items(a).len() == items(b).len() && items(a).iter().zip(items(b)).all(|(x, y)| eq_in(*x, *y, open)),
        MAP => items(w(a, 0)).len() == items(w(b, 0)).len() && items(w(a, 0)).iter().enumerate()
            .all(|(i, k)| mfind(b, *k).map_or(false, |j| eq_in(items(w(a, 1))[i], items(w(b, 1))[j], open))),
        _ => s(w(a, 0)) == s(w(b, 0)) && eq_in(w(a, 2), w(b, 2), open),
    };
    open.pop();
    same
}
unsafe fn show(v: V, o: &mut String, quote: bool) { show_in(v, o, quote, &mut Vec::new()) }
/// `open` holds the lists, maps and records being printed, so one that contains itself ends in `...`.
unsafe fn show_in(v: V, o: &mut String, quote: bool, open: &mut Vec<V>) {
    if is_int(v) { o.push_str(&un(v).to_string()); return }
    match v { NONE => return o.push_str("none"), TRUE => return o.push_str("true"), FALSE => return o.push_str("false"), _ => {} }
    let k = kind(v);
    if matches!(k, LIST | MAP | REC) {
        if open.contains(&v) { return o.push_str(match k { LIST => "[...]", MAP => "{...}", _ => "(...)" }) }
        open.push(v);
    }
    match k {
        STR => if quote { o.push('"'); o.push_str(s(v)); o.push('"') } else { o.push_str(s(v)) },
        DEC => {
            let (m, sc) = as_num(v).unwrap();
            // Written from the digits: 10 to the power of the scale doesn't always fit in a number.
            let digits = format!("{:0w$}", m.unsigned_abs(), w = sc as usize + 1);
            let (whole, frac) = digits.split_at(digits.len() - sc as usize);
            if m < 0 { o.push('-') }
            o.push_str(whole); o.push('.'); o.push_str(frac);
        }
        LIST => {
            o.push('[');
            for (i, x) in items(v).iter().enumerate() { if i > 0 { o.push_str(", ") } show_in(*x, o, true, open) }
            o.push(']');
        }
        MAP => {
            o.push('{');
            for (i, k) in items(w(v, 0)).iter().enumerate() {
                if i > 0 { o.push_str(", ") }
                show_in(*k, o, false, open); o.push_str(": "); show_in(items(w(v, 1))[i], o, true, open)
            }
            o.push('}');
        }
        REC => {
            o.push_str(s(w(v, 0)));
            let f = items(w(v, 2));
            if !f.is_empty() {
                o.push('(');
                for (i, (n, x)) in s(w(v, 1)).split(',').zip(f).enumerate() {
                    if i > 0 { o.push_str(", ") }
                    o.push_str(n); o.push_str(": "); show_in(*x, o, true, open)
                }
                o.push(')');
            }
        }
        BYTES => {
            let d = raw(v);
            o.push_str("bytes[");
            for (i, x) in d.iter().take(64).enumerate() {
                if i > 0 { o.push(' ') }
                o.push_str(&format!("{:02x}", x));
            }
            if d.len() > 64 { o.push_str(&format!(" ... {} in all", d.len())) }
            o.push(']');
        }
        FAIL => { o.push_str("fail: "); show_in(w(v, 0), o, false, open) }
        CHAN => o.push_str("channel"),
        _ => o.push('?'),
    }
    if matches!(k, LIST | MAP | REC) { open.pop(); }
}
unsafe fn text(v: V) -> String { let mut o = String::new(); show(v, &mut o, false); o }
unsafe fn cat(c: &mut Ctx, a: V, b: V) -> V {
    // Text is used in place and ints are formatted on the stack, so the result is the only allocation.
    let mut ba = [0u8; 24];
    let mut bb = [0u8; 24];
    let (ha, hb);
    let x: &str = match piece(a, &mut ba) { Some(t) => t, None => { ha = text(a); &ha } };
    let y: &str = match piece(b, &mut bb) { Some(t) => t, None => { hb = text(b); &hb } };
    let n = x.len() + y.len();
    let v = c.alloc(STR, 1 + (n + 7) / 8);
    setw(v, 0, n as u64);
    memcpy((v as *mut u8).add(24), x.as_ptr(), x.len());
    memcpy((v as *mut u8).add(24 + x.len()), y.as_ptr(), y.len());
    v
}
unsafe fn piece<'a>(v: V, buf: &'a mut [u8; 24]) -> Option<&'a str> {
    if is_int(v) {
        let n = un(v);
        let mut m = n.unsigned_abs();
        let mut i = 24;
        loop {
            i -= 1;
            buf[i] = b'0' + (m % 10) as u8;
            m /= 10;
            if m == 0 { break }
        }
        if n < 0 { i -= 1; buf[i] = b'-' }
        return Some(core::str::from_utf8_unchecked(&buf[i..]));
    }
    if kind(v) == STR { Some(s(v)) } else { None }
}
unsafe fn type_name(v: V) -> &'static str {
    if is_int(v) { return "int" }
    match v { NONE => return "none", TRUE | FALSE => return "bool", _ => {} }
    match kind(v) { STR => "text", DEC => "decimal", LIST => "list", MAP => "map", FAIL => "fail", CHAN => "channel", BYTES => "bytes", _ => "record" }
}

unsafe fn arith(c: &mut Ctx, op: usize, a: V, b: V) -> V {
    // Two ints: the answer without going through decimals. Anything unusual takes the long way below.
    if is_int(a) && is_int(b) {
        let (x, y) = (un(a), un(b));
        let r = match op {
            0 => x.checked_add(y),
            1 => x.checked_sub(y),
            2 => x.checked_mul(y),
            3 if y != 0 && x % y == 0 => Some(x / y),
            4 if y != 0 => Some(x % y),
            _ => None,
        };
        if let Some(r) = r { if (r as i128) >= IMIN && (r as i128) <= IMAX { return int(r) } }
    }
    let conv = |v: V| if kind(v) == STR && op == 0 { parse_num(s(v)) } else { as_num(v) };
    let (x, y) = match (conv(a), conv(b)) {
        (Some(x), Some(y)) => (x, y),
        _ => {
            if op == 0 && (kind(a) == STR || kind(b) == STR) && kind(a) != FAIL && kind(b) != FAIL {
                let t = text(a) + &text(b);
                return c.str(&t);
            }
            for v in [a, b] { if kind(v) == FAIL { c.err(&format!("unhandled {}", text(v))) } }
            c.err(&format!("can't do math on {} and {}", type_name(a), type_name(b)))
        }
    };
    let r = match op {
        0 | 1 => { let (p, q, sc) = align(c, x, y); (if op == 0 { p.checked_add(q) } else { p.checked_sub(q) }, sc) }
        2 => (x.0.checked_mul(y.0), x.1 + y.1),
        3 => {
            if y.0 == 0 { c.err("division by zero") }
            // Exact where possible, otherwise up to 18 decimal places.
            let (mut p, q, _) = align(c, x, y);
            let mut sc = 0;
            while p % q != 0 && sc < 18 {
                match p.checked_mul(10) { Some(n) => { p = n; sc += 1 } None => break }
            }
            (Some(p / q), sc)
        }
        _ => {
            if y.0 == 0 { c.err("division by zero") }
            let (p, q, sc) = align(c, x, y); (p.checked_rem(q), sc)
        }
    };
    match r.0 { Some(m) => c.num(m, r.1), None => c.err("number overflow") }
}
unsafe fn compare(c: &Ctx, a: V, b: V) -> core::cmp::Ordering {
    if kind(a) == STR && kind(b) == STR { return s(a).cmp(s(b)) }
    match (as_num(a), as_num(b)) {
        (Some(x), Some(y)) => { let (p, q, _) = align(c, x, y); p.cmp(&q) }
        _ => wrong(c, if kind(a) == FAIL { a } else { b }, format!("can't compare {} with {}", type_name(a), type_name(b))),
    }
}

// ---- threads and channels ----
static LOCK: AtomicBool = AtomicBool::new(false);
static SEQ: AtomicU32 = AtomicU32::new(0);
static mut QUEUES: Vec<alloc::collections::VecDeque<Vec<u8>>> = Vec::new();
static mut LIVE: usize = 1;
static mut WAITING: usize = 0;
static TASKS: AtomicU32 = AtomicU32::new(0);
fn lock() { while LOCK.swap(true, SeqCst) { core::hint::spin_loop() } }
fn unlock() { LOCK.store(false, SeqCst) }
fn wake() {
    SEQ.fetch_add(1, SeqCst);
    unsafe { sys(202, &SEQ as *const _ as usize, 1, i32::MAX as usize, 0, 0, 0); }
}
unsafe fn pack(c: &Ctx, v: V, o: &mut Vec<u8>) { pack_in(c, v, o, 0) }
// A value that contains itself (or is nested absurdly deep) would run the stack out: say so instead.
unsafe fn pack_in(c: &Ctx, v: V, o: &mut Vec<u8>, depth: usize) {
    if depth > 20000 { c.err("this value is nested too deeply to send to another task (does it contain itself?)") }
    let k = kind(v);
    o.push(k as u8);
    match k {
        0 => o.extend_from_slice(&v.to_le_bytes()),
        STR => { o.extend_from_slice(&w(v, 0).to_le_bytes()); o.extend_from_slice(s(v).as_bytes()) }
        DEC => for i in 0..3 { o.extend_from_slice(&w(v, i).to_le_bytes()) },
        CHAN => o.extend_from_slice(&w(v, 0).to_le_bytes()),
        BYTES => { o.push(w(v, 3) as u8); o.extend_from_slice(&w(v, 0).to_le_bytes()); o.extend_from_slice(raw(v)) }
        LIST => { o.push(w(v, 3) as u8); o.extend_from_slice(&w(v, 0).to_le_bytes()); for x in items(v) { pack_in(c, *x, o, depth + 1) } }
        MAP => { o.push(w(v, 3) as u8); pack_in(c, w(v, 0), o, depth + 1); pack_in(c, w(v, 1), o, depth + 1) }
        REC => for i in 0..3 { pack_in(c, w(v, i), o, depth + 1) },
        FAIL => pack_in(c, w(v, 0), o, depth + 1),
        _ => c.err("this value can't be sent to another task"),
    }
}
unsafe fn unpack(c: &mut Ctx, d: &mut &[u8]) -> V {
    let k = d[0] as u64;
    *d = &d[1..];
    let mut word = |d: &mut &[u8]| { let x = u64::from_le_bytes(d[..8].try_into().unwrap()); *d = &d[8..]; x };
    match k {
        0 => word(d),
        BYTES => {
            let frozen = d[0] as u64; *d = &d[1..];
            let n = word(d) as usize;
            let v = c.bytes(&d[..n]); *d = &d[n..];
            setw(v, 3, frozen); v
        }
        STR => { let n = word(d) as usize; let v = c.str(core::str::from_utf8_unchecked(&d[..n])); *d = &d[n..]; v }
        DEC => { let (a, b, e) = (word(d), word(d), word(d)); c.dec(a as i128 | (b as i128) << 64, e as u32) }
        CHAN => { let v = c.alloc(CHAN, 1); setw(v, 0, word(d)); v }
        LIST => {
            let frozen = d[0] as u64; *d = &d[1..];
            let n = word(d); let l = c.list(&[]);
            for _ in 0..n { let x = unpack(c, d); c.push(l, x) }
            setw(l, 3, frozen); l
        }
        MAP => {
            let frozen = d[0] as u64; *d = &d[1..];
            let (a, b) = (unpack(c, d), unpack(c, d));
            let m = c.alloc(MAP, 4); setw(m, 0, a); setw(m, 1, b); setw(m, 3, frozen); c.reindex(m); m
        }
        REC => { let (a, b, e) = (unpack(c, d), unpack(c, d), unpack(c, d)); let r = c.alloc(REC, 3); setw(r, 0, a); setw(r, 1, b); setw(r, 2, e); r }
        _ => { let m = unpack(c, d); let f = c.alloc(FAIL, 1); setw(f, 0, m); f }
    }
}
struct Task { code: usize, globals: usize, nglobals: usize, args: Vec<u8>, n: usize, stack: usize }
const STACK: usize = 256 << 20;
#[cfg(windows)]
global_asm!(
    // enter(ctx, code, args, unused) -> value. Threads are created with their full stack already.
    ".globl enter", "enter:",
    "push rbp", "mov rbp, rsp", "push rbx", "push r12", "push r13", "push r14", "push r15", "sub rsp, 8",
    "mov r15, rdi", "call rsi",
    "lea rsp, [rbp-40]", "pop r15", "pop r14", "pop r13", "pop r12", "pop rbx", "pop rbp", "ret",
);
#[cfg(windows)]
unsafe fn clone_task(_stack_top: usize, task: *mut Task) -> isize {
    unsafe extern "sysv64" fn go(t: usize) { task_main(t as *mut Task) }
    win::spawn(go, task as usize, 0)
}
#[cfg(not(windows))]
global_asm!(
    ".globl _start", "_start:", "mov rdi, rsp", "and rsp, -16", "call start_rs", "ud2",
    // enter(ctx, code, args, new_stack_top) -> value
    ".globl enter", "enter:",
    "push rbp", "mov rbp, rsp", "push rbx", "push r12", "push r13", "push r14", "push r15", "sub rsp, 8",
    "mov r15, rdi", "test rcx, rcx", "jz 2f", "mov rsp, rcx", "2:", "call rsi",
    "lea rsp, [rbp-40]", "pop r15", "pop r14", "pop r13", "pop r12", "pop rbx", "pop rbp", "ret",
    // clone_task(stack_top, task) starts a thread that calls task_main(task)
    ".globl clone_task", "clone_task:",
    "sub rdi, 16", "mov [rdi], rsi", "mov rax, 56", "mov rsi, rdi", "mov rdi, 0x50f00",
    "xor edx, edx", "xor r10d, r10d", "xor r8d, r8d", "syscall",
    "test rax, rax", "jnz 3f", "pop rdi", "add rsp, 8", "call task_main", "ud2", "3:", "ret",
);
extern "sysv64" {
    fn enter(ctx: *mut Ctx, code: usize, args: *const V, stack: usize) -> V;
    #[cfg(not(windows))]
    fn clone_task(stack_top: usize, task: *mut Task) -> isize;
}
#[no_mangle]
unsafe extern "sysv64" fn task_main(t: *mut Task) -> ! {
    let t = alloc::boxed::Box::from_raw(t);
    let marker = 0u8;
    let (top, limit) = if cfg!(windows) {
        let here = &marker as *const u8 as usize;
        (stack_base(), here - (STACK - (2 << 20)))
    } else { (t.stack + STACK, t.stack + (1 << 20)) };
    let mut c = Ctx::new(t.globals as *mut V, t.nglobals, top, limit);
    let mut d = &t.args[..];
    // Arguments live in a heap list so the collector can see them.
    let l = c.list(&[]);
    for _ in 0..t.n { let x = unpack(&mut c, &mut d); c.push(l, x) }
    let mut args: Vec<V> = items(l).to_vec();
    args.reverse();
    let keep = l;
    let r = enter(&mut c, t.code, args.as_ptr(), 0);
    core::hint::black_box(keep);
    if kind(r) == FAIL { c.err(&format!("task failed: {}", text(w(r, 0)))) }
    lock(); LIVE -= 1; unlock(); wake();
    TASKS.fetch_sub(1, SeqCst);
    // The stack is leaked on purpose: a thread can't unmap the stack it is running on.
    sys(60, 0, 0, 0, 0, 0, 0);
    loop {}
}
static mut ARGV: usize = 0;
#[cfg(not(windows))]
#[no_mangle]
unsafe extern "C" fn start_rs(sp: usize) -> ! {
    ARGV = sp;
    SEED = random();
    let fd = sys(2, b"/proc/self/exe\0".as_ptr() as usize, 0, 0, 0, 0, 0);
    if fd < 0 { die("can't open own executable") }
    let size = sys(8, fd as usize, 0, 2, 0, 0, 0) as usize;
    let mut t = [0u64; 4];
    sys(17, fd as usize, t.as_mut_ptr() as usize, 32, size - 32, 0, 0);
    if t[3] != 0x5453594852 { die("no Rhyst program attached to this runtime") }
    let p = sys(9, 0x10000000, t[1] as usize, 5, 0x100002, fd as usize, t[0] as usize);
    if p != 0x10000000 { die("can't map program code") }
    run_program(t[2] as usize)
}
/// Where this thread's stack ends, which is as far as the collector may scan.
unsafe fn stack_base() -> usize {
    #[cfg(windows)]
    return win::stack_base();
    #[cfg(not(windows))]
    0
}
unsafe fn run_program(n: usize) -> ! {
    let globals = mmap(n * 8 + 8) as *mut V;
    for i in 0..n { *globals.add(i) = NONE }
    let marker = 0u8;
    let (stack, top, limit) = if cfg!(windows) {
        let here = &marker as *const u8 as usize;
        (0, stack_base(), here - (STACK - (2 << 20)))
    } else {
        let s = mmap(STACK);
        (s + STACK, s + STACK, s + (1 << 20))
    };
    let mut c = Ctx::new(globals, n, top, limit);
    enter(&mut c, 0x10000000, core::ptr::null(), stack);
    loop {
        let left = TASKS.load(SeqCst);
        if left == 0 { break }
        let seq = SEQ.load(SeqCst);
        lock(); let stuck = WAITING > 0 && WAITING == LIVE - 1; unlock();
        if stuck { die("deadlock: every remaining task is waiting on receive:") }
        let ts = [0u64, 50_000_000];
        sys(202, &SEQ as *const _ as usize, 0, seq as usize, ts.as_ptr() as usize, 0, 0);
    }
    sys(231, 0, 0, 0, 0, 0, 0);
    loop {}
}

// ---- loops split across cores, and vectorised loops ----
#[cfg(windows)]
unsafe fn clone_worker(_stack_top: usize, job: *const Job, tid: *const AtomicU32) -> isize {
    unsafe extern "sysv64" fn go(j: usize) { par_main(j as *const Job) }
    win::spawn(go, job as usize, tid as usize)
}
global_asm!(
    // run_chunk(ctx, code, buf) -> 0, or 1 if the code bailed out
    ".globl run_chunk", "run_chunk:",
    "push rbp", "push rbx", "push r12", "push r13", "push r14", "push r15",
    "mov r15, rdi", "lea rax, [rip + 4f]", "push rax", "mov [r15 + 32], rsp", "mov [r15 + {spec}], rsp",
    "mov rdi, rdx", "call rsi", "add rsp, 8", "xor eax, eax", "jmp 5f",
    "4:", "mov eax, 1",
    "5:", "mov qword ptr [r15 + {spec}], 0", "pop r15", "pop r14", "pop r13", "pop r12", "pop rbx", "pop rbp", "ret",
    // clone_worker(stack_top, job, tid): a thread running par_main(job); the kernel zeroes *tid when it has exited
    ".globl give_up", "give_up:", "mov rsp, rdi", "ret",
    spec = const core::mem::offset_of!(Ctx, speculating),
);
#[cfg(not(windows))]
global_asm!(
    ".globl clone_worker", "clone_worker:",
    "sub rdi, 16", "mov [rdi], rsi", "mov r10, rdx", "mov rax, 56", "mov rsi, rdi", "mov rdi, 0x350f00",
    "xor r8d, r8d", "syscall",
    "test rax, rax", "jnz 6f", "pop rdi", "add rsp, 8", "call par_main",
    "xor edi, edi", "mov eax, 60", "syscall", "6:", "ret",
);
extern "sysv64" {
    fn give_up(stack: usize) -> !;
    fn run_chunk(ctx: *mut Ctx, code: usize, buf: *mut V) -> usize;
    #[cfg(not(windows))]
    fn clone_worker(stack_top: usize, job: *const Job, tid: *const AtomicU32) -> isize;
}
struct Job {
    code: usize, vals: Vec<V>, globals: usize, nglobals: usize,
    next: core::sync::atomic::AtomicI64, end: i64, block: i64,
    total: core::sync::atomic::AtomicI64, failed: AtomicBool,
}
static PARALLEL: AtomicBool = AtomicBool::new(false);
/// Sum of the loop's terms for lo..=hi, or None if the compiled code bailed out.
unsafe fn chunk(ctx: *mut Ctx, code: usize, vals: &[V], lo: i64, hi: i64) -> Option<i64> {
    let mut buf = vals.to_vec();
    buf[0] = int(lo); buf[1] = int(hi); buf[2] = int(0);
    if run_chunk(ctx, code, buf.as_mut_ptr()) != 0 { return None }
    Some(un(buf[2]))
}
unsafe fn work(ctx: *mut Ctx, job: &Job) {
    loop {
        let start = job.next.fetch_add(job.block, SeqCst);
        if start >= job.end || job.failed.load(SeqCst) { return }
        let ok = chunk(ctx, job.code, &job.vals, start, (start + job.block).min(job.end) - 1)
            .map_or(false, |part| job.total.fetch_update(SeqCst, SeqCst, |t| t.checked_add(part)).is_ok());
        if !ok { job.failed.store(true, SeqCst); return }
    }
}
#[no_mangle]
unsafe extern "sysv64" fn par_main(job: *const Job) {
    let marker = 0u8;
    let here = &marker as *const u8 as usize;
    let mut c = Ctx::new((*job).globals as *mut V, (*job).nglobals, here, here - (STACK - (2 << 20)));
    work(&mut c, &*job);
}
/// acc + the loop's terms for lo..hi (hi excluded: the caller runs the last pass itself).
/// Returns the untagged result, or 1 to say "run the loop normally".
unsafe fn parallel(c: &mut Ctx, a: &[V]) -> V {
    let (code, vals) = (a[0] as usize, &a[1..]);
    let (lo, hi, acc) = (un(vals[0]), un(vals[1]), un(vals[2]));
    if hi < lo { return 1 } // counting down
    if hi == lo { return (acc << 1) as V }
    let saved = c.bail;
    let n = hi - lo;
    let probe = (n / 512).max(1);
    let t0 = clock(1);
    let first = chunk(c, code, vals, lo, lo + probe - 1);
    let t1 = clock(1);
    let Some(mut sum) = first else { c.bail = saved; return 1 };
    let spent = (t1.0 - t0.0) * 1_000_000_000 + t1.1 - t0.1;
    let from = lo + probe;
    let mut mask = [0u64; 16];
    sys(204, 0, 128, mask.as_mut_ptr() as usize, 0, 0, 0);
    let cores = (mask.iter().map(|m| m.count_ones()).sum::<u32>() as usize).min(16);
    let projected = spent as i128 * (hi - from) as i128 / probe as i128;
    let rest = if from >= hi {
        Some(0)
    } else if cores < 2 || projected < 15_000_000 || PARALLEL.swap(true, SeqCst) {
        chunk(c, code, vals, from, hi - 1)
    } else {
        let job = alloc::boxed::Box::new(Job {
            code, vals: vals.to_vec(), globals: c.globals as usize, nglobals: c.nglobals,
            next: core::sync::atomic::AtomicI64::new(from), end: hi, block: ((hi - from) / (cores as i64 * 32)).max(1),
            total: core::sync::atomic::AtomicI64::new(0), failed: AtomicBool::new(false),
        });
        let tids: Vec<AtomicU32> = (0..cores).map(|_| AtomicU32::new(1)).collect();
        let mut stacks = Vec::new();
        for tid in &tids {
            let stack = if cfg!(windows) { 0 } else { mmap(STACK) };
            if clone_worker(stack + STACK, &*job, tid) < 0 { tid.store(0, SeqCst) }
            stacks.push(stack);
        }
        // This thread only waits: a later pass may never finish if an earlier one failed.
        loop {
            if job.failed.load(SeqCst) { break }
            let Some((tid, v)) = tids.iter().map(|t| (t, t.load(SeqCst))).find(|t| t.1 != 0) else { break };
            let pause = [0u64, 2_000_000];
            sys(202, tid as *const _ as usize, 0, v as usize, pause.as_ptr() as usize, 0, 0);
        }
        if job.failed.load(SeqCst) {
            // Workers may still be running, so what they use stays allocated. The caller reruns the
            // loop in order, which reports the error.
            core::mem::forget((job, tids));
            None
        } else {
            if job.next.load(SeqCst) < job.end { work(c, &job) } // no thread could be started
            for s in stacks.into_iter().filter(|s| *s != 0) { sys(11, s, STACK, 0, 0, 0, 0); }
            PARALLEL.store(false, SeqCst);
            if job.failed.load(SeqCst) { None } else { Some(job.total.load(SeqCst)) }
        }
    };
    c.bail = saved;
    let Some(rest) = rest else { return 1 };
    sum = match sum.checked_add(rest) { Some(x) => x, None => return 1 };
    match acc.checked_add(sum) {
        Some(r) if r as i128 >= IMIN && r as i128 <= IMAX => (r << 1) as V,
        _ => 1,
    }
}
unsafe fn has_avx2() -> bool {
    use core::arch::x86_64::{__cpuid, __cpuid_count};
    if __cpuid(1).ecx & (1 << 27) == 0 || __cpuid_count(7, 0).ebx & (1 << 5) == 0 { return false }
    let x: u32;
    asm!("xgetbv", in("ecx") 0, out("eax") x, out("edx") _);
    x & 6 == 6
}
#[target_feature(enable = "avx2")]
unsafe fn modsum_avx2(k: i64, lo: i64, groups: i64, c: i64) -> i64 {
    use core::arch::x86_64::*;
    let at = |j: i64| (k as i128 * j as i128 % c as i128) as i64;
    let mut r0 = _mm256_setr_epi64x(at(lo), at(lo + 1), at(lo + 2), at(lo + 3));
    let mut r1 = _mm256_setr_epi64x(at(lo + 4), at(lo + 5), at(lo + 6), at(lo + 7));
    let step = _mm256_set1_epi64x((k as i128 * 8 % c as i128) as i64);
    let m = _mm256_set1_epi64x(c);
    let top = _mm256_set1_epi64x(c - 1);
    let mut s0 = _mm256_setzero_si256();
    let mut s1 = _mm256_setzero_si256();
    for _ in 0..groups {
        s0 = _mm256_add_epi64(s0, r0);
        s1 = _mm256_add_epi64(s1, r1);
        r0 = _mm256_add_epi64(r0, step);
        r1 = _mm256_add_epi64(r1, step);
        r0 = _mm256_sub_epi64(r0, _mm256_and_si256(_mm256_cmpgt_epi64(r0, top), m));
        r1 = _mm256_sub_epi64(r1, _mm256_and_si256(_mm256_cmpgt_epi64(r1, top), m));
    }
    let mut out = [0i64; 4];
    _mm256_storeu_si256(out.as_mut_ptr() as *mut __m256i, _mm256_add_epi64(s0, s1));
    out.iter().sum()
}
/// s + the sum of k*j % c for j in lo..hi (hi excluded). Untagged result, or 1 for "run it normally".
unsafe fn modsum(a: &[V]) -> V {
    let [lo, hi, k, s, c] = [un(a[0]), un(a[1]), un(a[2]), un(a[3]), un(a[4])];
    let n = hi - lo;
    if lo < 0 || k < 0 || n < 64 || n > 1 << 29 || k as i128 * hi as i128 > IMAX || !has_avx2() { return 1 }
    let groups = n / 8;
    let mut sum = modsum_avx2(k, lo, groups, c);
    for j in lo + groups * 8..hi { sum += k * j % c }
    match s.checked_add(sum) {
        Some(r) if r as i128 >= IMIN && r as i128 <= IMAX => (r << 1) as V,
        _ => 1,
    }
}

// ---- json ----
/// False if the value contains itself, which json can't express.
unsafe fn to_json(v: V, o: &mut String) -> bool { json_in(v, o, &mut Vec::new()) }
unsafe fn json_in(v: V, o: &mut String, open: &mut Vec<V>) -> bool {
    let esc = |t: &str, o: &mut String| {
        o.push('"');
        for ch in t.chars() {
            match ch {
                '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), '\n' => o.push_str("\\n"),
                c if (c as u32) < 32 => o.push_str(&format!("\\u{:04x}", c as u32)),
                c => o.push(c),
            }
        }
        o.push('"');
    };
    let k = kind(v);
    if matches!(k, LIST | MAP | REC) {
        if open.contains(&v) { return false }
        open.push(v);
    }
    let mut ok = true;
    match k {
        STR => esc(s(v), o),
        BYTES => {
            o.push('[');
            for (i, x) in raw(v).iter().enumerate() { if i > 0 { o.push(',') } o.push_str(&x.to_string()) }
            o.push(']');
        }
        LIST => {
            o.push('[');
            for (i, x) in items(v).iter().enumerate() { if i > 0 { o.push(',') } ok = ok && json_in(*x, o, open) }
            o.push(']');
        }
        MAP => {
            o.push('{');
            for (i, k) in items(w(v, 0)).iter().enumerate() {
                if i > 0 { o.push(',') }
                esc(&text(*k), o); o.push(':'); ok = ok && json_in(items(w(v, 1))[i], o, open)
            }
            o.push('}');
        }
        REC => {
            o.push('{');
            for (i, (n, x)) in s(w(v, 1)).split(',').zip(items(w(v, 2))).enumerate() {
                if i > 0 { o.push(',') }
                esc(n, o); o.push(':'); ok = ok && json_in(*x, o, open)
            }
            o.push('}');
        }
        _ if v == NONE => o.push_str("null"),
        _ => show(v, o, false),
    }
    if matches!(k, LIST | MAP | REC) { open.pop(); }
    ok
}
unsafe fn from_json(c: &mut Ctx, t: &[u8], i: &mut usize, depth: usize) -> Option<V> {
    let ws = |i: &mut usize| while *i < t.len() && t[*i].is_ascii_whitespace() { *i += 1 };
    ws(i);
    if depth > 256 { return None }
    match *t.get(*i)? {
        b'"' => {
            *i += 1;
            let mut o: Vec<u8> = Vec::new();
            loop {
                let ch = *t.get(*i)?; *i += 1;
                match ch {
                    b'"' => break,
                    b'\\' => {
                        let e = *t.get(*i)?; *i += 1;
                        match e {
                            b'n' => o.push(10), b't' => o.push(9), b'r' => o.push(13),
                            b'b' => o.push(8), b'f' => o.push(12),
                            b'u' => {
                                let h = core::str::from_utf8(t.get(*i..*i + 4)?).ok()?;
                                let mut n = u32::from_str_radix(h, 16).ok()?;
                                *i += 4;
                                // Characters beyond U+FFFF are written as two escapes, a surrogate pair.
                                if (0xd800..0xdc00).contains(&n) && t.get(*i..*i + 2) == Some(b"\\u") {
                                    let low = t.get(*i + 2..*i + 6).and_then(|h| u32::from_str_radix(core::str::from_utf8(h).ok()?, 16).ok());
                                    if let Some(low) = low.filter(|l| (0xdc00..0xe000).contains(l)) {
                                        n = 0x10000 + ((n - 0xd800) << 10) + (low - 0xdc00);
                                        *i += 6;
                                    }
                                }
                                let u = char::from_u32(n).unwrap_or('\u{fffd}');
                                o.extend_from_slice(u.encode_utf8(&mut [0; 4]).as_bytes());
                            }
                            x => o.push(x),
                        }
                    }
                    x => o.push(x),
                }
            }
            Some(c.str(core::str::from_utf8(&o).ok()?))
        }
        b'[' => {
            *i += 1;
            let l = c.list(&[]);
            loop {
                ws(i);
                if *t.get(*i)? == b']' { *i += 1; return Some(l) }
                let x = from_json(c, t, i, depth + 1)?; c.push(l, x);
                ws(i);
                match *t.get(*i)? { b',' => *i += 1, b']' => {}, _ => return None }
            }
        }
        b'{' => {
            *i += 1;
            let m = c.map();
            loop {
                ws(i);
                if *t.get(*i)? == b'}' { *i += 1; return Some(m) }
                let k = from_json(c, t, i, depth + 1)?;
                ws(i);
                if *t.get(*i)? != b':' { return None }
                *i += 1;
                let x = from_json(c, t, i, depth + 1)?; c.put(m, k, x);
                ws(i);
                match *t.get(*i)? { b',' => *i += 1, b'}' => {}, _ => return None }
            }
        }
        _ => {
            for (word, v) in [("null", NONE), ("true", TRUE), ("false", FALSE)] {
                if t[*i..].starts_with(word.as_bytes()) { *i += word.len(); return Some(v) }
            }
            let st = *i;
            while *i < t.len() && (t[*i].is_ascii_digit() || t[*i] == b'-' || t[*i] == b'.') { *i += 1 }
            let (m, sc) = parse_num(core::str::from_utf8(&t[st..*i]).ok()?)?;
            Some(c.num(m, sc))
        }
    }
}

// ---- operations called from generated code ----
unsafe fn want(c: &Ctx, v: V, k: u64, what: &str) -> V {
    if kind(v) != k { wrong(c, v, format!("expected {}, got {}", what, type_name(v))) }
    v
}
/// Reports a value of the wrong kind. If it is a failure, the failure's own message is the real problem.
unsafe fn wrong(c: &Ctx, v: V, message: String) -> ! {
    if kind(v) == FAIL { c.err(&format!("unhandled {}", text(v))) }
    c.err(&message)
}
unsafe fn want_int(c: &Ctx, v: V) -> i64 {
    if !is_int(v) { wrong(c, v, format!("expected a whole number, got {}", type_name(v))) }
    un(v)
}
unsafe fn is_frozen(v: V) -> bool {
    match kind(v) { LIST | MAP | BYTES => w(v, 3) == 1, REC => w(v, 2) != 0 && w(w(v, 2), 3) == 1, _ => false }
}
unsafe fn mutable(c: &Ctx, v: V) -> V {
    if is_frozen(v) { c.err(&format!("this {} is cst and can't be changed", type_name(v))) }
    v
}
unsafe fn st<'a>(c: &Ctx, v: V) -> &'a str { s(want(c, v, STR, "text")) }
unsafe fn path(c: &Ctx, v: V) -> String { String::from(st(c, v)) + "\0" }
unsafe fn read_fd(fd: usize) -> Vec<u8> {
    let mut o = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = sys(0, fd, buf.as_mut_ptr() as usize, buf.len(), 0, 0, 0);
        if n <= 0 { return o }
        o.extend_from_slice(&buf[..n as usize]);
    }
}
fn why(code: isize) -> &'static str {
    match code {
        -2 => ": there is no such file or folder",
        -13 | -1 => ": permission denied",
        -17 => ": it already exists",
        -20 => ": part of the path is a file, not a folder",
        -21 => ": it is a folder",
        -28 => ": the disk is full",
        -30 => ": the disk is read-only",
        _ => "",
    }
}
unsafe fn read_file(c: &mut Ctx, p: V) -> V {
    let z = path(c, p);
    if is_folder(s(p)) { return c.fail(&format!("can't read {}: it is a folder", s(p))) }
    let fd = sys(2, z.as_ptr() as usize, 0, 0, 0, 0, 0);
    if fd < 0 { return c.fail(&format!("can't read {}{}", s(p), why(fd))) }
    let d = read_fd(fd as usize);
    sys(3, fd as usize, 0, 0, 0, 0, 0);
    match core::str::from_utf8(&d) { Ok(t) => c.str(t), Err(_) => c.fail(&format!("{} is not valid text", s(p))) }
}
unsafe fn write_file(c: &mut Ctx, p: V, data: V, flags: usize) -> V {
    let z = path(c, p);
    let fd = sys(2, z.as_ptr() as usize, flags, 0o644, 0, 0, 0);
    if fd < 0 { return c.fail(&format!("can't write {}{}", s(p), why(fd))) }
    if kind(data) == BYTES { out(fd as usize, raw(data)) } else { out(fd as usize, text(data).as_bytes()) }
    sys(3, fd as usize, 0, 0, 0, 0, 0);
    TRUE
}
#[cfg(not(windows))]
unsafe fn is_folder(p: &str) -> bool {
    let z = String::from(p) + "\0";
    let fd = sys(2, z.as_ptr() as usize, 0o200000, 0, 0, 0, 0);
    if fd >= 0 { sys(3, fd as usize, 0, 0, 0, 0, 0); }
    fd >= 0
}
/// Names inside a folder. None if it can't be read or is a link to somewhere else.
#[cfg(not(windows))]
unsafe fn entries(p: &str, follow: bool) -> Option<Vec<String>> {
    let z = String::from(p) + "\0";
    let fd = sys(2, z.as_ptr() as usize, if follow { 0o200000 } else { 0o600000 }, 0, 0, 0, 0); // O_DIRECTORY, O_NOFOLLOW
    if fd < 0 { return None }
    let mut names = Vec::new();
    let mut buf = [0u8; 4096];
    let n = loop {
        let n = sys(217, fd as usize, buf.as_mut_ptr() as usize, buf.len(), 0, 0, 0);
        if n <= 0 { break n }
        let mut at = 0;
        while at < n as usize {
            let name = buf.as_ptr().add(at + 19);
            let t = core::str::from_utf8(core::slice::from_raw_parts(name, strlen(name)));
            match t {
                Ok("." | "..") => {}
                Ok(t) => names.push(String::from(t)),
                Err(_) => { sys(3, fd as usize, 0, 0, 0, 0, 0); return None }
            }
            at += u16::from_le_bytes([buf[at + 16], buf[at + 17]]) as usize;
        }
    };
    sys(3, fd as usize, 0, 0, 0, 0, 0);
    if n < 0 { None } else { Some(names) }
}
/// Deletes a file or a link itself. False for a real folder.
#[cfg(not(windows))]
unsafe fn unlink_entry(p: &str) -> bool {
    let z = String::from(p) + "\0";
    sys(87, z.as_ptr() as usize, 0, 0, 0, 0, 0) == 0
}
#[cfg(windows)]
use win::{entries, is_folder, unlink_entry};
unsafe fn remove_folder(p: &str) -> bool {
    let z = String::from(p) + "\0";
    sys(84, z.as_ptr() as usize, 0, 0, 0, 0, 0) == 0
}
/// Links inside the folder are deleted, never followed.
unsafe fn remove_tree(p: &str) -> bool {
    let Some(names) = entries(p, false) else { return false };
    for n in names {
        let child = format!("{}/{}", p, n);
        if !unlink_entry(&child) && !remove_tree(&child) { return false }
    }
    remove_folder(p)
}
unsafe fn create_file(c: &mut Ctx, p: V) -> V {
    let z = path(c, p);
    let fd = sys(2, z.as_ptr() as usize, 0o301, 0o644, 0, 0, 0); // fails if it already exists
    if fd < 0 { return c.fail(&format!("can't create {}{}", s(p), why(fd))) }
    sys(3, fd as usize, 0, 0, 0, 0, 0);
    TRUE
}
unsafe fn create_folder(c: &mut Ctx, p: V) -> V {
    let full = st(c, p);
    // Missing parent folders are created too.
    let ends = full.char_indices().filter(|x| x.1 == '/' || (cfg!(windows) && x.1 == '\\')).map(|x| x.0).chain([full.len()]);
    for end in ends {
        if end == 0 { continue }
        let z = String::from(&full[..end]) + "\0";
        sys(83, z.as_ptr() as usize, 0o755, 0, 0, 0, 0);
    }
    if !full.is_empty() && is_folder(full) { TRUE } else { c.fail(&format!("can't create folder {}", full)) }
}
unsafe fn delete_folder(c: &mut Ctx, a: &[V]) -> V {
    let given = st(c, a[0]);
    let all = match a.get(1) {
        None | Some(&FALSE) => false,
        Some(&TRUE) => true,
        Some(v) => c.err(&format!("the second parameter of delete_folder: is true or false, got {}", type_name(*v))),
    };
    // A trailing slash would make a link resolve to the folder it points at.
    let p = given.trim_end_matches(|ch| ch == '/' || (cfg!(windows) && ch == '\\'));
    let ok = !p.is_empty() && if all { remove_tree(p) } else { remove_folder(p) };
    if ok { TRUE }
    else if all { c.fail(&format!("can't delete folder {}", given)) }
    else { c.fail(&format!("can't delete folder {}: it must exist and be empty (add , true to delete what is inside)", given)) }
}
unsafe fn list_folder(c: &mut Ctx, p: V) -> V {
    let Some(mut names) = entries(st(c, p), true) else { return c.fail(&format!("can't list {}: it is not a folder that can be read", s(p))) };
    names.sort_unstable();
    let l = c.list(&[]);
    for n in names { let v = c.str(&n); c.push(l, v) }
    l
}

// ---- bytes and bits ----
unsafe fn byte_data(c: &Ctx, v: V, o: &mut Vec<u8>) {
    match kind(v) {
        STR => o.extend_from_slice(s(v).as_bytes()),
        BYTES => o.extend_from_slice(raw(v)),
        LIST => for x in items(v) {
            if !is_int(*x) || !(0..256).contains(&un(*x)) { wrong(c, *x, format!("a byte is a number from 0 to 255, got {}", text(*x))) }
            o.push(un(*x) as u8)
        },
        _ if is_int(v) => {
            if !(0..256).contains(&un(v)) { c.err(&format!("a byte is a number from 0 to 255, got {}", un(v))) }
            o.push(un(v) as u8)
        }
        _ => wrong(c, v, format!("expected a number from 0 to 255, text, a list or bytes, got {}", type_name(v))),
    }
}
unsafe fn size_of_int(c: &Ctx, v: V) -> usize {
    let n = want_int(c, v);
    if !matches!(n, 1 | 2 | 4 | 8) { c.err(&format!("the size of a number in bytes is 1, 2, 4 or 8, got {}", n)) }
    n as usize
}
unsafe fn encoded(c: &Ctx, v: V, size: usize) -> [u8; 8] {
    let n = want_int(c, v);
    let bits = 8 * size as u32;
    if size < 8 && ((n as i128) < -(1i128 << (bits - 1)) || n as i128 >= 1i128 << bits) {
        c.err(&format!("{} doesn't fit in {} byte{}", n, size, if size == 1 { "" } else { "s" }))
    }
    n.to_le_bytes()
}
unsafe fn place(c: &Ctx, b: V, at: V, size: usize) -> usize {
    let (i, len) = (want_int(c, at), w(b, 0) as i64);
    if i < 0 || i + size as i64 > len { c.err(&format!("{} byte{} at {} is outside {} bytes", size, if size == 1 { "" } else { "s" }, i, len)) }
    i as usize
}
/// A byte buffer that stays on the stack until it outgrows 128 bytes.
struct SmallBuf { small: [u8; 128], n: usize, big: Vec<u8> }
impl SmallBuf {
    fn new() -> SmallBuf { SmallBuf { small: [0; 128], n: 0, big: Vec::new() } }
    fn push(&mut self, x: u8) {
        if self.n < 128 { self.small[self.n] = x; self.n += 1 }
        else { if self.big.is_empty() { self.big.extend_from_slice(&self.small) } self.big.push(x); self.n += 1 }
    }
    fn get(&self) -> &[u8] { if self.n <= 128 { &self.small[..self.n] } else { &self.big } }
}
unsafe fn bytes_op(c: &mut Ctx, op: usize, a: &[V]) -> V {
    match op {
        310 => {
            let mut o = Vec::new();
            match a.first() {
                None => {}
                Some(n) if is_int(*n) => {
                    if !(0..=1 << 32).contains(&un(*n)) { c.err(&format!("bytes: can't make {} bytes", un(*n))) }
                    o.resize(un(*n) as usize, 0)
                }
                Some(v) => byte_data(c, *v, &mut o),
            }
            c.bytes(&o)
        }
        311 => {
            let b = mutable(c, want(c, a[0], BYTES, "bytes"));
            let mut o = Vec::new();
            byte_data(c, a[1], &mut o);
            c.extend(b, &o);
            b
        }
        312 => {
            let b = mutable(c, want(c, a[0], BYTES, "bytes"));
            let size = size_of_int(c, a[2]);
            let e = encoded(c, a[1], size);
            c.extend(b, &e[..size]);
            b
        }
        313 => {
            let b = want(c, a[0], BYTES, "bytes");
            let size = size_of_int(c, a[2]);
            let at = place(c, b, a[1], size);
            let mut x = [0u8; 8];
            x[..size].copy_from_slice(&raw(b)[at..at + size]);
            let n = i64::from_le_bytes(x);
            if (n as i128) < IMIN || n as i128 > IMAX { c.err("these 8 bytes don't fit in an int (ints are 63-bit). Read them as two 4-byte numbers") }
            int(n)
        }
        314 => {
            let b = mutable(c, want(c, a[0], BYTES, "bytes"));
            let size = size_of_int(c, a[3]);
            let at = place(c, b, a[1], size);
            let e = encoded(c, a[2], size);
            memcpy((w(b, 2) as *mut u8).add(16 + at), e.as_ptr(), size);
            b
        }
        315 => {
            let b = want(c, a[0], BYTES, "bytes");
            let len = w(b, 0) as i64;
            let from = want_int(c, a[1]).clamp(0, len);
            let to = want_int(c, a[2]).clamp(from, len);
            let part = raw(b)[from as usize..to as usize].to_vec();
            c.bytes(&part)
        }
        316 => {
            let d = raw(want(c, a[0], BYTES, "bytes"));
            let (from, to) = if a.len() == 3 { (want_int(c, a[1]), want_int(c, a[2])) } else { (0, d.len() as i64) };
            if from < 0 || to < from || to as usize > d.len() { c.err(&format!("text_of: {} to {} is outside {} bytes", from, to, d.len())) }
            match core::str::from_utf8(&d[from as usize..to as usize]) {
            Ok(t) => c.str(t),
            Err(e) => c.fail(&format!("these bytes are not valid text (the byte at {} is not UTF-8)", e.valid_up_to())),
            }
        }
        // add_hex: b, "4889e2" appends the bytes written in hex.
        319 => {
            let b = mutable(c, want(c, a[0], BYTES, "bytes"));
            let t = st(c, a[1]);
            let mut o = SmallBuf::new();
            let nib = |x: u8| match x { b'0'..=b'9' => Some(x - b'0'), b'a'..=b'f' => Some(x - b'a' + 10), b'A'..=b'F' => Some(x - b'A' + 10), _ => None };
            for p in t.as_bytes().chunks(2) {
                match (nib(p[0]), p.get(1).and_then(|x| nib(*x))) {
                    (Some(h), Some(l)) => o.push(h << 4 | l),
                    _ => c.err(&format!("add_hex: '{}' is not hex digits in pairs", t)),
                }
            }
            c.extend(b, o.get());
            b
        }
        // hash: text or bytes gives 32 hex digits that are the same for the same content. Not secret: it only tells files apart.
        329 => {
            let d: &[u8] = match kind(a[0]) {
                STR => s(a[0]).as_bytes(),
                BYTES => raw(a[0]),
                _ => wrong(c, a[0], format!("hash: expected text or bytes, got {}", type_name(a[0]))),
            };
            let (mut x, mut y) = (0xcbf29ce484222325u64 ^ d.len() as u64, 0x9E3779B97F4A7C15u64);
            let mut words = d.chunks_exact(8);
            for ch in &mut words {
                let wd = u64::from_le_bytes([ch[0], ch[1], ch[2], ch[3], ch[4], ch[5], ch[6], ch[7]]);
                x = (x.rotate_left(5) ^ wd).wrapping_mul(0x9E3779B97F4A7C15);
                y = (y ^ wd).wrapping_mul(0xC2B2AE3D27D4EB4F); y ^= y >> 29;
            }
            let mut last = [0u8; 8];
            let rest = words.remainder();
            last[..rest.len()].copy_from_slice(rest);
            let wd = u64::from_le_bytes(last);
            x = (x.rotate_left(5) ^ wd).wrapping_mul(0x9E3779B97F4A7C15);
            y = (y ^ wd).wrapping_mul(0xC2B2AE3D27D4EB4F); y ^= y >> 29;
            let h = format!("{:016x}{:016x}", x ^ (x >> 32), y);
            c.str(&h)
        }
        // cut_bytes: b, length drops everything after the first `length` bytes.
        328 => {
            let b = mutable(c, want(c, a[0], BYTES, "bytes"));
            let n = want_int(c, a[1]);
            if n < 0 || n as u64 > w(b, 0) { c.err(&format!("cut_bytes: {} is outside {} bytes", n, w(b, 0))) }
            setw(b, 0, n as u64);
            b
        }
        // skip_bytes: b, from, "set" gives the first place at or after from that holds a byte not in the set.
        // find_byte gives the first that is in it. Bytes of 128 and up count as in the set if a fourth parameter is true.
        326 | 327 => {
            let d = raw(want(c, a[0], BYTES, "bytes"));
            let from = want_int(c, a[1]);
            if from < 0 { c.err(&format!("{} is outside {} bytes", from, d.len())) }
            let set = st(c, a[2]).as_bytes();
            let high = a.len() > 3 && a[3] == TRUE;
            let mut member = [false; 256];
            for x in set { member[*x as usize] = true }
            if high { for x in 128..256 { member[x] = true } }
            let mut i = from as usize;
            while i < d.len() && member[d[i] as usize] == (op == 326) { i += 1 }
            int(i as i64)
        }
        317 => {
            let z = path(c, a[0]);
            let p = a[0];
            if is_folder(s(p)) { return c.fail(&format!("can't read {}: it is a folder", s(p))) }
            let fd = sys(2, z.as_ptr() as usize, 0, 0, 0, 0, 0);
            if fd < 0 { return c.fail(&format!("can't read {}{}", s(p), why(fd))) }
            let d = read_fd(fd as usize);
            sys(3, fd as usize, 0, 0, 0, 0, 0);
            c.bytes(&d)
        }
        _ => {
            let z = path(c, a[0]);
            let b = want(c, a[1], BYTES, "bytes");
            let fd = sys(2, z.as_ptr() as usize, 0o1101, 0o644, 0, 0, 0);
            if fd < 0 { return c.fail(&format!("can't write {}{}", s(a[0]), why(fd))) }
            out(fd as usize, raw(b));
            sys(3, fd as usize, 0, 0, 0, 0, 0);
            TRUE
        }
    }
}
unsafe fn bits_op(c: &mut Ctx, op: usize, a: &[V]) -> V {
    let x = want_int(c, a[0]);
    if op == 323 { return int(!x) }
    let y = want_int(c, a[1]);
    let by = || { if !(0..64).contains(&y) { c.err(&format!("a shift is by 0 to 63 places, got {}", y)) } y as u32 };
    int(match op {
        320 => x & y,
        321 => x | y,
        322 => x ^ y,
        324 => {
            let r = (x as i128) << by();
            if r < IMIN || r > IMAX { c.err("integer overflow") }
            r as i64
        }
        _ => x >> by().min(63),
    })
}
unsafe fn code_of(c: &mut Ctx, v: V) -> V {
    let t = st(c, v);
    let mut chars = t.chars();
    match (chars.next(), chars.next()) {
        (Some(ch), None) => int(ch as i64),
        _ => c.err(&format!("code_of: takes one character, got text of length {}", t.chars().count())),
    }
}
unsafe fn char_of(c: &mut Ctx, v: V) -> V {
    let n = want_int(c, v);
    match u32::try_from(n).ok().and_then(char::from_u32) {
        Some(ch) => c.str(ch.encode_utf8(&mut [0; 4])),
        None => c.fail(&format!("char_of: {} is not the number of a character", n)),
    }
}
unsafe fn make_executable(c: &mut Ctx, p: V) -> V {
    let z = path(c, p);
    let r = if cfg!(windows) { if sys(21, z.as_ptr() as usize, 0, 0, 0, 0, 0) == 0 { 0 } else { -2 } } else { sys(90, z.as_ptr() as usize, 0o755, 0, 0, 0, 0) };
    if r == 0 { TRUE } else { c.fail(&format!("can't make {} executable{}", s(p), why(r))) }
}

// ---- other programs, and http ----
#[cfg(windows)]
use win::{http, run_process};
unsafe fn environment(key: &str) -> Option<String> {
    let mut i = *(ARGV as *const usize) + 2;
    loop {
        let p = *(ARGV as *const usize).add(i) as *const u8;
        if p.is_null() { return None }
        let e = String::from_utf8_lossy(core::slice::from_raw_parts(p, strlen(p))).into_owned();
        if let Some((k, v)) = e.split_once('=') { if k == key { return Some(v.to_string()) } }
        i += 1;
    }
}
#[cfg(not(windows))]
unsafe fn memfd(content: &[u8]) -> usize {
    let fd = sys(319, b"rhyst\0".as_ptr() as usize, 1, 0, 0, 0, 0);
    if fd < 0 { die("can't create a temporary file") }
    out(fd as usize, content);
    sys(8, fd as usize, 0, 0, 0, 0, 0);
    fd as usize
}
/// Runs a program to completion, without a shell. Gives its exit code, stdout and stderr.
/// Output goes to in-memory files, so neither stream can fill up and block the program.
#[cfg(not(windows))]
/// With `inherit`, the program writes straight to our output and error instead of being captured.
unsafe fn run_process(args: &[String], input: Option<&[u8]>, inherit: bool) -> Result<(i64, Vec<u8>, Vec<u8>), String> {
    let name = &args[0];
    let runnable = |p: &str| {
        let z = String::from(p) + "\0";
        sys(21, z.as_ptr() as usize, 1, 0, 0, 0, 0) == 0 && !is_folder(p)
    };
    let found = if name.contains('/') { Some(name.clone()).filter(|p| runnable(p)) } else if name.is_empty() { None } else {
        let path = environment("PATH").unwrap_or_else(|| "/usr/local/bin:/usr/bin:/bin".to_string());
        path.split(':').map(|d| format!("{}/{}", if d.is_empty() { "." } else { d }, name)).find(|p| runnable(p))
    };
    let Some(found) = found else { return Err(format!("can't find a program called {}", name)) };
    // Everything is prepared before forking: the child only makes system calls.
    let program = found + "\0";
    let owned: Vec<String> = args.iter().map(|a| a.clone() + "\0").collect();
    let mut argv: Vec<usize> = owned.iter().map(|a| a.as_ptr() as usize).collect();
    argv.push(0);
    let envp = (ARGV as *const usize).add(*(ARGV as *const usize) + 2);
    let (o, e) = (memfd(b""), memfd(b""));
    let i = input.map(|b| memfd(b));
    let pid = sys(57, 0, 0, 0, 0, 0, 0);
    if pid == 0 {
        if let Some(i) = i { sys(33, i, 0, 0, 0, 0, 0); }
        if !inherit {
            sys(33, o, 1, 0, 0, 0, 0);
            sys(33, e, 2, 0, 0, 0, 0);
        }
        sys(59, program.as_ptr() as usize, argv.as_ptr() as usize, envp as usize, 0, 0, 0);
        sys(231, 127, 0, 0, 0, 0, 0);
    }
    let mut status = 0u32;
    let mut waited = pid;
    if pid > 0 {
        loop {
            waited = sys(61, pid as usize, &mut status as *mut _ as usize, 0, 0, 0, 0);
            if waited != -4 { break }
        }
    }
    let take = |fd: usize| {
        sys(8, fd, 0, 0, 0, 0, 0);
        let d = read_fd(fd);
        sys(3, fd, 0, 0, 0, 0, 0);
        d
    };
    let result = (take(o), take(e));
    if let Some(i) = i { sys(3, i, 0, 0, 0, 0, 0); }
    if pid < 0 || waited < 0 { return Err(format!("can't run {}", name)) }
    let code = if status & 0x7f == 0 { (status >> 8 & 0xff) as i64 } else { 128 + (status & 0x7f) as i64 };
    Ok((code, result.0, result.1))
}
/// On Linux requests go through curl, which brings TLS and the system's certificates.
#[cfg(not(windows))]
unsafe fn http(url: &str, post: Option<(&str, &[u8])>) -> Result<(i64, Vec<u8>), String> {
    let mut args: Vec<String> = ["curl", "-q", "-sS", "-g", "-L", "--max-time", "30", "--proto", "=http,https", "--proto-redir", "=http,https", "-w", "\n%{http_code}"].iter().map(|x| x.to_string()).collect();
    if let Some((kind, _)) = post {
        args.extend(["--data-binary", "@-", "-H", "Expect:", "-H"].iter().map(|x| x.to_string()));
        args.push(format!("Content-Type: {}", kind));
    }
    args.push("--url".to_string());
    args.push(url.to_string());
    let (code, mut body, err) = run_process(&args, Some(post.map_or(&b""[..], |p| p.1)), false)
        .map_err(|_| "http needs curl to be installed".to_string())?;
    if code != 0 {
        let why = String::from_utf8_lossy(&err);
        return Err(format!("can't reach {}: {}", url, why.trim()));
    }
    let at = body.iter().rposition(|b| *b == b'\n').unwrap_or(0);
    let status = core::str::from_utf8(&body[at..]).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
    body.truncate(at);
    Ok((status, body))
}
unsafe fn command(c: &mut Ctx, a: &[V]) -> V {
    let mut args: Vec<String> = Vec::new();
    for v in a {
        if kind(*v) == LIST { args.extend(items(*v).iter().map(|x| text(*x))) } else { args.push(text(*v)) }
    }
    if args.iter().any(|x| x.contains('\0')) { return c.fail("a command can't contain a zero character") }
    match run_process(&args, None, false) {
        Err(e) => c.fail(&e),
        Ok((code, o, e)) => {
            let m = c.map();
            let (k, v) = (c.str("code"), int(code)); c.put(m, k, v);
            let k = c.str("output"); let v = c.str(&String::from_utf8_lossy(&o)); c.put(m, k, v);
            let k = c.str("error"); let v = c.str(&String::from_utf8_lossy(&e)); c.put(m, k, v);
            m
        }
    }
}
unsafe fn launch(c: &mut Ctx, a: &[V]) -> V {
    // A list stands for its items, so a program can be run with any number of arguments.
    let mut args: Vec<String> = Vec::new();
    for v in a {
        if kind(*v) == LIST { args.extend(items(*v).iter().map(|x| text(*x))) } else { args.push(text(*v)) }
    }
    if args.iter().any(|x| x.contains('\0')) { return c.fail("a command can't contain a zero character") }
    match run_process(&args, None, true) {
        Err(e) => c.fail(&e),
        Ok((code, _, _)) => int(code),
    }
}
#[cfg(not(windows))]
unsafe fn self_path() -> String {
    let mut buf = [0u8; 4096];
    let n = sys(89, "/proc/self/exe\0".as_ptr() as usize, buf.as_mut_ptr() as usize, buf.len(), 0, 0, 0);
    String::from_utf8_lossy(&buf[..n.max(0) as usize]).into_owned()
}
#[cfg(windows)]
use win::self_path;
unsafe fn request(c: &mut Ctx, a: &[V], posting: bool) -> V {
    let url = st(c, a[0]);
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) || url.chars().any(|ch| ch <= ' ') {
        return c.fail(&format!("'{}' is not a web address. It starts with http:// or https:// and has no spaces", url));
    }
    let mut body = String::new();
    let mut kind_of = "text/plain; charset=utf-8";
    if posting {
        if matches!(kind(a[1]), LIST | MAP | REC) {
            if !to_json(a[1], &mut body) { return c.fail("post: the body contains itself") }
            kind_of = "application/json";
        } else { body = text(a[1]) }
        if let Some(t) = a.get(2) {
            kind_of = st(c, *t);
            if kind_of.contains(|ch| ch == '\r' || ch == '\n' || ch == '\0') { return c.fail("a content type has to fit on one line") }
        }
    }
    match http(url, if posting { Some((kind_of, body.as_bytes())) } else { None }) {
        Err(e) => c.fail(&e),
        Ok((status, data)) => {
            let m = c.map();
            let (k, v) = (c.str("status"), int(status)); c.put(m, k, v);
            let k = c.str("body"); let v = c.str(&String::from_utf8_lossy(&data)); c.put(m, k, v);
            m
        }
    }
}
const COLORS: [&str; 8] = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];
unsafe fn paint(c: &mut Ctx, name: V, v: V, base: usize) -> V {
    let n = st(c, name);
    let code = if n == "gray" || n == "grey" { base + 60 }
        else if let Some(i) = COLORS.iter().position(|x| *x == n) { base + i }
        else if let Some(i) = n.strip_prefix("bright_").and_then(|b| COLORS.iter().position(|x| *x == b)) { base + 60 + i }
        else { c.err(&format!("'{}' is not a color. Use black, red, green, yellow, blue, magenta, cyan, white, gray or bright_red etc.", n)) };
    let t = format!("\x1b[{}m{}\x1b[{}m", code, text(v), base + 9);
    c.str(&t)
}
unsafe fn paint_rgb(c: &mut Ctx, a: &[V], base: usize) -> V {
    let mut p = [0i64; 3];
    for i in 0..3 {
        p[i] = want_int(c, a[i]);
        if !(0..=255).contains(&p[i]) { c.err("red, green and blue must each be from 0 to 255") }
    }
    let t = format!("\x1b[{};2;{};{};{}m{}\x1b[{}m", base, p[0], p[1], p[2], text(a[3]), base + 1);
    c.str(&t)
}
unsafe fn read_line() -> Option<String> {
    let mut line = Vec::new();
    let mut ch = 0u8;
    loop {
        let r = sys(0, 0, &mut ch as *mut _ as usize, 1, 0, 0, 0);
        if r <= 0 && line.is_empty() { return None }
        if ch == b'\r' && cfg!(windows) { continue }
        if r <= 0 || ch == b'\n' { return Some(String::from_utf8_lossy(&line).into_owned()) }
        line.push(ch);
    }
}
unsafe fn window() -> (i64, i64) {
    let mut ws = [0u16; 4];
    if sys(16, 1, 0x5413, ws.as_mut_ptr() as usize, 0, 0, 0) == 0 && ws[1] > 0 { (ws[1] as i64, ws[0] as i64) } else { (80, 24) }
}
unsafe fn clock(id: usize) -> (i64, i64) {
    let mut t = [0i64; 2];
    sys(228, id, t.as_mut_ptr() as usize, 0, 0, 0, 0);
    (t[0], t[1])
}
unsafe fn random() -> u64 {
    let mut x = 0u64;
    sys(318, &mut x as *mut _ as usize, 8, 0, 0, 0, 0);
    x
}

unsafe extern "sysv64" fn rt(c: &mut Ctx, op: usize, argp: *const V, n: usize) -> V {
    let mut few = [0 as V; 8];
    let many: Vec<V>;
    let a: &[V] = if n <= 8 {
        for i in 0..n { few[i] = *argp.add(n - 1 - i) }
        &few[..n]
    } else {
        many = (0..n).map(|i| *argp.add(n - 1 - i)).collect();
        &many
    };
    // `a` lives outside the scanned stack, but the originals at `argp` stay on it.
    match op {
        0..=4 => arith(c, op, a[0], a[1]),
        5 => cat(c, a[0], a[1]),
        6 => b(eq(a[0], a[1])),
        7 => b(!eq(a[0], a[1])),
        8 => b(compare(c, a[0], a[1]).is_lt()),
        9 => b(compare(c, a[0], a[1]).is_le()),
        10 => b(compare(c, a[0], a[1]).is_gt()),
        11 => b(compare(c, a[0], a[1]).is_ge()),
        12 => b(matches!(a[0], FALSE | NONE | 1)),
        13 => match as_num(a[0]) { Some((m, sc)) => c.num(-m, sc), None => wrong(c, a[0], format!("can't negate {}", type_name(a[0]))) },
        14 => b(matches!(a[0], FALSE | NONE | 1) != matches!(a[1], FALSE | NONE | 1)),
        15 => c.list(&a),
        16 => { let m = c.map(); for p in a.chunks(2) { c.put(m, p[0], p[1]) } m }
        17 => match kind(a[0]) {
            LIST => {
                let i = want_int(c, a[1]);
                let l = items(a[0]);
                if i < 0 || i as usize >= l.len() { c.err(&format!("index {} is outside a list of {} items", i, l.len())) }
                l[i as usize]
            }
            MAP => mfind(a[0], a[1]).map_or(NONE, |i| items(w(a[0], 1))[i]),
            STR => {
                let i = want_int(c, a[1]);
                let t = s(a[0]);
                // Plain ASCII up to the index: the character is the byte, no walking through UTF-8.
                let quick = usize::try_from(i).ok().filter(|&i| i < t.len() && t.as_bytes()[..=i].is_ascii());
                if let Some(i) = quick { let ch = t.as_bytes()[i]; return c.str(core::str::from_utf8_unchecked(&[ch])) }
                match usize::try_from(i).ok().and_then(|i| t.chars().nth(i)) {
                    Some(ch) => c.str(ch.encode_utf8(&mut [0; 4])),
                    None => c.err(&format!("index {} is outside the text", i)),
                }
            }
            BYTES => {
                let i = want_int(c, a[1]);
                let d = raw(a[0]);
                if i < 0 || i as usize >= d.len() { c.err(&format!("index {} is outside {} bytes", i, d.len())) }
                int(d[i as usize] as i64)
            }
            _ => wrong(c, a[0], format!("can't index into {}", type_name(a[0]))),
        },
        18 => match kind(mutable(c, a[0])) {
            LIST => {
                let i = want_int(c, a[1]);
                if i < 0 || i as usize >= items(a[0]).len() { c.err(&format!("index {} is outside a list of {} items", i, items(a[0]).len())) }
                setw(w(a[0], 2), i as usize, a[2]); NONE
            }
            MAP => { c.put(a[0], a[1], a[2]); NONE }
            BYTES => {
                let (i, x, len) = (want_int(c, a[1]), want_int(c, a[2]), w(a[0], 0) as i64);
                if i < 0 || i >= len { c.err(&format!("index {} is outside {} bytes", i, len)) }
                if !(0..256).contains(&x) { c.err(&format!("a byte is a number from 0 to 255, got {}", x)) }
                *((w(a[0], 2) as *mut u8).add(16 + i as usize)) = x as u8; NONE
            }
            _ => wrong(c, a[0], format!("can't assign into {}", type_name(a[0]))),
        },
        19 | 20 => {
            let name = s(a[1]);
            let slot = match kind(a[0]) {
                REC => s(w(a[0], 1)).split(',').position(|f| f == name),
                MAP if op == 20 => { c.put(mutable(c, a[0]), a[1], a[2]); return NONE }
                MAP => return mfind(a[0], a[1]).map_or(NONE, |i| items(w(a[0], 1))[i]),
                _ => None,
            };
            let Some(i) = slot else { wrong(c, a[0], format!("{} has no field '{}'", type_name(a[0]), name)) };
            if op == 19 { items(w(a[0], 2))[i] } else { mutable(c, a[0]); setw(w(w(a[0], 2), 2), i, a[2]); NONE }
        }
        21 => { // record: name, field names, values...
            let l = c.list(&a[2..]);
            let r = c.alloc(REC, 3);
            setw(r, 0, a[0]); setw(r, 1, a[1]); setw(r, 2, l); r
        }
        22 => c.fail(&text(a[0])),
        23 => b(kind(a[0]) == FAIL),
        24 => w(a[0], 0),
        25 => b(kind(a[0]) == REC && s(w(a[0], 0)) == s(a[1])),
        26 => items(w(a[0], 2)).get(un(a[1]) as usize).copied().unwrap_or(NONE),
        27 => { // stc check: old, new
            if a[0] != NONE && type_name(a[0]) != type_name(a[1]) {
                c.err(&format!("this variable is stc {}, it can't become {}", type_name(a[0]), type_name(a[1])))
            }
            a[1]
        }
        28 => c.err("stack overflow: too many nested calls"),
        29 => { if kind(a[0]) == FAIL { c.err(&format!("unhandled {}", text(a[0]))) } a[0] }
        30 => c.err(&format!("no match arm handles {}", text(a[0]))),
        31 => { // iterable for for-loops
            match kind(a[0]) {
                LIST => a[0],
                MAP => w(a[0], 0),
                BYTES => { let l = c.list(&[]); for i in 0..raw(a[0]).len() { let x = int(raw(a[0])[i] as i64); c.push(l, x) } l }
                _ => wrong(c, a[0], format!("can't loop over {}", type_name(a[0]))),
            }
        }
        32 => { want_int(c, a[0]); a[0] }
        60 => { for v in a { c.release(*v) } NONE }
        61 => parallel(c, a),
        62 => modsum(a),
        33 => { // spawn: code address, args...
            let mut args = Vec::new();
            for x in &a[1..] { pack(c, *x, &mut args) }
            let stack = if cfg!(windows) { 0 } else { mmap(STACK) };
            let t = alloc::boxed::Box::into_raw(alloc::boxed::Box::new(Task {
                code: un(a[0]) as usize, globals: c.globals as usize, nglobals: c.nglobals, args, n: n - 1, stack,
            }));
            lock(); LIVE += 1; unlock();
            TASKS.fetch_add(1, SeqCst);
            if clone_task(stack + STACK, t) < 0 { c.err("can't start a new task") }
            NONE
        }
        34 => { // cst binding
            // No collection while copying: half-built copies are only reachable from `seen`.
            let t = c.threshold; c.threshold = usize::MAX;
            let v = c.freeze(a[0], &mut BTreeMap::new());
            c.threshold = t; v
        }
        35 => c.err("integer overflow"),
        36 => c.err("division by zero"),
        37 => c.err(&format!("index {} is outside {} bytes", un(a[1]), w(a[0], 0))),
        // ---- standard ----
        100 => {
            let mut o = String::new();
            for x in a.iter() { show(*x, &mut o, false) }
            o.push('\n'); out(1, o.as_bytes()); NONE
        }
        101 => int(match kind(a[0]) {
            STR => s(a[0]).chars().count(),
            LIST => items(a[0]).len(),
            MAP => items(w(a[0], 0)).len(),
            BYTES => w(a[0], 0) as usize,
            _ => wrong(c, a[0], format!("{} has no length", type_name(a[0]))),
        } as i64),
        102 => { c.push(mutable(c, want(c, a[0], LIST, "a list")), a[1]); a[0] }
        103 => { let t = text(a[0]); c.str(&t) }
        104 => match if kind(a[0]) == STR { parse_num(s(a[0])) } else { as_num(a[0]) } {
            Some((m, 0)) if !(IMIN..=IMAX).contains(&m) => c.fail(&format!("'{}' is too big for an int", text(a[0]))),
            Some((m, sc)) => c.num(m, sc),
            None => c.fail(&format!("'{}' is not a number", text(a[0]))),
        },
        105 => c.str(type_name(a[0])),
        106 => {
            lock(); QUEUES.push(Default::default()); let id = QUEUES.len() - 1; unlock();
            let v = c.alloc(CHAN, 1); setw(v, 0, id as u64); v
        }
        107 => {
            let id = w(want(c, a[0], CHAN, "a channel"), 0) as usize;
            let mut d = Vec::new();
            pack(c, a[1], &mut d);
            lock(); QUEUES[id].push_back(d); WAITING = 0; unlock(); wake(); NONE
        }
        108 => {
            let id = w(want(c, a[0], CHAN, "a channel"), 0) as usize;
            let mut counted = false;
            let mut strikes = 0;
            loop {
                let seq = SEQ.load(SeqCst);
                lock();
                if let Some(d) = QUEUES[id].pop_front() {
                    if counted && WAITING > 0 { WAITING -= 1 }
                    unlock();
                    return unpack(c, &mut &d[..]);
                }
                if !counted || WAITING == 0 { WAITING += 1; counted = true }
                if WAITING >= LIVE && QUEUES.iter().all(|q| q.is_empty()) { strikes += 1 } else { strikes = 0 }
                unlock();
                if strikes > 5 { c.err("deadlock: every task is waiting on receive:") }
                let ts = [0u64, 20_000_000];
                sys(202, &SEQ as *const _ as usize, 0, seq as usize, ts.as_ptr() as usize, 0, 0);
            }
        }
        // ---- math ----
        120 => match as_num(a[0]) { Some((m, sc)) => c.num(m.abs(), sc), None => c.err("abs: needs a number") },
        121 => if compare(c, a[0], a[1]).is_le() { a[0] } else { a[1] },
        122 => if compare(c, a[0], a[1]).is_ge() { a[0] } else { a[1] },
        123..=125 => {
            let Some((m, sc)) = as_num(a[0]) else { wrong(c, a[0], format!("expected a number, got {}", type_name(a[0]))) };
            let p = 10i128.pow(sc);
            c.num(match op {
                123 => m.div_euclid(p),
                124 => -(-m).div_euclid(p),
                _ => (m.abs() + p / 2) / p * m.signum(),
            }, 0)
        }
        126 => {
            let Some((m, sc)) = as_num(a[0]) else { wrong(c, a[0], format!("sqrt: needs a number, got {}", type_name(a[0]))) };
            if m < 0 { return c.fail("sqrt: of a negative number") }
            let mut x = m as u128;
            let mut k = sc;
            while k < 24 || k % 2 == 1 {
                match x.checked_mul(10) { Some(y) => { x = y; k += 1 } None => break }
            }
            if k % 2 == 1 { x /= 10; k -= 1 }
            let (mut r, mut k) = (x.isqrt(), k / 2);
            while k > 12 { r /= 10; k -= 1 }
            c.num(r as i128, k)
        }
        127 => {
            let e = want_int(c, a[1]);
            if e < 0 { c.err("pow: the exponent can't be negative") }
            let (mut r, mut base, mut e) = (int(1), a[0], e);
            while e > 0 {
                if e & 1 == 1 { r = arith(c, 2, r, base) }
                e >>= 1;
                if e > 0 { base = arith(c, 2, base, base) }
            }
            r
        }
        // ---- text ----
        140 => { let t = st(c, a[0]).to_uppercase(); c.str(&t) }
        141 => { let t = st(c, a[0]).to_lowercase(); c.str(&t) }
        142 => c.str(st(c, a[0]).trim()),
        143 => {
            let (t, sep) = (st(c, a[0]), st(c, a[1]));
            let l = c.list(&[]);
            // An empty separator splits into characters (Rust's split would also give an empty text at each end).
            if sep.is_empty() { for ch in t.chars() { let v = c.str(ch.encode_utf8(&mut [0; 4])); c.push(l, v) } }
            else { for part in t.split(sep) { let v = c.str(part); c.push(l, v) } }
            l
        }
        144 => {
            let parts: Vec<String> = items(want(c, a[0], LIST, "a list")).iter().map(|x| text(*x)).collect();
            let t = parts.join(st(c, a[1])); c.str(&t)
        }
        145 => { let t = st(c, a[0]).replace(st(c, a[1]), st(c, a[2])); c.str(&t) }
        146 => b(match kind(a[0]) { LIST => find(a[0], a[1]).is_some(), MAP => mfind(a[0], a[1]).is_some(), _ => st(c, a[0]).contains(st(c, a[1])) }),
        147 => b(st(c, a[0]).starts_with(st(c, a[1]))),
        148 => b(st(c, a[0]).ends_with(st(c, a[1]))),
        149 => {
            let (from, to) = (want_int(c, a[1]).max(0) as usize, want_int(c, a[2]).max(0) as usize);
            if kind(a[0]) == LIST {
                let l = items(a[0]);
                let to = to.min(l.len());
                c.list(&l[from.min(to)..to])
            } else {
                let t: String = st(c, a[0]).chars().skip(from).take(to.saturating_sub(from)).collect();
                c.str(&t)
            }
        }
        // ---- list ----
        // sort and reverse change the list they are given and give it back; a cst list can't change, so it gets a changed copy.
        160 => {
            let l = want(c, a[0], LIST, "a list");
            let mut v: Vec<V> = items(l).to_vec();
            v.sort_by(|x, y| compare(c, *x, *y));
            if is_frozen(l) { c.list(&v) } else { for (i, x) in v.iter().enumerate() { setw(w(l, 2), i, *x) } l }
        }
        161 => {
            let l = want(c, a[0], LIST, "a list");
            let mut v: Vec<V> = items(l).to_vec(); v.reverse();
            if is_frozen(l) { c.list(&v) } else { for (i, x) in v.iter().enumerate() { setw(w(l, 2), i, *x) } l }
        }
        162 => {
            let (from, to) = (want_int(c, a[0]), want_int(c, a[1]));
            if to as i128 - from as i128 >= 100_000_000 {
                c.err(&format!("range: {} to {} is {} numbers, and a list can't be that long. To count that far, use  for: i, {} to {}", from, to, to as i128 - from as i128 + 1, from, to))
            }
            let l = c.list(&[]);
            for i in from..=to { c.push(l, int(i)) }
            l
        }
        163 => {
            let len = items(mutable(c, want(c, a[0], LIST, "a list"))).len();
            if len == 0 { return NONE }
            let x = items(a[0])[len - 1];
            setw(a[0], 0, len as u64 - 1); x
        }
        164 => c.list(items(w(want(c, a[0], MAP, "a map"), 0))),
        165 => c.list(items(w(want(c, a[0], MAP, "a map"), 1))),
        // ---- file ----
        180 => read_file(c, a[0]),
        181 => write_file(c, a[0], a[1], 0o1101),
        182 => write_file(c, a[0], a[1], 0o2101),
        183 => { let z = path(c, a[0]); b(sys(21, z.as_ptr() as usize, 0, 0, 0, 0, 0) == 0) }
        184 => { let z = path(c, a[0]); let r = sys(87, z.as_ptr() as usize, 0, 0, 0, 0, 0); if r == 0 { TRUE } else { c.fail(&format!("can't delete {}{}", s(a[0]), why(r))) } }
        186 => create_file(c, a[0]),
        187 => create_folder(c, a[0]),
        188 => delete_folder(c, &a),
        189 => list_folder(c, a[0]),
        190 => make_executable(c, a[0]),
        150 => code_of(c, a[0]),
        151 => char_of(c, a[0]),
        310..=319 | 326..=329 => bytes_op(c, op, &a),
        #[cfg(gui)]
        400..=459 => gui::op(c, op, &a),
        #[cfg(not(gui))]
        400..=459 => c.fail("the window functions are not in this runtime: add  u: gui  to the program"),
        320..=325 => bits_op(c, op, &a),
        244 => command(c, &a),
        245 => { let p = self_path(); c.str(&p) }
        246 => launch(c, &a),
        // win: dll, name, values... calls a function of a Windows library.
        332 => {
            #[cfg(windows)]
            {
                let mut v = [0usize; 8];
                for i in 0..8 { if i + 2 < a.len() { v[i] = un(a[i + 2]) as usize } }
                match win::call(&text(a[0]), &text(a[1]), v) {
                    Some(r) => int(r as i64),
                    None => c.err(&format!("win: there is no {} in {}", text(a[1]), text(a[0]))),
                }
            }
            #[cfg(not(windows))]
            c.err("win: calls Windows libraries, and this program is not for Windows")
        }
        // winctl: function address, ignore. Runs the function when Ctrl+C arrives (none: clears it).
        333 => {
            #[cfg(windows)]
            win::on_ctrl(if a[0] == NONE { 0 } else { un(a[0]) as usize }, c.globals as usize, c.nglobals, a[1] == TRUE);
            #[cfg(not(windows))]
            c.err("winctl: calls Windows, and this program is not for Windows");
            NONE
        }
        300 => request(c, &a, false),
        301 => request(c, &a, true),
        185 => {
            let t = read_file(c, a[0]);
            if kind(t) == FAIL { return t }
            let l = c.list(&[]);
            for line in s(t).lines() { let v = c.str(line); c.push(l, v) }
            core::hint::black_box(t);
            l
        }
        // ---- time ----
        200 => int(clock(0).0),
        201 => { let (sec, ns) = clock(1); int(sec * 1000 + ns / 1_000_000) }
        202 => {
            let ms = want_int(c, a[0]).max(0) as u64;
            let ts = [ms / 1000, ms % 1000 * 1_000_000];
            sys(35, ts.as_ptr() as usize, 0, 0, 0, 0, 0); NONE
        }
        // ---- random ----
        220 => {
            let (lo, hi) = (want_int(c, a[0]), want_int(c, a[1]));
            if hi < lo { c.err("random: the second number must not be smaller than the first") }
            int(lo + (random() as u128 % (hi as i128 - lo as i128 + 1) as u128) as i64)
        }
        221 => {
            let l = items(want(c, a[0], LIST, "a list"));
            if l.is_empty() { NONE } else { l[random() as usize % l.len()] }
        }
        // ---- system ----
        240 => {
            let argc = *(ARGV as *const usize);
            let l = c.list(&[]);
            for i in 1..argc {
                let p = *(ARGV as *const usize).add(1 + i) as *const u8;
                let t = String::from_utf8_lossy(core::slice::from_raw_parts(p, strlen(p))).into_owned();
                let v = c.str(&t); c.push(l, v)
            }
            l
        }
        241 => {
            let key = st(c, a[0]);
            let mut i = *(ARGV as *const usize) + 2;
            loop {
                let p = *(ARGV as *const usize).add(i) as *const u8;
                if p.is_null() { return NONE }
                let e = String::from_utf8_lossy(core::slice::from_raw_parts(p, strlen(p))).into_owned();
                if let Some((k, v)) = e.split_once('=') { if k == key { return c.str(v) } }
                i += 1;
            }
        }
        242 => {
            if let Some(p) = a.first() { out(1, text(*p).as_bytes()) }
            match read_line() { Some(t) => c.str(&t), None => NONE }
        }
        243 => { sys(231, want_int(c, a[0]) as usize, 0, 0, 0, 0, 0); NONE }
        // ---- console ----
        280 | 281 => {
            let mut o = String::new();
            for x in a.iter() { show(*x, &mut o, false) }
            if op == 281 { o.push('\n') }
            out(op - 279, o.as_bytes()); NONE
        }
        282 => paint(c, a[0], a[1], 30),
        283 => paint(c, a[0], a[1], 40),
        284 => paint_rgb(c, &a, 38),
        285 => paint_rgb(c, &a, 48),
        286 => {
            let (on, off) = match st(c, a[0]) {
                "bold" => (1, 22), "dim" => (2, 22), "italic" => (3, 23), "underline" => (4, 24),
                "blink" => (5, 25), "reverse" => (7, 27), "strike" => (9, 29),
                n => c.err(&format!("'{}' is not a style. Use bold, dim, italic, underline, blink, reverse or strike", n)),
            };
            let t = format!("\x1b[{}m{}\x1b[{}m", on, text(a[1]), off);
            c.str(&t)
        }
        287 => { out(1, b"\x1b[2J\x1b[H"); NONE }
        288 => {
            let t = format!("\x1b[{};{}H", want_int(c, a[0]), want_int(c, a[1]));
            out(1, t.as_bytes()); NONE
        }
        289 => { out(1, b"\x1b[?25l"); NONE }
        290 => { out(1, b"\x1b[?25h"); NONE }
        291 => { let t = format!("\x1b]0;{}\x07", text(a[0])); out(1, t.as_bytes()); NONE }
        292 => { out(1, b"\x07"); NONE }
        293 => int(window().0),
        294 => int(window().1),
        295 => { let mut t = [0u8; 64]; b(sys(16, 1, 0x5401, t.as_mut_ptr() as usize, 0, 0, 0) == 0) }
        296 => {
            if let Some(p) = a.first() { out(1, text(*p).as_bytes()) }
            let mut old = [0u32; 16];
            let tty = sys(16, 0, 0x5401, old.as_mut_ptr() as usize, 0, 0, 0) == 0;
            if tty {
                // Echo off, and signals off so Ctrl+C can't exit before echo is restored.
                let mut quiet = old;
                quiet[3] &= !(8 | 1);
                sys(16, 0, 0x5402, quiet.as_ptr() as usize, 0, 0, 0);
            }
            let line = read_line();
            if tty {
                sys(16, 0, 0x5402, old.as_ptr() as usize, 0, 0, 0);
                out(1, b"\n");
                if line.as_ref().map_or(false, |l| l.contains('\x03')) { sys(231, 130, 0, 0, 0, 0, 0); }
            }
            match line { Some(t) => c.str(&t), None => NONE }
        }
        297 => {
            let t = text(a[0]) + " [y/n] ";
            out(1, t.as_bytes());
            b(read_line().map_or(false, |l| matches!(l.trim().to_lowercase().as_str(), "y" | "yes")))
        }
        298 => {
            let unit = a.first().map_or(String::from("-"), |x| text(*x));
            let each = unit.chars().count();
            if each == 0 { c.err("rule: needs at least one character") }
            let mut o: String = unit.chars().cycle().take(window().0 as usize).collect();
            o.push('\n');
            out(1, o.as_bytes()); NONE
        }
        // ---- json ----
        260 => { let mut o = String::new(); if to_json(a[0], &mut o) { c.str(&o) } else { c.fail("to_json: the value contains itself") } }
        261 => {
            let t = st(c, a[0]).as_bytes();
            let mut i = 0;
            match from_json(c, t, &mut i, 0) {
                Some(v) if t[i..].iter().all(|x| x.is_ascii_whitespace()) => v,
                _ => c.fail("invalid json"),
            }
        }
        _ => c.err("unknown runtime operation"),
    }
}
