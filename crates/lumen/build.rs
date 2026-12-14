//! Embeds the application icon (`assets/lumen.ico`) in `lumen.exe`, and
//! restricts where its DLLs are loaded from.

fn main() {
    println!("cargo::rerun-if-changed=lumen.rc");
    println!("cargo::rerun-if-changed=../../assets/lumen.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("lumen.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("cannot compile the Windows resources");
        // The DLLs lumen.exe imports (dxgi, dwmapi, version, …) are looked
        // for in System32 only (LOAD_LIBRARY_SEARCH_SYSTEM32), never next
        // to the executable: run elevated from Downloads, a DLL placed
        // there would otherwise run as administrator.
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo::rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
        }
    }
}
