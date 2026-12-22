//! Adds the icon and version information to untab.exe.

use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=assets/untab.ico");
    let root = env::var("CARGO_MANIFEST_DIR").unwrap();
    let icon = Path::new(&root).join("assets/untab.ico").display().to_string().replace('\\', "/");
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let numbers = version.replace('.', ",");
    // No FileDescription: Windows then shows the file's name, so that an app
    // is listed as "Music.exe" and not as "Untab" in Task Manager.
    let resources = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "PhanLom"
      VALUE "ProductName", "Untab"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "OriginalFilename", "untab.exe"
      VALUE "LegalCopyright", "MIT License"
      VALUE "Comments", "https://github.com/PhanLom/Untab"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let file = Path::new(&env::var("OUT_DIR").unwrap()).join("untab.rc");
    fs::write(&file, resources).unwrap();
    embed_resource::compile(&file, embed_resource::NONE).manifest_optional().unwrap();
}
