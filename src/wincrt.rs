//! The few symbols a C runtime would normally supply, so that the Windows build links with
//! nothing but rustc and rust-lld.
use std::arch::{asm, global_asm};

global_asm!(
    ".section .tls,\"dw\"", ".globl _tls_start", "_tls_start:", ".quad 0",
    ".section .tls$ZZZ,\"dw\"", ".globl _tls_end", "_tls_end:", ".quad 0",
    ".section .CRT$XLA,\"dr\"", ".globl __xl_a", "__xl_a:", ".quad 0",
    ".section .CRT$XLZ,\"dr\"", ".globl __xl_z", "__xl_z:", ".quad 0",
    ".section .data,\"dw\"", ".globl _tls_index", "_tls_index:", ".long 0",
    ".globl _fltused", "_fltused:", ".long 0",
    ".section .rdata$T,\"dr\"", ".p2align 3", ".globl _tls_used", "_tls_used:",
    ".quad _tls_start", ".quad _tls_end", ".quad _tls_index", ".quad __xl_a + 8", ".long 0", ".long 0",
    ".text",
    ".globl __chkstk", "__chkstk:",
    "push rcx", "push rax", "lea rcx, [rsp + 24]",
    "cmp rax, 0x1000", "jb 3f",
    "2:", "sub rcx, 0x1000", "test [rcx], rcx", "sub rax, 0x1000", "cmp rax, 0x1000", "ja 2b",
    "3:", "sub rcx, rax", "test [rcx], rcx", "pop rax", "pop rcx", "ret",
);

#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    #[link_name = "ExitProcess"]
    fn exit_process(code: u32) -> !;
}
extern "C" {
    fn main(argc: i32, argv: *const *const u8) -> i32;
}
#[no_mangle]
pub unsafe extern "system" fn rhyst_start() -> ! {
    exit_process(main(0, std::ptr::null()) as u32)
}
#[no_mangle]
pub extern "C" fn __CxxFrameHandler3() {}
#[no_mangle]
pub unsafe extern "C" fn memcpy(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    asm!("rep movsb", inout("rdi") d => _, inout("rsi") s => _, inout("rcx") n => _);
    d
}
#[no_mangle]
pub unsafe extern "C" fn memmove(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    if (d as usize) <= s as usize {
        return memcpy(d, s, n);
    }
    let mut i = n;
    while i > 0 {
        i -= 1;
        std::ptr::write_volatile(d.add(i), *s.add(i));
    }
    d
}
#[no_mangle]
pub unsafe extern "C" fn memset(d: *mut u8, c: i32, n: usize) -> *mut u8 {
    asm!("rep stosb", inout("rdi") d => _, inout("rcx") n => _, in("al") c as u8);
    d
}
#[no_mangle]
pub unsafe extern "C" fn memcmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    for i in 0..n {
        let (x, y) = (std::ptr::read_volatile(a.add(i)), std::ptr::read_volatile(b.add(i)));
        if x != y {
            return x as i32 - y as i32;
        }
    }
    0
}
#[no_mangle]
pub unsafe extern "C" fn strlen(a: *const u8) -> usize {
    let mut n = 0;
    while std::ptr::read_volatile(a.add(n)) != 0 {
        n += 1;
    }
    n
}
#[no_mangle]
pub unsafe extern "C" fn wcslen(p: *const u16) -> usize {
    let mut n = 0;
    while std::ptr::read_volatile(p.add(n)) != 0 {
        n += 1;
    }
    n
}

