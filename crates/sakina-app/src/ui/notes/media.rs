//! Load visible local images serially. Remote requests require a tap on the host.
use super::*;
use std::{
    collections::{HashMap, VecDeque},
    net::IpAddr,
    sync::mpsc,
    time::Duration,
};
use ureq::unversioned::{
    resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
    transport::{DefaultConnector, NextTimeout},
};

#[derive(Default)]
pub(in crate::ui) struct Cache {
    pub(in crate::ui) images: HashMap<String, Option<Pixels>>,
    pending: VecDeque<String>,
    worker: Option<(String, mpsc::Receiver<Option<attachment::Frame>>)>,
}

pub(in crate::ui) fn web(raw: &str) -> Option<url::Url> {
    if raw.len() > 4096 || raw.chars().any(char::is_control) {
        return None;
    }
    let url = url::Url::parse(raw).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

fn public(addr: IpAddr) -> bool {
    match addr.to_canonical() {
        IpAddr::V4(a) => {
            let [x, y, ..] = a.octets();
            !a.is_private()
                && !a.is_loopback()
                && !a.is_link_local()
                && !a.is_documentation()
                && x > 0
                && x < 224
                && !matches!((x, y), (100, 64..=127) | (198, 18..=19) | (192, 0 | 88))
        }
        IpAddr::V6(a) => {
            let [prefix, subnet, ..] = a.segments();
            (prefix == 0x2001 && subnet >= 0x200 && subnet != 0xdb8)
                || (0x2003..=0x3ffe).contains(&prefix)
        }
    }
}

#[derive(Debug)]
struct Public;
impl Resolver for Public {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let addrs = DefaultResolver::default().resolve(uri, config, timeout)?;
        if addrs.iter().all(|a| public(a.ip())) {
            Ok(addrs)
        } else {
            Err(ureq::Error::HostNotFound)
        }
    }
}

pub(in crate::ui) fn remote(raw: &str) -> Option<url::Url> {
    web(raw).filter(|u| {
        u.scheme() == "https"
            && u.port().is_none()
            && match u.host() {
                Some(url::Host::Domain(d)) => {
                    d.contains('.') && !d.trim_end_matches('.').ends_with(".local")
                }
                Some(url::Host::Ipv4(a)) => public(a.into()),
                Some(url::Host::Ipv6(a)) => public(a.into()),
                None => false,
            }
    })
}

pub(in crate::ui) fn download(raw: &str, limit: u64) -> Option<Vec<u8>> {
    let url = remote(raw)?;
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .max_redirects(0)
        .proxy(None)
        .build();
    let mut res = ureq::Agent::with_parts(config, DefaultConnector::default(), Public)
        .get(url.as_str())
        .call()
        .ok()?;
    if !res.status().is_success() {
        return None;
    }
    res.body_mut().with_config().limit(limit).read_to_vec().ok()
}

fn active(s: &mut State) -> &mut Cache {
    match &mut s.library.reader {
        Some(reader) => &mut reader.images,
        None => &mut s.notebook.media,
    }
}

pub(in crate::ui) fn request(s: &mut State, key: &str, tx: &mut Tx, explicit: bool) {
    if s.demo
        || s.blocked
        || (s.library.reader.is_none() && s.page != Page::Notes)
        || (s.library.reader.is_some() && key.contains(':'))
        || key.contains(':') && (!explicit || s.scripted || remote(key).is_none())
    {
        return;
    }
    enqueue(s, key, tx, explicit);
}

pub(in crate::ui) fn enqueue(s: &mut State, key: &str, tx: &mut Tx, explicit: bool) {
    let c = active(s);
    if c.worker.as_ref().is_some_and(|(k, _)| k == key)
        || c.pending.iter().any(|k| k == key)
        || c.images.contains_key(key) && !explicit
    {
        return;
    }
    if c.images.len() + c.pending.len() >= 32 {
        s.notice = "Open the attachment to view more images.".into();
        return;
    }
    c.pending.push_back(key.to_owned());
    tx.wake_after(Duration::ZERO);
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let c = active(s);
    let mut changed = false;
    if let Some((name, rx)) = &c.worker {
        let frame = match rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => {
                tx.wake_after(Duration::from_millis(32));
                return false;
            }
            Err(_) => None,
        };
        let image = frame.map(|f| Pixels::from_rgba(f.width, f.height, f.rgba));
        c.images.insert(name.clone(), image);
        c.worker = None;
        changed = true;
    }
    if let Some(key) = c.pending.pop_front() {
        let bytes: usize = c
            .images
            .values()
            .flatten()
            .map(|p| {
                let (w, h) = p.size();
                (w * h * 4) as usize
            })
            .sum();
        if bytes >= 24 * 1024 * 1024 {
            c.pending.clear();
            s.notice = "Inline image limit reached. Open local attachments individually.".into();
            return true;
        }
        let folder = if key.contains(':') {
            None
        } else {
            attachment::folder(s).ok()
        };
        let indexed = s
            .library
            .reader
            .as_ref()
            .and_then(|r| r.attachment_path(&key))
            .map(str::to_owned);
        #[cfg(target_os = "macos")]
        let apple = key
            .strip_prefix("apple-attachment:")
            .and_then(|file| apple::mac::attachment_id(s, file).map(|id| (id, file.to_owned())));
        let name = key.clone();
        let (send, rx) = mpsc::channel();
        let _worker = std::thread::Builder::new().spawn(move || {
            #[cfg(target_os = "macos")]
            if let Some((id, file)) = apple {
                let data = attachment::apple_bytes(&id, &file);
                let _ = send.send(
                    data.ok()
                        .and_then(|data| attachment::image_frame(data).ok()),
                );
                return;
            }
            let data = if name.contains(':') {
                download(&name, 8 * 1024 * 1024)
            } else if let Some(path) = indexed {
                folder.and_then(|f| f.indexed_attachment(&path).ok())
            } else {
                folder.and_then(|f| f.attachment(&name).ok())
            };
            let _ = send.send(data.and_then(|d| attachment::image_frame(d).ok()));
        });
        active(s).worker = Some((key, rx));
        tx.wake_after(Duration::from_millis(16));
    }
    changed
}

pub(in crate::ui) fn inline(p: &Pixels, label: &str, max: f32) -> rune::InlineImage {
    let (w, h) = p.size();
    let size = label.rsplit('|').next().unwrap_or_default().trim();
    let (a, b) = size.split_once('x').unwrap_or((size, ""));
    let points = |s: &str| s.parse::<u16>().ok().filter(|n| *n > 0).map(f32::from);
    let width = points(a).unwrap_or(w as f32);
    let height = points(b).unwrap_or(h as f32 * width / w as f32);
    let scale = (max / width).min(440. / height).min(1.);
    rune::InlineImage::new(p.clone(), width * scale, height * scale, 0.)
        .label(label)
        .help(label)
}

#[test]
fn private_networks_and_credentials_are_never_remote_images() {
    for s in [
        "https://127.1/x",
        "https://10.0.0.2/",
        "https://[::ffff:127.0.0.1]/",
        "https://u:p@example.org/x",
        "http://example.org/",
        "file:///Users/test",
        "https://nas.local",
        "https://foo.org:8443",
    ] {
        assert!(remote(s).is_none(), "{s}");
    }
    assert!(remote("https://images.example.org/a.png").is_some());
}
