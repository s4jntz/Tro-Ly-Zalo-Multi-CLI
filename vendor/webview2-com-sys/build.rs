//! Ban sua cho DCB: khong lien ket WebView2Loader nua (nap luc chay, xem src/lib.rs).
//! Chi chep x64/WebView2Loader.dll vao OUT_DIR/x64 de buoc cai dat chep no canh DCB.exe.
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=x64/WebView2Loader.dll");
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("x64");
    fs::create_dir_all(&out).expect("tao OUT_DIR/x64");
    fs::copy(manifest.join("x64").join("WebView2Loader.dll"), out.join("WebView2Loader.dll")).expect("chep WebView2Loader.dll");
    println!("cargo:rustc-link-lib=advapi32");
}
