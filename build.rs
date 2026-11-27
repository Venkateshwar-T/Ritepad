fn main() {
    println!("cargo:rerun-if-changed=resources/windows/ritepad.rc");
    println!("cargo:rerun-if-changed=assets/app-icon.ico");
    println!("cargo:rerun-if-changed=build.rs");

    #[cfg(target_os = "windows")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // gpui-pre already embeds the Windows application manifest (RT_MANIFEST ID 1).
        embed_resource::compile("resources/windows/ritepad.rc", embed_resource::NONE)
            .manifest_required()
            .expect("failed to compile Ritepad Windows resources");
    }
}
