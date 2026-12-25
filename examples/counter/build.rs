use std::env;
use std::process::Command;

fn main() {
    let out = env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    println!("cargo::rerun-if-changed=app");
    println!("cargo::rerun-if-changed=build.ts");
    println!("cargo::rerun-if-changed=../../packages/adler/src");
    println!("cargo::rerun-if-changed=../../packages/adler/tailwind");
    let status = Command::new("bun")
        .args(["run", "build.ts", &out])
        .status()
        .expect("building the interface needs Bun");
    assert!(status.success(), "the interface failed to build");
    adler_engine::compile(&out, "main");
}
