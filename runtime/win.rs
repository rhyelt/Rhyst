// Windows x86_64: the handful of Linux system calls the runtime uses, implemented on kernel32.
use super::*;
use core::ffi::c_void;
type H = isize;

#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn ExitProcess(code: u32) -> !;
    fn ExitThread(code: u32) -> !;
    fn GetLastError() -> u32;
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
    fn GetTempPathW(len: u32, buf: *mut u16) -> u32;
    fn GetTempFileNameW(dir: *const u16, prefix: *const u16, unique: u32, buf: *mut u16) -> u32;
    fn CreateProcessW(app: *const u16, line: *mut u16, psec: *mut c_void, tsec: *mut c_void, inherit: i32, flags: u32,
                      env: *mut c_void, dir: *const u16, startup: *const usize, info: *mut usize) -> i32;
    fn GetExitCodeProcess(h: H, code: *mut u32) -> i32;
    fn LoadLibraryA(name: *const u8) -> usize;
    fn GetProcAddress(module: usize, name: *const u8) -> usize;
    fn SetConsoleCtrlHandler(f: usize, add: i32) -> i32;
}

static mut FOUND: Option<BTreeMap<String, usize>> = None;
/// Calls a function of a Windows library by name, with up to 8 values (win: dll, name, ...). Gives rax as it is.
pub unsafe fn call(dll: &str, name: &str, a: [usize; 8]) -> Option<usize> {
    let key = alloc::format!("{dll}\0{name}");
    lock();
    let known = (*core::ptr::addr_of_mut!(FOUND)).get_or_insert_with(BTreeMap::new).get(&key).copied();
    unlock();
    let f = match known {
        Some(f) => f,
        None => {
            let d = alloc::format!("{dll}\0");
            let n = alloc::format!("{name}\0");
            let m = LoadLibraryA(d.as_ptr());
            if m == 0 { return None }
            let f = GetProcAddress(m, n.as_ptr());
            if f == 0 { return None }
            lock();
            (*core::ptr::addr_of_mut!(FOUND)).get_or_insert_with(BTreeMap::new).insert(key, f);
            unlock();
            f
        }
    };
    let f: unsafe extern "system" fn(usize, usize, usize, usize, usize, usize, usize, usize) -> usize = core::mem::transmute(f);
    Some(f(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]))
}

