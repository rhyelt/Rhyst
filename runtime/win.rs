// Windows x86_64: the handful of Linux system calls the runtime uses, implemented on kernel32.
use super::*;
use core::ffi::c_void;
type H = isize;

#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn ExitProcess(code: u32) -> !;
    fn ExitThread(code: u32) -> !;
    fn GetStdHandle(n: u32) -> H;
    fn ReadFile(h: H, buf: *mut u8, len: u32, read: *mut u32, ov: *mut c_void) -> i32;
    fn WriteFile(h: H, buf: *const u8, len: u32, written: *mut u32, ov: *mut c_void) -> i32;
    fn CreateFileW(path: *const u16, access: u32, share: u32, sec: *mut c_void, how: u32, flags: u32, tmpl: H) -> H;
    fn CloseHandle(h: H) -> i32;
    fn SetFilePointerEx(h: H, to: i64, now: *mut i64, from: u32) -> i32;
    fn DeleteFileW(path: *const u16) -> i32;
    fn CreateDirectoryW(path: *const u16, sec: *mut c_void) -> i32;
    fn RemoveDirectoryW(path: *const u16) -> i32;
    fn FindFirstFileW(pattern: *const u16, data: *mut u32) -> H;
    fn FindNextFileW(h: H, data: *mut u32) -> i32;
    fn FindClose(h: H) -> i32;
    fn GetFileAttributesW(path: *const u16) -> u32;
    fn VirtualAlloc(at: usize, len: usize, kind: u32, protect: u32) -> usize;
    fn VirtualFree(at: usize, len: usize, kind: u32) -> i32;
    fn VirtualProtect(at: usize, len: usize, protect: u32, old: *mut u32) -> i32;
    fn FlushInstructionCache(process: H, at: usize, len: usize) -> i32;
    fn Sleep(ms: u32);
    fn GetSystemTimePreciseAsFileTime(t: *mut u64);
    fn QueryPerformanceCounter(t: *mut i64) -> i32;
    fn QueryPerformanceFrequency(t: *mut i64) -> i32;
    fn GetActiveProcessorCount(group: u16) -> u32;
    fn GetConsoleMode(h: H, mode: *mut u32) -> i32;
    fn SetConsoleMode(h: H, mode: u32) -> i32;
    fn SetConsoleOutputCP(cp: u32) -> i32;
    fn GetConsoleScreenBufferInfo(h: H, info: *mut i16) -> i32;
    fn GetCommandLineW() -> *const u16;
    fn GetEnvironmentStringsW() -> *const u16;
    fn GetModuleFileNameW(module: H, buf: *mut u16, len: u32) -> u32;
    fn CreateThread(sec: *mut c_void, stack: usize, f: unsafe extern "system" fn(usize) -> u32, arg: usize, flags: u32, id: *mut u32) -> H;
    fn WaitForSingleObject(h: H, ms: u32) -> u32;
}
#[link(name = "api-ms-win-core-synch-l1-2-0", kind = "raw-dylib")]
extern "system" {
    fn WaitOnAddress(addr: usize, expect: *const u32, size: usize, ms: u32) -> i32;
    fn WakeByAddressAll(addr: usize);
}
#[link(name = "shell32", kind = "raw-dylib")]
extern "system" {
    fn CommandLineToArgvW(line: *const u16, n: *mut i32) -> *const *const u16;
}
#[link(name = "bcrypt", kind = "raw-dylib")]
extern "system" {
    fn BCryptGenRandom(alg: usize, buf: usize, len: u32, flags: u32) -> i32;
}

#[no_mangle] pub static _fltused: i32 = 0;

fn handle(fd: usize) -> H {
    if fd < 3 { unsafe { GetStdHandle((-10 - fd as i32) as u32) } } else { fd as H }
}
unsafe fn wide(path: usize) -> Vec<u16> {
    let p = path as *const u8;
    let t = core::str::from_utf8_unchecked(core::slice::from_raw_parts(p, strlen(p)));
    t.encode_utf16().chain([0]).collect()
}
unsafe fn narrow(p: *const u16) -> (String, usize) {
    let mut n = 0;
    while *p.add(n) != 0 { n += 1 }
    (String::from_utf16_lossy(core::slice::from_raw_parts(p, n)), n)
}

