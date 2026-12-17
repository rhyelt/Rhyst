// Builds the freestanding runtime that is prepended to every compiled Rhyst program.
use std::process::Command;
fn main() {
    println!("cargo:rerun-if-changed=runtime");
    let out = std::env::var("OUT_DIR").unwrap() + "/rhyst-runtime";
    let mut cmd = Command::new(std::env::var("RUSTC").unwrap());
    cmd.args(["--edition", "2021", "-C", "opt-level=3", "-C", "panic=abort"])
        .args(["-C", "strip=symbols", "-C", "lto=fat", "-C", "codegen-units=1"]);
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        cmd.args(["--target", "x86_64-pc-windows-msvc", "--crate-type", "bin", "-C", "linker=rust-lld"])
            .args(["-C", "link-arg=/entry:start", "-C", "link-arg=/subsystem:console", "-C", "link-arg=/nodefaultlib"]);
    } else {
        cmd.args(["-C", "relocation-model=static"])
            .args(["-C", "link-arg=-nostartfiles", "-C", "link-arg=-nostdlib", "-C", "link-arg=-static"]);
    }
    let ok = cmd.args(["runtime/rt.rs", "-o", &out])
        .status()
        .expect("failed to run rustc");
    assert!(ok.success(), "runtime build failed");
}
