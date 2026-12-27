//! Вшивает значок. look/icon.o собран из look/play.res программой windres.
fn main() {
    println!("cargo:rerun-if-changed=look/icon.o");
    println!("cargo:rustc-link-arg-bins={}/look/icon.o", std::env::var("CARGO_MANIFEST_DIR").unwrap());
}
