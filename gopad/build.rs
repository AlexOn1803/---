//! Додає до Windows-файла іконку, опис і маніфест.
use std::{env, path::Path, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=res");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return; }
    let gnu = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu");
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join(if gnu { "app.o" } else { "app.res" });
    let ok = if gnu {
        ["x86_64-w64-mingw32-windres", "windres"].iter().any(|tool| Command::new(tool)
            .args(["-c", "65001", "-I", "res", "res/app.rc", "-O", "coff", "-o"]).arg(&out)
            .status().is_ok_and(|s| s.success()))
    } else {
        Command::new("rc.exe").args(["/nologo", "/c65001", "/i", "res", "/fo"]).arg(&out).arg("res/app.rc")
            .status().is_ok_and(|s| s.success())
    };
    if ok { println!("cargo:rustc-link-arg-bins={}", out.display()); }
    else { println!("cargo:warning=без іконки: не знайдено windres або rc.exe"); }
}
