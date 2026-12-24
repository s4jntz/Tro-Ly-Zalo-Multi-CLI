//! T137V5: nhung icon DCB nhieu co (16..256) + thong tin phien ban vao DCB.exe va agentbot.exe.
//! Truoc: exe 0 icon -> nut taskbar / Explorer hien icon mac dinh cua Windows luc cua so vua tao.
//! Dung windres (mingw, toolchain gnu) hoac bien WINDRES. Khong co windres: canh bao, van build (exe khong icon).
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/dcb.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let ico = dir.join("assets").join("dcb.ico");
    if !ico.is_file() {
        println!("cargo:warning=thieu assets/dcb.ico: exe se khong co icon");
        return;
    }
    let ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let mut n: Vec<u16> = ver.split('.').map(|x| x.parse().unwrap_or(0)).collect();
    n.resize(4, 0);
    let ico_s = ico.to_string_lossy().replace('\\', "/");
    let rc = format!(
        r#"1 ICON "{ico_s}"
1 VERSIONINFO
FILEVERSION {a},{b},{c},{d}
PRODUCTVERSION {a},{b},{c},{d}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "DCB"
      VALUE "FileDescription", "DCB"
      VALUE "FileVersion", "{ver}"
      VALUE "ProductName", "DCB"
      VALUE "ProductVersion", "{ver}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        a = n[0], b = n[1], c = n[2], d = n[3]
    );
    let rc_p = out.join("dcb.rc");
    std::fs::write(&rc_p, rc).unwrap();
    let obj = out.join("dcb_res.o");
    let windres = std::env::var("WINDRES").unwrap_or_else(|_| "windres".into());
    let ok = Command::new(&windres).args(["-O", "coff", "-i"]).arg(&rc_p).arg("-o").arg(&obj).status().map(|s| s.success()).unwrap_or(false);
    if ok {
        println!("cargo:rustc-link-arg-bins={}", obj.display());
    } else {
        println!("cargo:warning=khong chay duoc {windres}: exe se khong co icon nhung");
    }
}
