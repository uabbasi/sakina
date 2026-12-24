//! Optional, short-lived communication previews. Never serialize these rows.
//! The picker or Mail approval is separate from the graph write review.
use super::*;
use chrono::NaiveDate;
use familiar::Interaction;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::{collections::BTreeMap, sync::mpsc, time::Duration};
use uuid::Uuid;

mod files;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Channel {
    Mail,
    Messages,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    MailSenders,
    MessageSenders,
    Letters,
    #[cfg(target_os = "macos")]
    Sent,
    #[cfg(target_os = "macos")]
    History,
}

impl Source {
    fn label(self) -> &'static str {
        match self {
            Self::Letters => "Selected emails",
            Self::MailSenders => "Mail senders",
            Self::MessageSenders => "Message senders",
            #[cfg(target_os = "macos")]
            Self::Sent => "Apple Mail · Sent",
            #[cfg(target_os = "macos")]
            Self::History => "Messages history",
        }
    }
    fn channel(self) -> Channel {
        match self {
            Self::MessageSenders => Channel::Messages,
            #[cfg(target_os = "macos")]
            Self::History => Channel::Messages,
            _ => Channel::Mail,
        }
    }
}

pub(super) struct Sample {
    pub(super) channel: Channel,
    pub(super) rows: Vec<Interaction>,
    pub(super) owners: Vec<String>,
    pub(super) detail: String,
}

