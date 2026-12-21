use std::{env, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets/logo.rc");
    println!("cargo:rerun-if-changed=assets/logo.ico");

    let target = env::var("TARGET").expect("Cargo sets TARGET");
    if !target.ends_with("-windows-msvc") {
        return;
    }

    let resource =
        PathBuf::from(env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR")).join("logo.res");
    let compiler = find_msvc_tools::find_tool(&target, "rc.exe")
        .expect("Windows SDK resource compiler (rc.exe) is required");
    let status = compiler
        .to_command()
        .arg("/nologo")
        .arg("/fo")
        .arg(&resource)
        .arg("assets/logo.rc")
        .status()
        .expect("could not run the Windows SDK resource compiler");
    assert!(status.success(), "could not compile the app icon resource");
    println!(
        "cargo:rustc-link-arg-bin=wot-battle-analyzer={}",
        resource.display()
    );
}