// Imports the standard library expects to find in SDK import libraries.
#[link(name = "api-ms-win-core-synch-l1-2-0", kind = "raw-dylib")]
extern "system" {
    fn WaitOnAddress();
    fn WakeByAddressAll();
    fn WakeByAddressSingle();
}
#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn AddVectoredExceptionHandler();
    fn CancelIo();
    fn CloseHandle();
    fn CompareStringOrdinal();
    fn CopyFileExW();
    fn CreateDirectoryW();
    fn CreateEventW();
    fn CreateFileW();
    fn CreateHardLinkW();
    fn CreateMutexA();
    fn CreatePipe();
    fn CreateProcessW();
    fn CreateSymbolicLinkW();
    fn CreateThread();
    fn CreateWaitableTimerExW();
    fn DeleteFileW();
    fn DeleteProcThreadAttributeList();
    fn DeviceIoControl();
    fn DuplicateHandle();
    fn FindClose();
    fn FindFirstFileExW();
    fn FindNextFileW();
    fn FlsAlloc();
    fn FlsFree();
    fn FlsSetValue();
    fn FlushFileBuffers();
    fn FormatMessageW();
    fn FreeEnvironmentStringsW();
    fn GetCommandLineW();
    fn GetConsoleMode();
    fn GetConsoleOutputCP();
    fn GetCurrentDirectoryW();
    fn GetCurrentProcess();
    fn GetCurrentProcessId();
    fn GetCurrentThread();
    fn GetCurrentThreadId();
    fn GetEnvironmentStringsW();
    fn GetEnvironmentVariableW();
    fn GetExitCodeProcess();
    fn GetFileAttributesW();
    fn GetFileInformationByHandle();
    fn GetFileInformationByHandleEx();
    fn GetFileSizeEx();
    fn GetFileType();
    fn GetFinalPathNameByHandleW();
    fn GetFullPathNameW();
    fn GetHostNameW();
    fn GetLastError();
    fn GetLogicalDrives();
    fn GetModuleFileNameW();
    fn GetModuleHandleA();
    fn GetModuleHandleExW();
    fn GetModuleHandleW();
    fn GetOverlappedResult();
    fn GetProcAddress();
    fn GetProcessHeap();
    fn GetProcessId();
    fn GetStdHandle();
    fn GetSystemDirectoryW();
    fn GetSystemInfo();
    fn GetSystemTimePreciseAsFileTime();
    fn GetTempPathW();
    fn GetWindowsDirectoryW();
    fn HeapAlloc();
    fn HeapFree();
    fn HeapReAlloc();
    fn InitializeProcThreadAttributeList();
    fn IsThreadAFiber();
    fn LoadLibraryA();
    fn LockFileEx();
    fn MoveFileExW();
    fn MultiByteToWideChar();
    fn QueryDosDeviceW();
    fn QueryPerformanceCounter();
    fn QueryPerformanceFrequency();
    fn ReadConsoleW();
    fn ReadFile();
    fn ReadFileEx();
    fn ReleaseMutex();
    fn RemoveDirectoryW();
    fn SetCurrentDirectoryW();
    fn SetEnvironmentVariableW();
    fn SetFileAttributesW();
    fn SetFileInformationByHandle();
    fn SetFilePointerEx();
    fn SetFileTime();
    fn SetHandleInformation();
    fn SetLastError();
    fn SetStdHandle();
    fn SetThreadStackGuarantee();
    fn SetWaitableTimer();
    fn Sleep();
    fn SleepEx();
    fn SwitchToThread();
    fn TerminateProcess();
    fn UnlockFile();
    fn UpdateProcThreadAttribute();
    fn WaitForMultipleObjects();
    fn WaitForSingleObject();
    fn WaitForSingleObjectEx();
    fn WideCharToMultiByte();
    fn WriteConsoleW();
    fn WriteFileEx();
    fn lstrlenW();
}
#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtCreateFile();
    fn NtCreateNamedPipeFile();
    fn NtOpenFile();
    fn NtReadFile();
    fn NtSetInformationFile();
    fn NtWriteFile();
    fn RtlCaptureContext();
    fn RtlLookupFunctionEntry();
    fn RtlNtStatusToDosError();
    fn RtlVirtualUnwind();
}
#[link(name = "userenv", kind = "raw-dylib")]
extern "system" {
    fn GetUserProfileDirectoryW();
}
#[link(name = "ws2_32", kind = "raw-dylib")]
extern "system" {
    fn WSADuplicateSocketW();
    fn WSAGetLastError();
    fn WSARecv();
    fn WSASend();
    fn WSASocketW();
    fn WSAStartup();
    fn accept();
    fn bind();
    fn closesocket();
    fn connect();
    fn freeaddrinfo();
    fn getaddrinfo();
    fn getpeername();
    fn getsockname();
    fn getsockopt();
    fn ioctlsocket();
    fn listen();
    fn recv();
    fn recvfrom();
    fn select();
    fn send();
    fn sendto();
    fn setsockopt();
    fn shutdown();
}
#[used]
static IMPORTS: [unsafe extern "system" fn(); 142] = [
    WaitOnAddress,
    WakeByAddressAll,
    WakeByAddressSingle,
    AddVectoredExceptionHandler,
    CancelIo,
    CloseHandle,
    CompareStringOrdinal,
    CopyFileExW,
    CreateDirectoryW,
    CreateEventW,
    CreateFileW,
    CreateHardLinkW,
    CreateMutexA,
    CreatePipe,
    CreateProcessW,
    CreateSymbolicLinkW,
    CreateThread,
    CreateWaitableTimerExW,
    DeleteFileW,
    DeleteProcThreadAttributeList,
    DeviceIoControl,
    DuplicateHandle,
    FindClose,
    FindFirstFileExW,
    FindNextFileW,
    FlsAlloc,
    FlsFree,
    FlsSetValue,
    FlushFileBuffers,
    FormatMessageW,
    FreeEnvironmentStringsW,
    GetCommandLineW,
    GetConsoleMode,
    GetConsoleOutputCP,
    GetCurrentDirectoryW,
    GetCurrentProcess,
    GetCurrentProcessId,
    GetCurrentThread,
    GetCurrentThreadId,
    GetEnvironmentStringsW,
    GetEnvironmentVariableW,
    GetExitCodeProcess,
    GetFileAttributesW,
    GetFileInformationByHandle,
    GetFileInformationByHandleEx,
    GetFileSizeEx,
    GetFileType,
    GetFinalPathNameByHandleW,
    GetFullPathNameW,
    GetHostNameW,
    GetLastError,
    GetLogicalDrives,
    GetModuleFileNameW,
    GetModuleHandleA,
    GetModuleHandleExW,
    GetModuleHandleW,
    GetOverlappedResult,
    GetProcAddress,
    GetProcessHeap,
    GetProcessId,
    GetStdHandle,
    GetSystemDirectoryW,
    GetSystemInfo,
    GetSystemTimePreciseAsFileTime,
    GetTempPathW,
    GetWindowsDirectoryW,
    HeapAlloc,
    HeapFree,
    HeapReAlloc,
    InitializeProcThreadAttributeList,
    IsThreadAFiber,
    LoadLibraryA,
    LockFileEx,
    MoveFileExW,
    MultiByteToWideChar,
    QueryDosDeviceW,
    QueryPerformanceCounter,
    QueryPerformanceFrequency,
    ReadConsoleW,
    ReadFile,
    ReadFileEx,
    ReleaseMutex,
    RemoveDirectoryW,
    SetCurrentDirectoryW,
    SetEnvironmentVariableW,
    SetFileAttributesW,
    SetFileInformationByHandle,
    SetFilePointerEx,
    SetFileTime,
    SetHandleInformation,
    SetLastError,
    SetStdHandle,
    SetThreadStackGuarantee,
    SetWaitableTimer,
    Sleep,
    SleepEx,
    SwitchToThread,
    TerminateProcess,
    UnlockFile,
    UpdateProcThreadAttribute,
    WaitForMultipleObjects,
    WaitForSingleObject,
    WaitForSingleObjectEx,
    WideCharToMultiByte,
    WriteConsoleW,
    WriteFileEx,
    lstrlenW,
    NtCreateFile,
    NtCreateNamedPipeFile,
    NtOpenFile,
    NtReadFile,
    NtSetInformationFile,
    NtWriteFile,
    RtlCaptureContext,
    RtlLookupFunctionEntry,
    RtlNtStatusToDosError,
    RtlVirtualUnwind,
    GetUserProfileDirectoryW,
    WSADuplicateSocketW,
    WSAGetLastError,
    WSARecv,
    WSASend,
    WSASocketW,
    WSAStartup,
    accept,
    bind,
    closesocket,
    connect,
    freeaddrinfo,
    getaddrinfo,
    getpeername,
    getsockname,
    getsockopt,
    ioctlsocket,
    listen,
    recv,
    recvfrom,
    select,
    send,
    sendto,
    setsockopt,
    shutdown,
];
// Referenced by std's panic and thread-exit paths. Panics abort, and the process exits right after main.
#[no_mangle]
pub extern "C" fn atexit(_: usize) -> i32 {
    0
}
global_asm!(".section .rdata$V,\"dr\"", ".globl \"??_7type_info@@6B@\"", "\"??_7type_info@@6B@\":", ".quad 0", ".text");
