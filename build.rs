fn main() {
    println!("cargo:rerun-if-env-changed=API_ID");
    println!("cargo:rerun-if-env-changed=API_HASH");
    compile_resources();
    tdlib_rs::build::build(None);
}

fn compile_resources() {
    // Exact files only: stylesheets and the rest of data/ must not rerun this script.
    println!("cargo:rerun-if-changed=data/ggram.gresource.xml");
    println!("cargo:rerun-if-changed=data/icons/ggram-verified-symbolic.svg");
    println!("cargo:rerun-if-changed=data/icons/ggram-chats-symbolic.svg");
    println!("cargo:rerun-if-changed=data/icons/ggram-menu-symbolic.svg");
    println!("cargo:rerun-if-changed=data/pattern.svg");
    let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let status = std::process::Command::new("glib-compile-resources")
        .args(["--sourcedir=data", "--target"])
        .arg(format!("{out}/ggram.gresource"))
        .arg("data/ggram.gresource.xml")
        .status()
        .expect("glib-compile-resources not found");
    assert!(status.success(), "glib-compile-resources failed");
}
