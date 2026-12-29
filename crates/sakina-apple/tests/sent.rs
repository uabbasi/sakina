//! No Mail account, application launch or Automation permission needed.
#[test]
fn sent_program_is_fixed_and_projects_only_direct_recipients() {
    let source = include_str!("../src/Sent.swift");
    let script = source
        .split_once("private let sentScript = \"\"\"")
        .unwrap()
        .1
        .split_once("\"\"\"")
        .unwrap()
        .0
        .to_lowercase();
    for term in [
        "with timeout of 3 seconds",
        "sent mailbox",
        "checkedsize > 40",
        "directcount <= 5",
        "address of every to recipient",
        "name of every to recipient",
        "date sent",
        "extract address from sender",
    ] {
        assert!(script.contains(term), "{term}");
    }
    for term in [
        "subject",
        "content",
        "source of",
        "header",
        "attachment",
        "cc recipient",
        "make new",
        "send ",
        "delete ",
        "move ",
        "open ",
        "activate",
        "do shell script",
        "run script",
        "\\(",
    ] {
        assert!(!script.contains(term), "{term}");
    }
    let packaging = include_str!("../../../scripts/rune-mac.sh");
    for term in [
        "NSAppleEventsUsageDescription",
        "com.apple.security.automation.apple-events bool true",
        "com.apple.security.temporary-exception.apple-events:0 string com.apple.mail",
    ] {
        assert!(packaging.contains(term));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn compile_mail_and_notes_scripts_and_exercise_account_free_handlers() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    let mut swift = Command::new("xcrun")
        .args([
            "swift",
            "-swift-version",
            "5",
            "-target",
            &format!("{arch}-apple-macosx14.0"),
            "-",
        ])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let source = concat!(
        include_str!("../src/Sent.swift"),
        "\n",
        include_str!("sent.swift"),
        "\n",
        include_str!("../src/Notes.swift"),
        "\n",
        include_str!("notes.swift")
    );
    swift
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    assert!(swift.wait().unwrap().success());
}
