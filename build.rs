fn main() {
    println!("cargo:rerun-if-changed=assets/sweep.rc");
    println!("cargo:rerun-if-changed=assets/sweep.ico");
    embed_resource::compile("assets/sweep.rc", embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
