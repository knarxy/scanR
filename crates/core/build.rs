fn main() {
    println!("cargo:rerun-if-changed=csrc/jpeg_shim.c");
    cc::Build::new().file("csrc/jpeg_shim.c").opt_level(2).warnings(true).compile("scanr_jpeg_shim");
    println!("cargo:rustc-link-lib=jpeg");
    println!("cargo:rustc-link-lib=sane");
}