struct Job {
    source: Source,
    reply: mpsc::Receiver<Outcome<Sample>>,
    cancelled: Arc<AtomicBool>,
    #[cfg(target_os = "macos")]
    _folder: Option<sakina_apple::bookmark::VaultScope>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

#[derive(Default)]
pub(crate) struct Session {
    previews: BTreeMap<Source, Sample>,
    at: Option<(String, chrono_tz::Tz)>,
    pending: Option<Job>,
    picker: Option<Uuid>,
    guide: bool,
    #[cfg(target_os = "macos")]
    history_options: bool,
    error: Option<String>,
}

impl Session {
    pub(crate) fn leave(&mut self) {
        self.pending = None;
        self.picker = None;
        self.error = None;
        self.guide = false;
        #[cfg(target_os = "macos")]
        {
            self.history_options = false;
        }
    }
}

fn enabled(s: &State) -> bool {
    !s.demo && !s.scripted && !s.blocked && s.enabled(Page::Sources) && s.enabled(Page::Knowledge)
}

fn active(s: &State) -> bool {
    enabled(s) && onboarding::reviewing_activity(s)
}

fn current(s: &State) -> bool {
    enabled(s)
        && s.conversations
            .at
            .as_ref()
            .is_some_and(|(date, zone)| *zone == s.zone && *date == s.day())
}

pub(super) fn samples(s: &State) -> impl Iterator<Item = &Sample> + Clone {
    let ok = current(s);
    s.conversations.previews.values().filter(move |_| ok)
}

#[cfg(target_os = "macos")]
pub(crate) fn refocus(s: &mut State) {
    if verify(s).is_err() {
        s.conversations.previews.remove(&Source::Sent);
        s.notice = "Mail is unavailable. Check Apple Mail again to use it.".into();
    }
}

pub(super) fn verify(s: &State) -> Outcome {
    #[cfg(target_os = "macos")]
    if current(s)
        && s.conversations.previews.contains_key(&Source::Sent)
        && !sakina_apple::sent::permitted()
    {
        return Err("Mail access changed. Check Apple Mail again or clear that preview.".into());
    }
    let _ = s;
    Ok(())
}

fn begin(
    s: &mut State,
    tx: &mut Tx,
    source: Source,
    read: impl FnOnce(&AtomicBool) -> Outcome<Sample> + Send + 'static,
) -> Outcome {
    if !active(s) || s.conversations.pending.is_some() {
        return Err("Return to Mail and Messages to start a new check.".into());
    }
    if !current(s) {
        s.conversations.previews.clear();
    }
    s.conversations.previews.remove(&source);
    s.conversations.at = Some((s.day(), s.zone));
    s.conversations.error = None;
    let cancelled = Arc::new(AtomicBool::new(false));
    let stop = cancelled.clone();
    let (sender, reply) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("activity-preview".into())
        .spawn(move || {
            if !stop.load(Ordering::Acquire) {
                let _ = sender.send(read(&stop));
            }
        })
        .map_err(|_| "Couldn’t start the check. Try again.")?;
    s.conversations.pending = Some(Job {
        source,
        reply,
        cancelled,
        #[cfg(target_os = "macos")]
        _folder: None,
    });
    tx.wake_after(Duration::from_millis(70));
    Ok(())
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    if s.conversations.at.is_some() && !current(s) {
        s.conversations = Session::default();
        return true;
    }
    if !active(s) {
        s.conversations.picker = None;
        return s.conversations.pending.take().is_some();
    }
    let Some(job) = &s.conversations.pending else {
        return false;
    };
    let source = job.source;
    let result = match job.reply.try_recv() {
        Err(mpsc::TryRecvError::Empty) => {
            tx.wake_after(Duration::from_millis(100));
            return false;
        }
        Err(_) => Err("The check stopped. Try again.".into()),
        Ok(result) => result,
    };
    s.conversations.pending = None;
    match result {
        Ok(sample) => {
            s.conversations.previews.insert(source, sample);
            s.onboarding.selected_person = 0;
            s.measure(crate::study::Event::SourceReady);
            tx.scroll_to_instant("setup-Conversations", 0., 0.);
        }
        Err(message) => s.conversations.error = Some(message),
    }
    true
}

fn pick(s: &mut State, tx: &mut Tx, source: Source) -> Outcome {
    if !active(s) {
        return Err("Open Mail and Messages again.".into());
    }
    let ticket = Uuid::new_v4();
    s.conversations.picker = Some(ticket);
    tx.pick_files(
        FileDialogOptions::default(),
        move |s: &mut State, result, tx| {
            if !active(s) || s.conversations.picker != Some(ticket) {
                return;
            }
            s.conversations.picker = None;
            let run = || -> Outcome {
                let Some(files) = result.map_err(|_| "Couldn’t open Files. Try a local file.")?
                else {
                    return Ok(());
                };
                if files.is_empty() {
                    return Ok(());
                }
                if files.len() > 100 || source != Source::Letters && files.len() != 1 {
                    return Err("Choose one Shortcuts file or up to 100 original emails.".into());
                }
                let zone = s.zone;
                let today = s.day().parse().map_err(|_| "Check today’s date.")?;
                begin(s, tx, source, move |stop| {
                    let mut rows = Vec::new();
                    for file in files {
                        if stop.load(Ordering::Acquire) {
                            return Err("Check discarded.".into());
                        }
                        let name = file.name().to_ascii_lowercase();
                        let read =
                            || {
                                file.reader().map(|input| files::CheckedReader(input,stop)).map_err(
                                |_| "Couldn’t read this file. Download it first and try again.",
                            )
                            };
                        if source == Source::Letters {
                            if !name.ends_with(".eml") {
                                return Err("Choose original .eml messages from your inbox.".into());
                            }
                            if let Some(row) = files::letter(read()?, zone)?
                                && files::in_range(today, row.day)
                            {
                                rows.push(row)
                            }
                        } else {
                            if !name.ends_with(".txt") {
                                return Err("Choose the sender list saved as a .txt file.".into());
                            }
                            rows = files::senders(read()?, source.channel(), today)?;
                        }
                    }
                    let detail = format!("{} records in the last 30 days", rows.len());
                    Ok(Sample {
                        channel: source.channel(),
                        rows,
                        owners: Vec::new(),
                        detail,
                    })
                })
            };
            if let Err(error) = run() {
                s.conversations.error = Some(error)
            }
        },
    );
    Ok(())
}

#[cfg(target_os = "macos")]
fn sent(s: &mut State, tx: &mut Tx) -> Outcome {
    begin(s, tx, Source::Sent, |_| {
        let check = sakina_apple::sent::scan()?;
        let mut rows = vec![];
        for recipient in check.rows {
            let day = recipient
                .day
                .parse()
                .map_err(|_| "Mail returned an invalid date.")?;
            rows.push(Interaction {
                day,
                address: recipient.address,
                name: recipient.name,
                sent: true,
            });
        }
        let detail = format!(
            "{} sent items checked. {}",
            check.checked,
            if check.limited {
                "More may be available."
            } else {
                ""
            }
        );
        Ok(Sample {
            channel: Channel::Mail,
            owners: check.owners,
            rows,
            detail,
        })
    })
}

// The last 30 local dates can span more than 720 hours at a fall-back.
#[cfg(any(target_os = "macos", test))]
fn first_day(now: chrono::DateTime<chrono::Utc>, zone: chrono_tz::Tz) -> Outcome<i64> {
    use chrono::TimeZone;
    let start = now
        .with_timezone(&zone)
        .date_naive()
        .checked_sub_days(chrono::Days::new(29))
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .ok_or("Check your time zone.")?;
    (0..=1440)
        .find_map(|minute| {
            zone.from_local_datetime(&(start + chrono::Duration::minutes(minute)))
                .earliest()
        })
        .map(|time| time.timestamp_millis())
        .ok_or_else(|| "Check your time zone.".into())
}

#[cfg(target_os = "macos")]
fn history(s: &mut State, tx: &mut Tx, folder: bool) -> Outcome {
    if !active(s) {
        return Err("Open Mail and Messages again.".into());
    }
    let ticket = Uuid::new_v4();
    s.conversations.picker = Some(ticket);
    let review = move |s: &mut State, result: rune::FileDialogResult, tx: &mut Tx| {
        if !active(s) || s.conversations.picker != Some(ticket) {
            return;
        }
        s.conversations.picker = None;
        let run = || -> Outcome {
            let Some(path) =
                result.map_err(|_| "Can’t open this selection. Try another local folder.")?
            else {
                return Ok(());
            };
            let scope = if folder {
                Some(sakina_apple::bookmark::prepare(&path)?)
            } else {
                None
            };
            let path = scope
                .as_ref()
                .map(|grant| grant.path().to_owned())
                .unwrap_or(path);
            if folder != path.is_dir() {
                return Err("Choose a Messages folder or an exported database.".into());
            }
            let zone = s.zone;
            let now = chrono::Utc::now();
            let start = first_day(now, zone)?;
            let now = now.timestamp_millis();
            begin(s, tx, Source::History, move |stop| {
                let mut rows = vec![];
                for e in sakina_apple::messages::scan_since(&path, start, now)? {
                    if stop.load(Ordering::Acquire) {
                        return Err("Check discarded.".into());
                    }
                    let time = chrono::DateTime::from_timestamp_millis(e.when_ms)
                        .ok_or("Invalid Messages date.")?;
                    rows.push(Interaction {
                        address: e.address,
                        name: String::new(),
                        day: time.with_timezone(&zone).date_naive(),
                        sent: e.sent,
                    });
                }
                let detail = format!("{} direct messages checked", rows.len());
                Ok(Sample {
                    channel: Channel::Messages,
                    rows,
                    owners: vec![],
                    detail,
                })
            })?;
            if let Some(job) = s.conversations.pending.as_mut() {
                job._folder = scope;
            }
            Ok(())
        };
        if let Err(error) = run() {
            s.conversations.error = Some(error)
        }
    };
    if folder {
        tx.open_folder(FileDialogOptions::default(), review)
    } else {
        tx.open_file(FileDialogOptions::default(), review)
    }
    Ok(())
}

fn guide(s: &State, t: Theme) -> El {
    col().gap(8.).w_full()
        .child(t.body("1. In Shortcuts on iPhone, use Find Messages if available. Choose recent messages from other people and repeat for each result."))
        .child(t.body("2. For each one, use Format Date with yyyy-MM-dd. In Text, put the date, a vertical bar and the sender’s email or phone on one line."))
        .child(t.body(format!("{}|jamie@example.org",s.day())).wrap_anywhere())
        .child(t.body("3. Combine the lines with new lines. Save as a .txt file in On My iPhone and choose it below."))
        .child(t.small("For new mail or messages, create an Email or Message automation in Shortcuts. Append just the date and sender to a separate file for each app."))
        .child(t.small("Check the file before sharing it. Leave out names, subjects, message text and your own details. Clearing a preview leaves the file in Files."))
}

#[cfg(target_os = "macos")]
fn mac(s: &State, t: Theme) -> El {
    let mail = t.card()
        .child(t.heading("Apple Mail"))
        .child(t.body("Open Mail first. Check up to 40 Sent items across accounts for dates, sender addresses and up to five direct recipients per email."))
        .child(t.small("Automation can control Mail. This check skips larger lists, subjects, bodies and attachments."))
        .child(t.action("sent-check", "Check sent mail", sent));
    let label = if s.conversations.history_options {
        "Hide options"
    } else {
        "Choose how to share"
    };
    let mut messages = t.card()
        .child(t.heading("Messages on this Mac"))
        .child(t.body("Check dates, direction and addresses in one-to-one chats. No message text or attachments."))
        .child(t.button("messages-options", label, |s| {
            s.conversations.history_options = !s.conversations.history_options;
            Ok(())
        }));
    if s.conversations.history_options {
        messages = messages
            .child(t.small("The folder contains private conversations. In the picker, press ⌘⇧G and enter ~/Library/Messages. macOS may block access. You can instead choose a standalone chat.db export or a sender list."))
            .child(t.action("messages-folder","Choose Messages folder",|s,tx|history(s,tx,true)))
            .child(t.action("messages-file","Choose a database copy",|s,tx|history(s,tx,false)));
    }
    col().gap(12.).w_full().child(mail).child(messages)
}

pub(super) fn view(s: &State, t: Theme) -> El {
    let mut body = col().w_full().gap(12.);
    if !active(s) {
        return body
            .child(t.body("Turn on Sources and Knowledge graph in Settings to review activity."));
    }
    if let Some(job) = &s.conversations.pending {
        return body
            .child(t.body(format!("Checking {} on this device…", job.source.label())))
            .child(t.button("activity-stop", "Discard check", |s| {
                s.conversations.pending = None;
                Ok(())
            }));
    }
    if let Some(error) = &s.conversations.error {
        body = body.child(t.body(error).wrap_anywhere())
    }
    if current(s) {
        for (&source, sample) in &s.conversations.previews {
            body = body.child(
                t.card()
                    .child(t.heading(source.label()))
                    .child(t.small(&sample.detail))
                    .child(t.button(
                        format!("clear-{}", source.label()),
                        "Clear preview",
                        move |s| {
                            s.conversations.previews.remove(&source);
                            s.onboarding.selected_person = 0;
                            Ok(())
                        },
                    )),
            );
        }
    }
    body = body.child(t.heading("Mail and Messages"))
        .child(t.body("Find people who appear on two or more days in the last 30. This preview stays on your device. You choose what goes in your graph."));
    #[cfg(target_os = "macos")]
    {
        body = body.child(mac(s, t));
    }
    let label = if s.conversations.guide {
        "Hide instructions"
    } else {
        "Make a sender list"
    };
    let mut shortcuts = t.card()
        .child(t.heading("From Shortcuts"))
        .child(t.body("On iPhone, share dates and senders using Shortcuts. Your inbox and chats stay in their apps."))
        .child(t.button("activity-how",label,|s|{
            s.conversations.guide = !s.conversations.guide;
            Ok(())
        }));
    if s.conversations.guide {
        shortcuts = shortcuts.child(guide(s, t));
    }
    shortcuts = shortcuts
        .child(
            t.action("message-senders", "Choose Messages list", |s, tx| {
                pick(s, tx, Source::MessageSenders)
            }),
        )
        .child(t.action("mail-senders", "Choose Mail list", |s, tx| {
            pick(s, tx, Source::MailSenders)
        }));
    let letters = t
        .card()
        .child(t.heading("From your inbox"))
        .child(t.small("Choose up to 100 original .eml files. Only From and Date are used."))
        .child(t.action("activity-letters", "Choose emails", |s, tx| {
            pick(s, tx, Source::Letters)
        }));
    body.child(shortcuts).child(letters)
}
