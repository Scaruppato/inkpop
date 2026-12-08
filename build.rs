// Compiles res/inkpop.rc (app icon + manifest) with rc.exe from the Windows SDK and links it.
use std::path::PathBuf;
use std::process::Command;

fn find_rc() -> Option<PathBuf> {
    let base = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut vers: Vec<PathBuf> = std::fs::read_dir(&base).ok()?.filter_map(|e| e.ok()).map(|e| e.path())
        .filter(|p| p.join("x64").join("rc.exe").exists()).collect();
    vers.sort();
    vers.pop().map(|p| p.join("x64").join("rc.exe"))
}

/// res/inkpop.rc plus version information taken from Cargo.toml, so the exe's
/// properties (right click > Properties > Details) always show the right version
fn write_rc(out_dir: &std::path::Path) -> PathBuf {
    let v = std::env::var("CARGO_PKG_VERSION").unwrap();
    let n: Vec<&str> = v.split('.').collect();
    let (a, b, c) = (n[0], n.get(1).unwrap_or(&"0"), n.get(2).unwrap_or(&"0"));
    let res = std::env::current_dir().unwrap().join("res");
    // .rc strings treat a backslash as an escape: double them
    let esc = |p: PathBuf| p.display().to_string().replace('\\', "\\\\");
    let rc = format!(r#"1 ICON "{icon}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {a},{b},{c},0
PRODUCTVERSION {a},{b},{c},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "InkPop"
      VALUE "ProductName", "InkPop"
      VALUE "FileVersion", "{v}"
      VALUE "ProductVersion", "{v}"
      VALUE "OriginalFilename", "InkPop.exe"
      VALUE "InternalName", "InkPop"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#, icon = esc(res.join("InkPop.ico")), manifest = esc(res.join("InkPop.manifest")));
    let path = out_dir.join("inkpop.rc");
    std::fs::write(&path, rc).unwrap();
    path
}

fn main() {
    println!("cargo:rerun-if-changed=res/inkpop.rc");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=res/InkPop.ico");
    println!("cargo:rerun-if-changed=res/InkPop.manifest");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let out = out_dir.join("inkpop.res");
    let rc_file = write_rc(&out_dir);
    match find_rc() {
        Some(rc) => {
            let ok = Command::new(rc).args(["/nologo", "/fo"]).arg(&out).arg(&rc_file).status()
                .map(|s| s.success()).unwrap_or(false);
            if ok { println!("cargo:rustc-link-arg-bins={}", out.display()); }
            else { println!("cargo:warning=rc.exe failed: building without icon/manifest"); }
        }
        None => println!("cargo:warning=rc.exe not found: building without icon/manifest"),
    }
}
