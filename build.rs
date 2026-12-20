fn main() {
    println!("cargo:rerun-if-changed=assets/untab.rc");
    println!("cargo:rerun-if-changed=assets/untab.ico");
    embed_resource::compile("assets/untab.rc", embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