unsafe fn attributes(p: &str) -> u32 {
    let z: Vec<u16> = p.encode_utf16().chain([0]).collect();
    GetFileAttributesW(z.as_ptr())
}
pub unsafe fn is_folder(p: &str) -> bool {
    let a = attributes(p);
    a != u32::MAX && a & 0x10 != 0
}
/// Names inside a folder. None if it can't be read or is a link to somewhere else.
pub unsafe fn entries(p: &str) -> Option<Vec<String>> {
    let a = attributes(p);
    if a == u32::MAX || a & 0x10 == 0 || a & 0x400 != 0 { return None }
    let z: Vec<u16> = p.encode_utf16().chain("/*".encode_utf16()).chain([0]).collect();
    let mut data = [0u32; 148];
    let h = FindFirstFileW(z.as_ptr(), data.as_mut_ptr());
    if h == -1 { return None }
    let mut names = Vec::new();
    loop {
        let name = narrow((data.as_ptr() as *const u16).add(22)).0;
        if name != "." && name != ".." { names.push(name) }
        if FindNextFileW(h, data.as_mut_ptr()) == 0 { break }
    }
    FindClose(h);
    Some(names)
}
/// Deletes a file or a link itself (including a junction). False for a real folder.
pub unsafe fn unlink_entry(p: &str) -> bool {
    let z: Vec<u16> = p.encode_utf16().chain([0]).collect();
    let a = attributes(p);
    if a != u32::MAX && a & 0x410 == 0x410 { return RemoveDirectoryW(z.as_ptr()) != 0 }
    DeleteFileW(z.as_ptr()) != 0
}

pub unsafe fn sys(n: usize, a: usize, b: usize, c: usize, d: usize, _e: usize, _f: usize) -> isize {
    let mut done = 0u32;
    let null = core::ptr::null_mut();
    match n {
        0 => if ReadFile(handle(a), b as *mut u8, c as u32, &mut done, null) != 0 { done as isize } else { 0 },
        1 => if WriteFile(handle(a), b as *const u8, c as u32, &mut done, null) != 0 { done as isize } else { -1 },
        2 => {
            let (access, how) = match b {
                0 => (0x8000_0000, 3),      // read an existing file
                0o301 => (0x4000_0000, 1),   // create, failing if it exists
                0o2101 => (4, 4),           // append, creating it if needed
                _ => (0x4000_0000, 2),      // write, replacing it
            };
            CreateFileW(wide(a).as_ptr(), access, 7, null, how, 0x80, 0)
        }
        3 => { CloseHandle(handle(a)); 0 }
        9 => match VirtualAlloc(0, b, 0x3000, 4) { 0 => -12, p => p as isize },
        11 => { VirtualFree(a, 0, 0x8000); 0 }
        16 => {
            let h = handle(a);
            let t = c as *mut u32;
            match b {
                0x5413 => {
                    let mut info = [0i16; 11];
                    if GetConsoleScreenBufferInfo(h, info.as_mut_ptr()) == 0 { return -1 }
                    let ws = c as *mut u16;
                    *ws = (info[8] - info[6] + 1) as u16;
                    *ws.add(1) = (info[7] - info[5] + 1) as u16;
                    0
                }
                0x5401 => {
                    let mut mode = 0;
                    if GetConsoleMode(h, &mut mode) == 0 { return -1 }
                    // Echo and Ctrl+C handling, in the bits termios keeps them in.
                    *t.add(3) = (mode & 1) | if mode & 4 != 0 { 8 } else { 0 };
                    0
                }
                _ => {
                    let mut mode = 0;
                    GetConsoleMode(h, &mut mode);
                    let l = *t.add(3);
                    SetConsoleMode(h, mode & !5 | (l & 1) | if l & 8 != 0 { 4 } else { 0 });
                    0
                }
            }
        }
        21 => if GetFileAttributesW(wide(a).as_ptr()) != u32::MAX { 0 } else { -1 },
        35 => {
            let t = a as *const i64;
            Sleep((*t * 1000 + *t.add(1) / 1_000_000) as u32);
            0
        }
        60 => ExitThread(0),
        83 => if CreateDirectoryW(wide(a).as_ptr(), null) != 0 { 0 } else { -1 },
        84 => if RemoveDirectoryW(wide(a).as_ptr()) != 0 { 0 } else { -1 },
        87 => if DeleteFileW(wide(a).as_ptr()) != 0 { 0 } else { -1 },
        202 => {
            if b == 1 { WakeByAddressAll(a); return 0 }
            let expect = c as u32;
            let ms = if d == 0 { u32::MAX } else { let t = d as *const u64; (*t * 1000 + *t.add(1) / 1_000_000).max(1) as u32 };
            WaitOnAddress(a, &expect, 4, ms);
            0
        }
        204 => {
            let cores = GetActiveProcessorCount(0xffff).clamp(1, 64);
            *(c as *mut u64) = u64::MAX >> (64 - cores);
            8
        }
        228 => {
            let out = b as *mut i64;
            if a == 0 {
                let mut t = 0u64;
                GetSystemTimePreciseAsFileTime(&mut t);
                let t = t as i64 - 116_444_736_000_000_000;
                *out = t / 10_000_000;
                *out.add(1) = t % 10_000_000 * 100;
            } else {
                let (mut t, mut f) = (0i64, 0i64);
                QueryPerformanceCounter(&mut t);
                QueryPerformanceFrequency(&mut f);
                *out = t / f;
                *out.add(1) = (t % f) * 1_000_000_000 / f;
            }
            0
        }
        231 => ExitProcess(a as u32),
        318 => { BCryptGenRandom(0, a, b as u32, 2); b as isize }
        _ => -38,
    }
}

