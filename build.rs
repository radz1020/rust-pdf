use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/rust-pdf.rc");
    println!("cargo:rerun-if-changed=assets/rust-pdf.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let obj_path = out_dir.join("rust-pdf.res.o");

    let status = Command::new("windres")
        .args([
            "-I",
            "assets",
            "assets/rust-pdf.rc",
            "-O",
            "coff",
            "-o",
            obj_path.to_str().unwrap(),
        ])
        .status();

    if let Ok(s) = status {
        if s.success() && obj_path.exists() {
            println!("cargo:rustc-link-arg={}", obj_path.display());
        }
    }
}
