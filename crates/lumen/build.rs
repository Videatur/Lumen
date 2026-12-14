//! Embeds the application icon (`assets/lumen.ico`) and the version
//! information (shown in the file's Properties → Details) in `lumen.exe`,
//! and restricts where its DLLs are loaded from.

use std::path::{Path, PathBuf};

fn main() {
    println!("cargo::rerun-if-changed=lumen.rc");
    println!("cargo::rerun-if-changed=../../assets/lumen.ico");
    // The version comes from the workspace manifest.
    println!("cargo::rerun-if-changed=../../Cargo.toml");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let rc = write_resources().expect("cannot write the Windows resources");
        embed_resource::compile(&rc, embed_resource::NONE)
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

/// Writes `lumen.rc` plus a VERSIONINFO block built from the package
/// version to `OUT_DIR`, so the version is never written by hand twice.
fn write_resources() -> std::io::Result<PathBuf> {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default()).join("lumen.rc");
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let numeric = numeric_version(&version);
    let description = std::env::var("CARGO_PKG_DESCRIPTION").unwrap_or_default();

    // The icon path is resolved here because the generated file lives in
    // OUT_DIR; rc.exe accepts forward slashes, which need no escaping.
    let icon = rc_path(&manifest_dir.join("../../assets/lumen.ico"));
    let base = std::fs::read_to_string(manifest_dir.join("lumen.rc"))?
        .replace("\"../../assets/lumen.ico\"", &format!("\"{icon}\""));

    let rc = format!(
        r#"{base}
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Videatur"
      VALUE "FileDescription", "Lumen"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "lumen"
      VALUE "LegalCopyright", "Copyright (c) Videatur. MIT OR Apache-2.0"
      VALUE "OriginalFilename", "lumen.exe"
      VALUE "ProductName", "Lumen"
      VALUE "ProductVersion", "{version}"
      VALUE "Comments", "{comments}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        comments = description.replace('"', "\"\""),
    );
    // Rewritten only when it changes, so it does not trigger rebuilds.
    if std::fs::read_to_string(&out).ok().as_deref() != Some(rc.as_str()) {
        std::fs::write(&out, rc)?;
    }
    Ok(out)
}

/// `0.3.2` → `0,3,2,0`; pre-release or build suffixes are dropped.
fn numeric_version(version: &str) -> String {
    let core = version.split(['-', '+']).next().unwrap_or_default();
    let mut parts: Vec<u16> = core.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    parts.resize(4, 0);
    parts
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn rc_path(path: &Path) -> String {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let text = path.to_string_lossy().replace('\\', "/");
    // canonicalize gives a verbatim `//?/C:/…` path, which rc.exe rejects.
    text.strip_prefix("//?/").unwrap_or(&text).to_owned()
}
