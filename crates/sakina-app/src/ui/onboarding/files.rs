//! One file, explicitly picked. Mail contributes headers only. Never follow
//! remote links or load attachments, and never write until the user confirms.
use super::*;
use mailparse::MailHeaderMap;
use std::io::{BufRead, BufReader, Read};

pub(in crate::ui) struct Import {
    pub(in crate::ui) title: String,
    pub(in crate::ui) body: String,
}

fn read_mail(reader: impl Read) -> Outcome<Import> {
    const LIMIT: u64 = 64 * 1024;
    let mut input = BufReader::new(reader.take(LIMIT));
    let mut bytes = Vec::new();
    loop {
        let pos = bytes.len();
        if input.read_until(b'\n', &mut bytes).map_err(message)? == 0 {
            return Err(
                "Choose an original .eml message with complete headers under 64 KB.".into(),
            );
        }
        if matches!(&bytes[pos..], b"\n" | b"\r\n") {
            break;
        }
    }
    let (headers, _) =
        mailparse::parse_headers(&bytes).map_err(|_| "Couldn’t read this message.")?;
    let mut body = String::new();
    for field in ["From", "Subject", "Date"] {
        let values = headers.get_all_values(field);
        if values.len() > 1 {
            return Err("This message has ambiguous headers.".into());
        }
        if let Some(value) = values.first() {
            // Keep untrusted metadata in a plain indented block, never active Markdown.
            let line = value.split_whitespace().collect::<Vec<_>>().join(" ");
            if line.chars().any(char::is_control) {
                return Err("Unsupported mail header.".into());
            }
            body.push_str(&format!("    {field}: {line}\n"));
        }
    }
    if body.is_empty() {
        return Err("This message has no sender, subject or date.".into());
    }
    Ok(Import {
        title: "Mail summary".into(),
        body,
    })
}

pub(in crate::ui) fn read_note(filename: &str, reader: impl Read) -> Outcome<Import> {
    const LIMIT: u64 = 256 * 1024;
    let mut body = String::new();
    reader
        .take(LIMIT + 1)
        .read_to_string(&mut body)
        .map_err(|_| "Choose a UTF-8 Markdown or text file.")?;
    if body.trim().is_empty() || body.len() > LIMIT as usize || body.contains('\0') {
        return Err("Choose a non-empty text note under 256 KB.".into());
    }
    Ok(Import {
        title: filename
            .rsplit_once('.')
            .map(|(title, _)| title)
            .unwrap_or("Imported note")
            .to_owned(),
        body,
    })
}

fn choose(s: &mut State, tx: &mut Tx) -> Outcome {
    let ticket = uuid::Uuid::new_v4();
    s.onboarding.selection = Some(ticket);
    tx.pick_file(
        FileDialogOptions::default(),
        move |s: &mut State, result, _| {
            if s.onboarding.selection != Some(ticket)
                || s.page != Page::Welcome
                || !s.enabled(Page::Notes)
                || s.demo
                || s.scripted
                || s.blocked
            {
                return;
            }
            s.onboarding.selection = None;
            let run = || -> Outcome {
                let Some(file) = result.map_err(message)? else {
                    return Ok(());
                };
                let filename = file.name();
                let extension = filename
                    .rsplit_once('.')
                    .map(|(_, ext)| ext.to_ascii_lowercase())
                    .unwrap_or_default();
                let import = match extension.as_str() {
                    "eml" => read_mail(file.reader().map_err(message)?)?,
                    "md" | "txt" => read_note(filename, file.reader().map_err(message)?)?,
                    _ => return Err("Choose a .md, .txt or .eml file.".into()),
                };
                s.input = TextEdit::new(import.title.clone());
                s.onboarding.import = Some(import);
                Ok(())
            };
            if let Err(err) = run() {
                s.notice = err
            }
        },
    );
    Ok(())
}

