//! Embeds the application icon (`assets/lumen.ico`) in `lumen.exe`.

fn main() {
    println!("cargo::rerun-if-changed=lumen.rc");
    println!("cargo::rerun-if-changed=../../assets/lumen.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("lumen.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("cannot compile the Windows resources");
    }
}
