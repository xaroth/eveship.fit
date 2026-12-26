fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    // The target, as `cfg` here is the host's.
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        println!("cargo::rerun-if-changed=icon/icon.rc");
        println!("cargo::rerun-if-changed=icon/icon.ico");
        embed_resource::compile("icon/icon.rc", embed_resource::ParamsIncludeDirs(["icon"]))
            .manifest_required()
            .unwrap();
    }
}
