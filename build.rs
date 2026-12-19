fn main() {
    println!("cargo:rerun-if-env-changed=API_ID");
    println!("cargo:rerun-if-env-changed=API_HASH");
    compile_resources();
    tdlib_rs::build::build(None);
}

fn compile_resources() {
    // Exact files only: stylesheets and the rest of data/ must not rerun this script. Cargo
    // scans the icon folder itself, so every icon in it is covered.
    println!("cargo:rerun-if-changed=data/ggram.gresource.xml");
    // Each icon file: a directory entry only reruns when files are added or removed.
    for entry in std::fs::read_dir("data/icons")
        .expect("data/icons exists")
        .flatten()
    {
        println!("cargo:rerun-if-changed={}", entry.path().display());
    }
    println!("cargo:rerun-if-changed=data/dev.ggram.Ggram.svg");
    println!("cargo:rerun-if-changed=data/pattern.svg");
    println!("cargo:rerun-if-changed=data/pattern-dark.svg");
    let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let status = std::process::Command::new("glib-compile-resources")
        .args(["--sourcedir=data", "--target"])
        .arg(format!("{out}/ggram.gresource"))
        .arg("data/ggram.gresource.xml")
        .status()
        .expect("glib-compile-resources not found");
    assert!(status.success(), "glib-compile-resources failed");
}
