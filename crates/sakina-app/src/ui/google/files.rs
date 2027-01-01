use super::*;
use std::{
    fs::{self, File},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[derive(Default)]
pub(super) struct Suggestions {
    workspace: OnceLock<Option<PathBuf>>,
    pub(super) matches: Vec<PathBuf>,
    pub(super) selected: Option<String>,
}

fn home() -> Option<PathBuf> {
    let path = std::env::home_dir()?;
    // The signed Mac app's HOME is its sandbox, even with a file-specific entitlement.
    #[cfg(target_os = "macos")]
    if path.ends_with("Library/Containers/org.sakina.workspace.rune/Data") {
        return path.ancestors().nth(4).map(Path::to_owned);
    }
    Some(path)
}

fn candidate(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.is_file() && (1..=65536).contains(&m.len()))
}

fn workspace() -> Option<PathBuf> {
    let path = home()?.join(".config/gws/client_secret.json");
    candidate(&path).then_some(path)
}

fn scan(folder: &Path, active: &AtomicBool) -> Outcome<Reply> {
    let mut paths = Vec::new();
    let entries =
        fs::read_dir(folder).map_err(|_| "Could not open the folder. Choose a file instead.")?;
    for (n, entry) in entries.enumerate() {
        if !active.load(Ordering::Acquire) {
            return Err("Search cancelled.".into());
        }
        if n >= 10000 {
            return Err("Too many files to list. Choose your Google JSON file directly.".into());
        }
        let path = entry
            .map_err(|_| "Could not list the folder. Choose a file instead.")?
            .path();
        let Some(name) = path.file_name().and_then(|v| v.to_str()) else {
            continue;
        };
        if name.ends_with(".json")
            && (name == "client_secret.json"
                || name.starts_with("client_secret_")
                || name.starts_with("client_secret (")
                || name == "SakinaGoogleClient.json")
            && candidate(&path)
        {
            if paths.len() == 20 {
                return Err("More than 20 matches. Choose your Google JSON file directly.".into());
            }
            paths.push(path);
        }
    }
    paths.sort();
    Ok(Reply::Files(paths))
}

fn folder(s: &mut State, tx: &mut Tx) -> Outcome {
    let page = s.page;
    let options = FileDialogOptions {
        title: "Search this folder for Google sign-in files".into(),
        directory: home().map(|p| p.join("Downloads")),
        ..Default::default()
    };
    tx.open_folder(options, move |s: &mut State, result, tx| {
        if !available(s) || page != s.page || s.google.grant.is_some() || s.google.pending.is_some()
        {
            return;
        }
        match result {
            Ok(None) => (),
            Err(_) => s.google.status = "Could not open the folder picker.".into(),
            Ok(Some(path)) => {
                s.google.files.matches.clear();
                if let Err(e) = run(
                    s,
                    tx,
                    "Looking for Google sign-in files…",
                    Job::FindFiles,
                    move |active| scan(&path, &active),
                ) {
                    s.google.status = e;
                }
            }
        }
    });
    Ok(())
}

pub(super) fn select(s: &mut State, result: Outcome<Client>) {
    // A rejected file must never silently fall back to another client.
    s.google.files.selected = None;
    s.google.client_invalid = result.is_err();
    s.google.show_guide = false;
    s.google.status = result.as_ref().err().cloned().unwrap_or_default();
    s.google.client = result.ok();
}

fn use_file(s: &mut State, path: &Path) -> Outcome {
    if !available(s) || s.google.pending.is_some() || s.google.grant.is_some() {
        return Err("Google setup changed. Open Google again.".into());
    }
    let client = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()
        .filter(|f| f.metadata().is_ok_and(|m| m.is_file()))
        .ok_or_else(|| "Could not read this file. Choose the original Google JSON file.".to_owned())
        .and_then(read_client);
    select(s, client);
    if s.google.client.is_some() {
        s.google.files.selected = Some(
            if s.google.files.workspace.get().and_then(Option::as_deref) == Some(path) {
                "Google Workspace CLI file · Revoking access at Google can also sign out the CLI."
                    .into()
            } else {
                format!(
                    "Selected file · {}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                )
            },
        );
    }
    Ok(())
}

pub(super) fn options(s: &State, t: Theme) -> El {
    let files = &s.google.files;
    let mut c = col().w_full().gap(8.).child(t.small(
        "Choose a Google Desktop sign-in file. Sakina checks it locally before you sign in.",
    ));
    if let Some(path) = files.workspace.get_or_init(workspace)
        && !files.matches.contains(path)
    {
        let path = path.clone();
        c = c.child(t.primary(
            "google-gws",
            "Use Google Workspace CLI file",
            move |s, _| use_file(s, &path),
        ));
    }
    if let Some(folder) = files.matches.first().and_then(|p| p.parent()) {
        c = c.child(
            t.small(format!("Files in {}", folder.display()))
                .wrap_anywhere(),
        );
        for (i, path) in files.matches.iter().enumerate() {
            let label = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let path = path.clone();
            c = c.child(t.button(format!("google-found-{i}"), label, move |s| {
                use_file(s, &path)
            }));
        }
    }
    c.child(
        row()
            .w_full()
            .flex_wrap()
            .gap(8.)
            .child(t.action("google-search-folder", "Search a folder…", folder))
            .child(t.action("google-client", "Choose Google JSON file", choose)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn google_scan_only_lists_matching_regular_files_and_validates_on_selection() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let first = root.join("client_secret_a.json");
        let second = root.join("client_secret_b.json");
        let fixture = br#"{"installed":{"client_id":"fixture.apps.googleusercontent.com"}}"#;
        fs::write(&second, fixture).unwrap();
        fs::write(&first, b"invalid").unwrap();
        fs::write(root.join("tokens.json"), fixture).unwrap();
        fs::write(root.join("client_secret_huge.json"), [0; 65537]).unwrap();
        fs::create_dir(root.join("nested")).unwrap();
        fs::write(root.join("nested/client_secret.json"), fixture).unwrap();
        symlink(&second, root.join("client_secret_link.json")).unwrap();
        let mut s = State::open(root).unwrap();
        s.google.apply(scan(root, &AtomicBool::new(true)));
        assert_eq!(s.google.files.matches, [first.clone(), second.clone()]);
        assert!(s.google.client.is_none());
        use_file(&mut s, &first).unwrap();
        assert!(s.google.client_invalid);
        use_file(&mut s, &second).unwrap();
        assert!(configured(&s) && !s.google.connected() && s.google.pending.is_none());
        fs::remove_file(&first).unwrap();
        symlink(&second, &first).unwrap();
        use_file(&mut s, &first).unwrap();
        assert!(!configured(&s));
        assert!(scan(root, &AtomicBool::new(false)).is_err());
    }

    #[test]
    fn google_workspace_file_only_uses_the_explicitly_selected_fixture() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        let path = dir.path().join("client_secret.json");
        fs::write(
            &path,
            br#"{"installed":{"client_id":"fixture.apps.googleusercontent.com"}}"#,
        )
        .unwrap();
        s.google.files.workspace.set(Some(path.clone())).unwrap();
        s.page = Page::Settings;
        s.settings = Settings::Google;
        let mut rt =
            rune::Runtime::new(s, crate::ui::view, (1120., 820.), rune::Env::new(true, 1.));
        rt.frame(0.);
        let (x, y) = rt.find("google-gws").unwrap();
        assert!(rt.state.google.client.is_none());
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
        assert!(rt.find("google-sign-in").is_some());
        assert!(rt.take_url_requests().is_empty());
        assert!(!rt.state.google.connected());
    }
}