/// Runs f(arg) on a new thread with room for deep recursion. If `exited` is given,
/// it is set to 0 once f has returned.
pub unsafe fn spawn(f: unsafe extern "sysv64" fn(usize), arg: usize, exited: usize) -> isize {
    unsafe extern "system" fn body(p: usize) -> u32 {
        let [f, arg, exited] = *alloc::boxed::Box::from_raw(p as *mut [usize; 3]);
        let f: unsafe extern "sysv64" fn(usize) = core::mem::transmute(f);
        f(arg);
        if exited != 0 {
            (*(exited as *const AtomicU32)).store(0, SeqCst);
            WakeByAddressAll(exited);
        }
        0
    }
    let p = alloc::boxed::Box::into_raw(alloc::boxed::Box::new([f as usize, arg, exited]));
    // 0x10000: the size is address space to reserve, not memory to commit.
    let h = CreateThread(core::ptr::null_mut(), STACK, body, p as usize, 0x10000, core::ptr::null_mut());
    if h == 0 { return -1 }
    CloseHandle(h);
    0
}

unsafe extern "system" fn main_thread(_: usize) -> u32 {
    let mut name = [0u16; 1024];
    GetModuleFileNameW(0, name.as_mut_ptr(), 1024);
    let h = CreateFileW(name.as_ptr(), 0x8000_0000, 7, core::ptr::null_mut(), 3, 0x80, 0);
    if h == -1 { die("can't open own executable") }
    let mut t = [0u64; 4];
    let mut n = 0u32;
    SetFilePointerEx(h, -32, core::ptr::null_mut(), 2);
    ReadFile(h, t.as_mut_ptr() as *mut u8, 32, &mut n, core::ptr::null_mut());
    if t[3] != 0x5453594852 { die("no Rhyst program attached to this runtime") }
    let len = t[1] as usize;
    if VirtualAlloc(0x10000000, len, 0x3000, 4) != 0x10000000 { die("can't map program code") }
    SetFilePointerEx(h, t[0] as i64, core::ptr::null_mut(), 0);
    ReadFile(h, 0x10000000 as *mut u8, len as u32, &mut n, core::ptr::null_mut());
    CloseHandle(h);
    let mut old = 0u32;
    VirtualProtect(0x10000000, len, 0x20, &mut old);
    FlushInstructionCache(-1, 0x10000000, len);

    // Arguments and environment, laid out the way Linux hands them to a program.
    let mut block: Vec<usize> = Vec::new();
    let mut argc = 0i32;
    let argv = CommandLineToArgvW(GetCommandLineW(), &mut argc);
    let keep = |s: String| (s + "\0").leak().as_ptr() as usize;
    block.push(argc as usize);
    for i in 0..argc as usize { block.push(keep(narrow(*argv.add(i)).0)) }
    block.push(0);
    let mut e = GetEnvironmentStringsW();
    while *e != 0 {
        let (s, n) = narrow(e);
        if !s.starts_with('=') { block.push(keep(s)) }
        e = e.add(n + 1);
    }
    block.push(0);
    ARGV = block.leak().as_ptr() as usize;
    SEED = random();
    run_program(t[2] as usize)
}

#[no_mangle]
pub unsafe extern "system" fn start() -> ! {
    SetConsoleOutputCP(65001);
    for fd in [1, 2] {
        let mut mode = 0;
        if GetConsoleMode(handle(fd), &mut mode) != 0 { SetConsoleMode(handle(fd), mode | 4); } // ANSI colors
    }
    let h = CreateThread(core::ptr::null_mut(), STACK, main_thread, 0, 0x10000, core::ptr::null_mut());
    WaitForSingleObject(h, u32::MAX);
    ExitProcess(1)
}

// Normally supplied by the C runtime, which is not linked.
global_asm!(
    ".globl __chkstk", "__chkstk:",
    "push rcx", "push rax", "lea rcx, [rsp + 24]",
    "cmp rax, 0x1000", "jb 3f",
    "2:", "sub rcx, 0x1000", "test [rcx], rcx", "sub rax, 0x1000", "cmp rax, 0x1000", "ja 2b",
    "3:", "sub rcx, rax", "test [rcx], rcx", "pop rax", "pop rcx", "ret",
);
#[no_mangle]
pub unsafe extern "C" fn wcslen(p: *const u16) -> usize {
    let mut n = 0;
    while core::ptr::read_volatile(p.add(n)) != 0 { n += 1 }
    n
}
// Referenced by unwind tables only; the runtime aborts on panic and never unwinds.
#[no_mangle]
pub extern "C" fn __CxxFrameHandler3() {}
