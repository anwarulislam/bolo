fn main() {
    println!("cargo:rerun-if-changed=packaging/windows/icon.rc");
    println!("cargo:rerun-if-changed=packaging/windows/bolo.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile_for(
            "packaging/windows/icon.rc",
            ["Bolo"],
            embed_resource::ParamsIncludeDirs(["packaging/windows"]),
        )
        .manifest_required()
        .expect("embed the Bolo executable icon");
    }
}
