use std::path::Path;
use std::process::Command;

fn main() {
    slint_build::compile("ui/app.slint").expect("UI compile failed");

    // Embed Windows multi-size .ico + VERSIONINFO when windres is available.
    #[cfg(target_os = "windows")]
    if Path::new("assets/ready/framecraft.ico").exists() {
        let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR unset");
        let rc_path = Path::new(&out_dir).join("framecraft.rc");
        let res_path = Path::new(&out_dir).join("framecraft_res.o");
        let ico_abs = std::fs::canonicalize("assets/ready/framecraft.ico")
            .unwrap()
            .to_string_lossy()
            .replace("\\\\?\\", "")
            .replace('\\', "/");
        let rc = format!(
            "1 ICON \"{ico_abs}\"\n\
             1 VERSIONINFO\n\
             FILEVERSION 0,2,0,0\n\
             PRODUCTVERSION 0,2,0,0\n\
             BEGIN\n\
               BLOCK \"StringFileInfo\"\n\
               BEGIN\n\
                 BLOCK \"040904B0\"\n\
                 BEGIN\n\
                   VALUE \"CompanyName\", \"Framecraft\"\n\
                   VALUE \"FileDescription\", \"Offline video contact sheets, screenshots, sample clips, GIFs, and metadata\"\n\
                   VALUE \"FileVersion\", \"0.2.0\"\n\
                   VALUE \"LegalCopyright\", \"GPL-3.0-or-later\"\n\
                   VALUE \"ProductName\", \"Framecraft\"\n\
                   VALUE \"ProductVersion\", \"0.2.0\"\n\
                 END\n\
               END\n\
               BLOCK \"VarFileInfo\"\n\
               BEGIN\n\
                 VALUE \"Translation\", 0x0409, 1200\n\
               END\n\
             END\n"
        );
        if std::fs::write(&rc_path, rc).is_ok() {
            if let Ok(status) = Command::new("windres")
                .arg(&rc_path)
                .arg("-O")
                .arg("coff")
                .arg("-o")
                .arg(&res_path)
                .status()
            {
                if status.success() {
                    println!("cargo:rustc-link-arg-bins={}", res_path.display());
                    println!("cargo:rerun-if-changed=assets/ready/framecraft.ico");
                }
            }
        }
    }
}
