//! Shortcuts passes only dates and sender identifiers. Reject entire imports
//! containing unrecognized columns, bodies or mixed representations.
use super::*;
use mailparse::{MailAddr, MailHeaderMap};
use std::io::{BufRead, BufReader, Read};

const INVALID: &str =
    "Choose a plain text list with one date and sender per line. Leave out the message itself.";
const INVALID_MAIL: &str = "Choose an original email with one From address and a Date header.";

pub(super) fn in_range(today: NaiveDate, day: NaiveDate) -> bool {
    (0..30).contains(&(today - day).num_days())
}

pub(super) fn senders(
    input: impl Read,
    channel: Channel,
    today: NaiveDate,
) -> Outcome<Vec<Interaction>> {
    const LIMIT: u64 = 512 * 1024;
    let mut text = String::new();
    input
        .take(LIMIT + 1)
        .read_to_string(&mut text)
        .map_err(|_| INVALID)?;
    if text.len() > LIMIT as usize {
        return Err("Choose a list under 512 KB.".into());
    }
    let mut rows = vec![];
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        if i >= 5000 {
            return Err("Use a shorter list of up to 5,000 entries.".into());
        }
        if line.trim().is_empty() {
            continue;
        }
        let (day, raw) = line.split_once('|').ok_or(INVALID)?;
        let date = day.trim().parse::<NaiveDate>().map_err(|_| INVALID)?;
        if date.to_string() != day.trim() || raw.contains('|') || raw.chars().any(char::is_control)
        {
            return Err(INVALID.into());
        }
        let address = familiar::handle(raw).ok_or(INVALID)?;
        if channel == Channel::Mail && !address.contains('@') {
            return Err("Choose email addresses for Mail.".into());
        }
        if in_range(today, date) {
            rows.push(Interaction {
                address,
                name: String::new(),
                day: date,
                sent: false,
            });
        }
    }
    if rows.is_empty() {
        return Err("No senders found in the last 30 days. Check the dates and try again.".into());
    }
    Ok(rows)
}

pub(super) fn letter(input: impl Read, zone: chrono_tz::Tz) -> Outcome<Option<Interaction>> {
    let mut input = BufReader::new(input.take(64 * 1024));
    let mut header = vec![];
    loop {
        let start = header.len();
        if input
            .read_until(b'\n', &mut header)
            .map_err(|_| INVALID_MAIL)?
            == 0
        {
            return Err(INVALID_MAIL.into());
        }
        if matches!(&header[start..], b"\n" | b"\r\n") {
            break;
        }
    }
    let (fields, _) = mailparse::parse_headers(&header).map_err(|_| INVALID_MAIL)?;
    if ["List-Id", "List-Unsubscribe"]
        .iter()
        .any(|key| fields.get_first_header(key).is_some())
    {
        return Ok(None);
    }
    let from = fields.get_all_headers("From");
    let dates = fields.get_all_values("Date");
    let ([sender], [date]) = (from.as_slice(), dates.as_slice()) else {
        return Err(INVALID_MAIL.into());
    };
    let senders = mailparse::addrparse_header(sender).map_err(|_| INVALID_MAIL)?;
    let [MailAddr::Single(person)] = senders.as_slice() else {
        return Err(INVALID_MAIL.into());
    };
    let date = mailparse::dateparse(date).map_err(|_| INVALID_MAIL)?;
    let day = chrono::DateTime::from_timestamp(date, 0)
        .ok_or(INVALID_MAIL)?
        .with_timezone(&zone)
        .date_naive();
    Ok(Some(Interaction {
        address: person.addr.clone(),
        name: person.display_name.clone().unwrap_or_default(),
        day,
        sent: false,
    }))
}

pub(super) struct CheckedReader<'a, R>(pub(super) R, pub(super) &'a AtomicBool);
impl<R: Read> Read for CheckedReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.1.load(Ordering::Acquire) {
            return Err(std::io::Error::other("Check discarded."));
        }
        self.0.read(buf)
    }
}
