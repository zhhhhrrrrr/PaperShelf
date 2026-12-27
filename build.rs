use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/app.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let rc_src = manifest_dir.join("assets").join("app.rc");
    let ico_src = manifest_dir.join("assets").join("app.ico");
    if !rc_src.is_file() || !ico_src.is_file() {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let res_out = out_dir.join("app.res");

    let rc_exe = find_rc_exe().expect("rc.exe not found in PATH or Windows Kits");
    let status = Command::new(&rc_exe)
        .current_dir(&manifest_dir)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_out)
        .arg("assets\\app.rc")
        .status()
        .expect("failed to execute rc.exe");
    assert!(status.success(), "rc.exe failed with status: {status}");

    println!(
        "cargo:rustc-link-arg-bin=papershelf-native={}",
        res_out.display()
    );
}

fn find_rc_exe() -> Option<PathBuf> {
    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            let candidate = dir.join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let fallbacks = [
        r"D:\Windows Kits\10\bin\10.0.26100.0\x64\rc.exe",
        r"D:\Windows Kits\10\bin\x64\rc.exe",
        r"C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\rc.exe",
    ];
    for f in fallbacks {
        let p = PathBuf::from(f);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}
