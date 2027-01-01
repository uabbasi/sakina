use std::{env, path::PathBuf, process::Command};

fn output(args: &[&str]) -> String {
    let result = Command::new("xcrun")
        .args(args)
        .output()
        .expect("xcrun is required for Apple targets");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap().trim().to_owned()
}

fn main() {
    println!("cargo:rerun-if-changed=src/Bridge.swift");
    println!("cargo:rerun-if-changed=src/People.swift");
    println!("cargo:rerun-if-changed=src/Sent.swift");
    println!("cargo:rerun-if-changed=src/Notes.swift");
    println!("cargo:rerun-if-changed=src/Vault.swift");
    println!("cargo:rerun-if-changed=src/Contacts.swift");
    println!("cargo:rerun-if-changed=src/Bookmarks.swift");
    println!("cargo:rerun-if-changed=src/Voice.swift");
    println!("cargo:rerun-if-changed=src/Timer.swift");
    println!("cargo:rerun-if-changed=../../Widgets/TimerState.swift");
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        _ => return,
    };
    let (sdk, host) = match env::var("CARGO_CFG_TARGET_OS").unwrap().as_str() {
        "macos" => ("macosx", "macosx14.0"),
        "ios" if env::var("TARGET").unwrap().ends_with("-sim") || arch == "x86_64" => {
            ("iphonesimulator", "ios17.0-simulator")
        }
        "ios" => ("iphoneos", "ios17.0"),
        _ => return,
    };
    let root = output(&["--sdk", sdk, "--show-sdk-path"]);
    let tool = PathBuf::from(output(&["--find", "swiftc"]));
    let lib = tool
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("lib/swift")
        .join(sdk);
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let status = Command::new(tool)
        .args([
            "-swift-version",
            "5",
            "-parse-as-library",
            "-static",
            "-emit-library",
            "-O",
            "-sdk",
            &root,
            "-target",
            &format!("{arch}-apple-{host}"),
            "-module-name",
            "SakinaApple",
            "src/Bridge.swift",
            "src/People.swift",
            "src/Sent.swift",
            "src/Notes.swift",
            "src/Vault.swift",
            "src/Contacts.swift",
            "src/Bookmarks.swift",
            "src/Timer.swift",
            "src/Voice.swift",
            "../../Widgets/TimerState.swift",
            "-o",
        ])
        .arg(dir.join("libSakinaApple.a"))
        .status()
        .expect("Could not compile the EventKit bridge");
    assert!(status.success(), "Apple bridge compilation failed.");
    println!("cargo:rustc-link-search=native={}", dir.display());
    println!("cargo:rustc-link-search=native={}", lib.display());
    println!("cargo:rustc-link-search=native={root}/usr/lib/swift");
    println!("cargo:rustc-link-lib=static=SakinaApple");
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    println!("cargo:rustc-link-lib=framework=Foundation");
    println!("cargo:rustc-link-lib=framework=EventKit");
    println!("cargo:rustc-link-lib=framework=Contacts");
    if sdk == "macosx" {
        println!("cargo:rustc-link-lib=framework=Carbon");
        println!("cargo:rustc-link-lib=framework=Speech");
        println!("cargo:rustc-link-lib=framework=AVFoundation");
    }
}
