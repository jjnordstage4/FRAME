use std::env;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.join("..").join("..");
    let include_dir = workspace_root.join("native").join("cpp").join("include");
    let header = include_dir.join("frame_native.h");
    let source = workspace_root
        .join("native")
        .join("cpp")
        .join("src")
        .join("frame_native.cpp");

    println!("cargo:rerun-if-changed={}", header.display());
    println!("cargo:rerun-if-changed={}", source.display());

    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .include(&include_dir)
        .file(&source)
        .warnings(true)
        .extra_warnings(true)
        .compile("frame_native");
}