// A Rhyst function that runs when Ctrl+C or a close arrives: (code address, globals, number of globals).
static mut CTRL: [usize; 3] = [0; 3];
unsafe extern "system" fn ctrl_event(kind: u32) -> i32 {
    if CTRL[0] == 0 { return 0 }
    let sig: i64 = if kind <= 1 { 2 } else { 15 };
    let mut args = alloc::vec![0u8];
    args.extend_from_slice(&(((sig << 1) | 1) as u64).to_le_bytes());
    let t = alloc::boxed::Box::into_raw(alloc::boxed::Box::new(Task { code: CTRL[0], globals: CTRL[1], nglobals: CTRL[2], args, n: 1, stack: 0 }));
    lock(); LIVE += 1; unlock();
    TASKS.fetch_add(1, SeqCst);
    unsafe extern "sysv64" fn go(t: usize) { task_main(t as *mut Task) }
    spawn(go, t as usize, 0);
    1
}
/// Sets (code != 0) or clears the Rhyst function for Ctrl+C. `ignore` makes Ctrl+C do nothing.
pub unsafe fn on_ctrl(code: usize, globals: usize, nglobals: usize, ignore: bool) {
    CTRL = [code, globals, nglobals];
    SetConsoleCtrlHandler(0, ignore as i32);
    SetConsoleCtrlHandler(ctrl_event as usize, (code != 0) as i32);
}
#[link(name = "winhttp", kind = "raw-dylib")]
extern "system" {
    fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> H;
    fn WinHttpSetTimeouts(h: H, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    fn WinHttpCrackUrl(url: *const u16, len: u32, flags: u32, parts: *mut UrlParts) -> i32;
    fn WinHttpConnect(session: H, host: *const u16, port: u16, reserved: u32) -> H;
    fn WinHttpOpenRequest(conn: H, verb: *const u16, path: *const u16, version: *const u16, referrer: *const u16, accept: *const c_void, flags: u32) -> H;
    fn WinHttpSendRequest(req: H, headers: *const u16, headers_len: u32, body: *const u8, body_len: u32, total: u32, context: usize) -> i32;
    fn WinHttpReceiveResponse(req: H, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(req: H, what: u32, name: *const u16, buf: *mut u32, len: *mut u32, index: *mut u32) -> i32;
    fn WinHttpReadData(req: H, buf: *mut u8, len: u32, read: *mut u32) -> i32;
    fn WinHttpCloseHandle(h: H) -> i32;
}
#[repr(C)]
struct UrlParts {
    size: u32, scheme: *const u16, scheme_len: u32, kind: i32,
    host: *const u16, host_len: u32, port: u16,
    user: *const u16, user_len: u32, password: *const u16, password_len: u32,
    path: *const u16, path_len: u32, extra: *const u16, extra_len: u32,
}
fn utf16(t: &str) -> Vec<u16> { t.encode_utf16().chain([0]).collect() }

/// One argument, quoted the way Windows programs take their command line apart.
fn quote(arg: &str, line: &mut String) {
    if !arg.is_empty() && !arg.contains(|c| matches!(c, ' ' | '\t' | '\n' | '"')) { return line.push_str(arg) }
    line.push('"');
    let mut slashes = 0;
    for ch in arg.chars() {
        if ch == '"' {
            for _ in 0..slashes + 1 { line.push('\\') }
        }
        slashes = if ch == '\\' { slashes + 1 } else { 0 };
        line.push(ch);
    }
    for _ in 0..slashes { line.push('\\') }
    line.push('"');
}
unsafe fn scratch_file() -> H {
    let mut dir = [0u16; 300];
    let mut name = [0u16; 300];
    GetTempPathW(300, dir.as_mut_ptr());
    if GetTempFileNameW(dir.as_ptr(), utf16("rhy").as_ptr(), 0, name.as_mut_ptr()) == 0 { return -1 }
    let mut inheritable = [24usize, 0, 1];
    CreateFileW(name.as_ptr(), 0xC000_0000, 7, inheritable.as_mut_ptr() as *mut c_void, 2, 0x0400_0100, 0)
}
unsafe fn take(h: H) -> Vec<u8> {
    SetFilePointerEx(h, 0, core::ptr::null_mut(), 0);
    let mut all = Vec::new();
    let mut buf = [0u8; 8192];
    let mut n = 0u32;
    while ReadFile(h, buf.as_mut_ptr(), 8192, &mut n, core::ptr::null_mut()) != 0 && n > 0 {
        all.extend_from_slice(&buf[..n as usize]);
    }
    CloseHandle(h);
    all
}
/// Runs a program to completion, without a shell. Gives its exit code, stdout and stderr.
pub unsafe fn self_path() -> String {
    let mut name = [0u16; 1024];
    let n = GetModuleFileNameW(0, name.as_mut_ptr(), 1024) as usize;
    String::from_utf16_lossy(&name[..n]).replace('\\', "/")
}
pub unsafe fn run_process(args: &[String], _input: Option<&[u8]>, inherit: bool) -> Result<(i64, Vec<u8>, Vec<u8>), String> {
    let name = &args[0];
    // Batch files are run by cmd.exe, which would interpret characters in the arguments as commands.
    let plain = name.trim_end_matches(|c| c == '.' || c == ' ').to_ascii_lowercase();
    if plain.ends_with(".bat") || plain.ends_with(".cmd") {
        return Err(format!("{} is a batch file, and arguments can't be passed to those safely", name));
    }
    if name.is_empty() || name.contains('"') { return Err(format!("can't find a program called {}", name)) }
    let mut line = format!("\"{}\"", name.replace('/', "\\"));
    for a in &args[1..] { line.push(' '); quote(a, &mut line) }
    let mut line = utf16(&line);
    let (o, e) = if inherit { (GetStdHandle(-11i32 as u32), GetStdHandle(-12i32 as u32)) } else { (scratch_file(), scratch_file()) };
    if o == -1 || e == -1 { return Err("can't create a temporary file".to_string()) }
    let mut startup = [0usize; 13];
    startup[0] = 104;
    startup[7] = 0x100 << 32; // use the three handles below
    startup[10] = GetStdHandle(-10i32 as u32) as usize;
    startup[11] = o as usize;
    startup[12] = e as usize;
    let mut info = [0usize; 3];
    let null = core::ptr::null_mut();
    if CreateProcessW(core::ptr::null(), line.as_mut_ptr(), null, null, 1, 0, null, core::ptr::null(), startup.as_ptr(), info.as_mut_ptr()) == 0 {
        if !inherit { CloseHandle(o); CloseHandle(e); }
        return Err(format!("can't find a program called {}", name));
    }
    let process = info[0] as H;
    WaitForSingleObject(process, u32::MAX);
    let mut code = 0u32;
    GetExitCodeProcess(process, &mut code);
    CloseHandle(process);
    CloseHandle(info[1] as H);
    if inherit { return Ok((code as i32 as i64, Vec::new(), Vec::new())) }
    Ok((code as i32 as i64, take(o), take(e)))
}
/// Requests go through WinHTTP, which brings TLS and the system's certificates.
pub unsafe fn http(url: &str, post: Option<(&str, &[u8])>) -> Result<(i64, Vec<u8>), String> {
    let no = |what: &str| format!("can't reach {}: {}", url, what);
    let wide_url = utf16(url);
    let mut u: UrlParts = core::mem::zeroed();
    u.size = core::mem::size_of::<UrlParts>() as u32;
    u.scheme_len = 1; u.host_len = 1; u.path_len = 1; u.extra_len = 1;
    if WinHttpCrackUrl(wide_url.as_ptr(), 0, 0, &mut u) == 0 || u.host.is_null() { return Err(no("the address is not valid")) }
    let mut host: Vec<u16> = core::slice::from_raw_parts(u.host, u.host_len as usize).to_vec();
    host.push(0);
    let mut path: Vec<u16> = Vec::new();
    if !u.path.is_null() { path.extend_from_slice(core::slice::from_raw_parts(u.path, u.path_len as usize)) }
    if path.is_empty() { path.push('/' as u16) }
    if !u.extra.is_null() {
        path.extend(core::slice::from_raw_parts(u.extra, u.extra_len as usize).iter().take_while(|c| **c != '#' as u16));
    }
    path.push(0);
    let none = core::ptr::null();
    let session = WinHttpOpen(utf16("rhyst").as_ptr(), 0, none, none, 0);
    if session == 0 { return Err(no("WinHTTP is not available")) }
    WinHttpSetTimeouts(session, 30000, 30000, 30000, 30000);
    let conn = WinHttpConnect(session, host.as_ptr(), u.port, 0);
    let verb = utf16(if post.is_some() { "POST" } else { "GET" });
    let req = if conn == 0 { 0 } else {
        WinHttpOpenRequest(conn, verb.as_ptr(), path.as_ptr(), none, none, core::ptr::null(), if u.kind == 2 { 0x80_0000 } else { 0 })
    };
    let headers = post.map(|p| utf16(&format!("Content-Type: {}", p.0)));
    let body = post.map_or(&b""[..], |p| p.1);
    let ok = req != 0
        && WinHttpSendRequest(req, headers.as_ref().map_or(none, |h| h.as_ptr()), if headers.is_some() { u32::MAX } else { 0 },
                              body.as_ptr(), body.len() as u32, body.len() as u32, 0) != 0
        && WinHttpReceiveResponse(req, core::ptr::null_mut()) != 0;
    let mut result = Err(no("the request failed or timed out"));
    if ok {
        let (mut status, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(req, 0x2000_0013, none, &mut status, &mut len, core::ptr::null_mut());
        let mut data = Vec::new();
        let mut buf = [0u8; 8192];
        let mut n = 0u32;
        result = loop {
            if WinHttpReadData(req, buf.as_mut_ptr(), 8192, &mut n) == 0 { break Err(no("the connection was cut off")) }
            if n == 0 { break Ok((status as i64, data)) }
            data.extend_from_slice(&buf[..n as usize]);
        };
    }
    for h in [req, conn, session] { if h != 0 { WinHttpCloseHandle(h); } }
    result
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
pub unsafe fn entries(p: &str, follow: bool) -> Option<Vec<String>> {
    let a = attributes(p);
    if a == u32::MAX || a & 0x10 == 0 || (!follow && a & 0x400 != 0) { return None }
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

/// The last Windows error, as the Linux error number the runtime's messages are written for.
unsafe fn errno() -> isize {
    match GetLastError() {
        2 | 3 => -2,
        5 => -13,
        80 | 183 => -17,
        19 => -30,
        112 => -28,
        267 => -20,
        _ => -5,
    }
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
            match CreateFileW(wide(a).as_ptr(), access, 7, null, how, 0x80, 0) { -1 => errno(), h => h }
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
        87 => if DeleteFileW(wide(a).as_ptr()) != 0 { 0 } else { errno() },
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

pub unsafe fn stack_base() -> usize {
    let base: usize;
    asm!("mov {}, gs:[8]", out(reg) base); // StackBase, from the thread environment block
    base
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
