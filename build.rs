//! Вшивает иконку. assets/icon.o собран из orbit.rc программой windres.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.o");
    println!("cargo:rustc-link-arg-bins={}/assets/icon.o", std::env::var("CARGO_MANIFEST_DIR").unwrap());
}