fn confirm(s: &mut State) -> Outcome {
    if !s.enabled(Page::Notes) || s.demo || s.scripted || s.blocked || s.page != Page::Welcome {
        return Err("Reopen Notes to review this import.".into());
    }
    let import = s.onboarding.import.as_ref().ok_or("Choose a file first.")?;
    let title = s.input.text.trim().to_owned();
    if title.is_empty() {
        return Err("Name the note first.".into());
    }
    // Properties work only at the top of a file, and a file that opens with
    // its own heading needs no second one.
    let source = if import.body.starts_with("---") || import.body.starts_with("# ") {
        import.body.clone()
    } else {
        format!("# {title}\n\n{}\n", import.body)
    };
    s.create_document(&title, source)?;
    s.navigate(Page::Welcome);
    s.notice = "Copy saved in Notes.".into();
    Ok(())
}

pub(super) fn page(s: &State, t: Theme) -> El {
    if let Some(import) = &s.onboarding.import {
        return t.card().child(t.heading("Review your copy"))
            .child(t.small(format!("This will create a searchable Markdown note in {}. Existing files stay unchanged.",s.vault().display())).wrap_anywhere())
            .child(t.input(s,"Note title"))
            .child(col().w_full().max_h(280.).scroll(ScrollSpec::default())
                .child(t.body(&import.body).wrap_anywhere().selectable(true)))
            .child(t.button("welcome-copy","Save a copy to Notes",confirm))
            .child(t.button("welcome-discard","Cancel",|s|{s.onboarding.leave();s.input=TextEdit::default();Ok(())}));
    }
    col().w_full().gap(12.)
        .child(t.card().child(t.heading("Notes and mail"))
            .child(t.small("Choose a Markdown or text export from Apple Notes or Google Docs, or a message file from Mail or Gmail. For email, only sender, subject and date are included."))
            .child(t.action("welcome-file","Preview a file",choose)))
        .child(notes_folder(s,t))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mail_selects_only_explicit_headers_and_rejects_ambiguous_input() {
        let m=read_mail(&b"From: Example <test@example.org>\r\nSubject: =?UTF-8?Q?Science_night?=\r\nDate: Tue\r\nBcc: private\r\n\r\nSECRET BODY"[..]).unwrap();
        assert!(m.body.contains("Science night"));
        assert!(!m.body.contains("SECRET") && !m.body.contains("private"));
        assert!(read_mail(&b"From: A\nFrom: B\n\n"[..]).is_err());
        assert!(read_mail(&b"Subject: incomplete"[..]).is_err());
        assert!(read_mail(vec![b'a'; 65537].as_slice()).is_err());
    }
    #[test]
    fn note_copy_requires_consent_and_never_survives_navigation() {
        let app = tempfile::tempdir().unwrap();
        let mut s = State::open(app.path()).unwrap();
        first_run(&mut s);
        go(&mut s, Step::Notes).unwrap();
        s.onboarding.import = Some(read_note("School.md", &b"Maps"[..]).unwrap());
        s.input = TextEdit::new("School");
        assert!(s.notes.is_empty());
        s.navigate(Page::Settings);
        assert!(s.onboarding.import.is_none());
        assert!(confirm(&mut s).is_err());
        s.navigate(Page::Welcome);
        s.onboarding.import = Some(read_note("School.md", &b"Maps"[..]).unwrap());
        s.input = TextEdit::new("School");
        confirm(&mut s).unwrap();
        assert_eq!(s.notes.len(), 1);
        assert!(s.notes[0].body.contains("Maps"));
        assert!(s.onboarding.import.is_none());
        let trip = &b"---\ntags: [travel]\n---\nPack"[..];
        s.navigate(Page::Welcome);
        s.onboarding.import = Some(read_note("Trip.md", trip).unwrap());
        s.input = TextEdit::new("Trip");
        confirm(&mut s).unwrap();
        assert!(s.notes.iter().any(|n| n.body.as_bytes() == trip));
        assert!(read_note("School.md", &b"\0"[..]).is_err());
    }
}
