fn main() {
    println!("cargo:rerun-if-env-changed=API_ID");
    println!("cargo:rerun-if-env-changed=API_HASH");
    tdlib_rs::build::build(None);
}
