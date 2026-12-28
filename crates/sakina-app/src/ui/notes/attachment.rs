//! Explicit local previews. A worker owns the document and its page cache.
use super::*;
use hayro::{PixmapSettings, RenderCache, hayro_syntax::Pdf};
use std::{sync::mpsc, time::Duration};

pub(super) struct Viewer {
    origin: Option<(Page, Option<network::Map>)>,
    query: String,
    name: String,
    total: usize,
    visible: std::ops::Range<usize>,
    current: usize,
    rendering: Option<usize>,
    images: std::collections::BTreeMap<usize, Pixels>,
    ratio: f32,
    whole_page: bool,
    requests: mpsc::Sender<usize>,
    frames: mpsc::Receiver<Outcome<Frame>>,
}

pub(super) struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub pages: usize,
}

pub(super) fn pdf_frame<'a>(pdf: &'a Pdf, cache: &RenderCache<'a>, i: usize) -> Outcome<Frame> {
    let pages = pdf.pages();
    let page = pages.get(i).ok_or("Page unavailable.")?;
    let (w, h) = page.render_dimensions();
    if !(w.is_finite() && h.is_finite() && w > 0. && h > 0. && w.max(h) / w.min(h) < 100.) {
        return Err("Invalid PDF page dimensions.".into());
    }
    let scale = 1440. / w.max(h);
    let image = hayro::render(
        page,
        cache,
        &Default::default(),
        &Default::default(),
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: hayro::vello_cpu::color::palette::css::WHITE,
        },
    );
    Ok(Frame {
        width: image.width().into(),
        height: image.height().into(),
        rgba: image.data_as_u8_slice().to_vec(),
        pages: pages.len(),
    })
}

pub(super) fn image_frame(data: Vec<u8>) -> Outcome<Frame> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .map_err(|_| "Unreadable image.")?;
    if !matches!(
        reader.format(),
        Some(image::ImageFormat::Jpeg | image::ImageFormat::WebP | image::ImageFormat::Png)
    ) {
        return Err("Unsupported image.".into());
    }
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(128 * 1024 * 1024);
    limits.max_image_width = Some(12000);
    limits.max_image_height = Some(12000);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|_| "Image unavailable or too large.")?;
    let image = if image.width().max(image.height()) > 1440 {
        image.thumbnail(1440, 1440)
    } else {
        image
    };
    Ok(Frame {
        width: image.width(),
        height: image.height(),
        rgba: image.into_rgba8().into_raw(),
        pages: 1,
    })
}

pub(in crate::ui) fn open_page(s: &mut State, path: &str, initial: usize) -> Outcome {
    open_inner(s, path, initial, false)
}

pub(super) fn indexed(s: &mut State, path: &str, initial: usize) -> Outcome {
    open_inner(s, path, initial, true)
}

fn slot(s: &mut State) -> &mut Option<Viewer> {
    if let Some(r) = s.library.reader.as_mut() {
        &mut r.viewer
    } else {
        &mut s.notebook.viewer
    }
}
pub(super) fn folder(s: &State) -> Outcome<std::sync::Arc<dyn sakina_storage::Vault>> {
    if let Some(r) = s.library.reader.as_ref().filter(|r| !r.local) {
        return Ok(r.book.folder.clone().ok_or("No folder open.")?);
    }
    s.current_notes_folder().cloned()
}

fn open_inner(s: &mut State, path: &str, initial: usize, indexed: bool) -> Outcome {
    let folder = if s.demo { None } else { Some(folder(s)?) };
    let guide = sample::story(s.onboarding.look());
    if folder.is_none() && path != guide.file {
        return Err("Only the sample guide is available here.".into());
    }
    let key = path.to_owned();
    preview(s, path, initial, move || {
        let name = key;
        folder.map_or_else(
            || Ok(guide.pdf.to_vec()),
            |f| {
                if indexed {
                    f.indexed_attachment(&name)
                } else {
                    f.attachment(&name)
                }
            },
        )
    })
}

#[cfg(target_os = "macos")]
pub(in crate::ui) fn apple(s: &mut State, path: &str, note: String, file: String) -> Outcome {
    preview(s, path, 0, move || apple_bytes(&note, &file))
}

#[cfg(target_os = "macos")]
pub(super) fn apple_bytes(note: &str, file: &str) -> std::io::Result<Vec<u8>> {
    let temporary = tempfile::tempdir()?;
    let path = temporary.path().join("attachment");
    sakina_apple::vault::export_attachment(note, file, &path).map_err(std::io::Error::other)?;
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() > 64 * 1024 * 1024 {
        return Err(std::io::Error::other("Unsupported attachment."));
    }
    std::fs::read(path)
}

fn preview(
    s: &mut State,
    path: &str,
    initial: usize,
    load: impl FnOnce() -> std::io::Result<Vec<u8>> + Send + 'static,
) -> Outcome {
    let name = path.to_owned();
    let (requests, pages) = mpsc::channel();
    let (output, frames) = mpsc::channel();
    std::thread::Builder::new()
        .spawn(move || {
            let data = match load() {
                Ok(data) => data,
                Err(e) => {
                    let _ = output.send(Err(if e.kind() == std::io::ErrorKind::AlreadyExists {
                        "Several files match. Include the folder in the link."
                    } else {
                        "Cannot open this local attachment. Check its name, folder and size."
                    }
                    .into()));
                    return;
                }
            };
            if name.to_ascii_lowercase().ends_with(".pdf") {
                let Ok(pdf) = Pdf::new(data) else {
                    let _ = output.send(Err("Cannot open this PDF.".into()));
                    return;
                };
                let cache = RenderCache::new();
                for page in std::iter::once(initial).chain(pages) {
                    if output.send(pdf_frame(&pdf, &cache, page)).is_err() {
                        break;
                    }
                }
            } else {
                let _ = output.send(image_frame(data));
            }
        })
        .map_err(|_| "Cannot start preview.")?;
    let origin = (s.map.is_some() || s.page == Page::Search || (s.demo && s.page == Page::Sources))
        .then_some((s.page, s.map));
    let query = if s.page == Page::Search && s.library.reader.is_none() {
        s.input.text.clone()
    } else {
        String::new()
    };
    if s.library.reader.is_none() && s.page != Page::Notes {
        if origin.is_some() {
            s.enter(Page::Notes);
        } else {
            s.navigate(Page::Notes);
        }
    }
    *slot(s) = Some(Viewer {
        origin,
        query,
        name: path.to_owned(),
        total: 0,
        visible: initial..initial + 1,
        current: initial,
        rendering: Some(initial),
        images: Default::default(),
        ratio: 1.,
        whole_page: false,
        requests,
        frames,
    });
    Ok(())
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let Some(v) = slot(s).as_mut() else {
        return false;
    };
    let Some(page) = v.rendering else {
        return false;
    };
    let result = match v.frames.try_recv() {
        Ok(f) => f,
        Err(mpsc::TryRecvError::Empty) => {
            tx.wake_after(Duration::from_millis(16));
            return false;
        }
        Err(_) => Err("Preview stopped.".into()),
    };
    match result {
        Ok(f) => {
            if v.total == 0 {
                v.ratio = f.height as f32 / f.width as f32;
                if page > 0 {
                    tx.scroll_key_to(format!("pdf-page-{page}"), 0.);
                }
            }
            v.total = f.pages;
            v.rendering = None;
            v.images
                .insert(page, Pixels::from_rgba(f.width, f.height, f.rgba));
            v.request_visible(tx);
        }
        Err(e) => {
            *slot(s) = None;
            s.notice = e;
        }
    }
    true
}

pub(super) fn close(s: &mut State) {
    if let Some(r) = s.library.reader.as_mut() {
        r.viewer = None;
        if r.from_editor && r.selected.is_none() && r.anchor.is_none() {
            s.library.reader = None;
        }
        return;
    }
    if let Some(v) = s.notebook.viewer.take()
        && let Some((page, map)) = v.origin
    {
        s.enter(page);
        s.map = map;
        if page == Page::Search {
            s.input = TextEdit::new(v.query);
        }
    }
}

impl Viewer {
    // Only one rasterization in flight. A fast scroll can skip intermediate pages.
    fn request_visible(&mut self, tx: &mut Tx) {
        if self.total < 2 || self.visible.is_empty() {
            return;
        }
        let start = self.visible.start.saturating_sub(1);
        let end = (self.visible.end + 1).min(self.total);
        self.images.retain(|i, _| (start..end).contains(i));
        if self.rendering.is_none()
            && let Some(i) = self
                .visible
                .clone()
                .chain(start..end)
                .find(|i| !self.images.contains_key(i))
        {
            self.rendering = Some(i);
            let _ = self.requests.send(i);
        }
        if self.rendering.is_some() {
            tx.wake_after(Duration::from_millis(16));
        }
    }

    pub(super) fn view(&self, s: &State, t: Theme, width: f32, window_height: f32) -> El {
        let mut bar = row().w_full().center_y().gap(6.).flex_wrap();
        if s.library.reader.is_none() {
            bar = bar.child(t.button("close-file", "Back", |s| {
                close(s);
                Ok(())
            }));
        }
        let first = self.current;
        if self.total > 1 {
            for (key, label, page) in [
                ("prev-page", "‹", first.checked_sub(1)),
                ("next-page", "›", Some(first + 1)),
            ] {
                if key == "next-page" {
                    bar = bar.child(labelled(
                        format!("{} / {}", first + 1, self.total),
                        14.,
                        500.,
                        t.quiet,
                    ));
                }
                let target = page.filter(|&i| i < self.total);
                let name = if key == "prev-page" {
                    "Previous page"
                } else {
                    "Next page"
                };
                bar = bar.child(
                    t.action(key, label, move |_, tx| {
                        if let Some(i) = target {
                            tx.scroll_key_to(format!("pdf-page-{i}"), 0.);
                        }
                        Ok(())
                    })
                    .label(name)
                    .help(name)
                    .min_w(40.)
                    .fill(if target.is_some() { t.tint } else { t.bg }),
                );
            }
        }
        if self.total > 0 && (width >= 340. || self.total == 1) {
            bar = bar.child(t.action(
                "page-fit",
                if self.whole_page {
                    "Fit width"
                } else {
                    "Whole page"
                },
                move |s, tx| {
                    let v = slot(s).as_mut().ok_or("Preview closed.")?;
                    v.whole_page = !v.whole_page;
                    tx.scroll_key_to(format!("pdf-page-{first}"), 0.);
                    Ok(())
                },
            ));
        }
        let library = s.library.reader.is_some();
        let available = if library {
            width
        } else {
            nav::content_width(s, width)
        };
        let height = (window_height - if library { 218. } else { 265. }).max(150.);
        let whole = self.whole_page;
        let page_height = move |ratio: f32| {
            (available * ratio).clamp(80., if whole { height - 12. } else { 1440. })
        };
        let mut panel = col()
            .w_full()
            .gap(6.)
            .child(bar)
            .child(t.small(&self.name).wrap_anywhere());
        if self.total == 0 {
            return panel.child(t.body("Loading preview…"));
        }
        let rows = col()
            .key("pdf-pages")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                self.total,
                page_height(self.ratio) + 12.,
                |_: &State, i| format!("pdf-page-{i}").into(),
                move |s: &State, i| {
                    let viewer = match &s.library.reader {
                        Some(r) => r.viewer.as_ref(),
                        None => s.notebook.viewer.as_ref(),
                    };
                    let Some(v) = viewer else {
                        return el();
                    };
                    let page = if let Some(image) = v.images.get(&i) {
                        let (w, h) = image.size();
                        el().w_full()
                            .h(page_height(h as f32 / w as f32))
                            .pixels_fit(image, SurfaceFit::Fit)
                    } else {
                        col()
                            .center()
                            .w_full()
                            .h(page_height(v.ratio))
                            .fill(t.card)
                            .child(t.small(format!("Page {}", i + 1)))
                    };
                    col()
                        .w_full()
                        .pb(12.)
                        .child(page.key(format!("sheet-{i}")).on_visible(
                            move |s: &mut State, visible, tx| {
                                if visible && let Some(v) = slot(s).as_mut() {
                                    v.request_visible(tx);
                                }
                            },
                        ))
                },
            )
            // Ignore subpixel overlap from the preceding row after snapping to a page.
            .visible_rows_inset(1., 0.)
            .on_visible_rows_detail(|s: &mut State, rows| {
                let range = rows.overlapping;
                if range.is_empty() {
                    return false;
                }
                let Some(v) = slot(s).as_mut() else {
                    return false;
                };
                // At the bottom a short last page can share the viewport with its predecessor.
                v.current = rows.fully_visible.into_iter().next().unwrap_or(range.start);
                v.visible = range;
                true
            });
        let viewport = col()
            .key("pdf-scroll")
            .w_full()
            .scroll(ScrollSpec::default())
            .child(rows)
            .scroll_bar_styled(t.scrollbar());
        if library {
            panel = panel.min_h(0.).grow(1.);
            panel.child(viewport.min_h(0.).grow(1.))
        } else {
            panel.child(viewport.h(height))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::tap;
    use super::*;
    use rune::{Env, Runtime, WheelEvent};

    #[test]
    fn scroll_pdf_through_every_page() {
        for (size, library) in [
            ((393., 852.), true),
            ((393., 852.), false),
            ((1120., 780.), true),
            ((1120., 780.), false),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let mut s = State::open(dir.path()).unwrap();
            s.example();
            let file = sample::story(s.onboarding.look()).file;
            if library {
                reader::show(&mut s, &mut Tx::default());
            }
            indexed(&mut s, file, 0).unwrap();
            let mut rt = Runtime::new(s, view, size, Env::new(true, 1.));
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            let settle = |rt: &mut Runtime<State>| {
                loop {
                    if poll(&mut rt.state, &mut Tx::default()) {
                        rt.invalidate();
                    }
                    rt.frame(0.02);
                    let v = slot(&mut rt.state).as_ref().unwrap();
                    if v.total > 0
                        && v.rendering.is_none()
                        && v.visible.clone().all(|i| v.images.contains_key(&i))
                    {
                        break;
                    }
                    assert!(
                        std::time::Instant::now() < deadline,
                        "visible {:?} cached {:?} rendering {:?}",
                        v.visible,
                        v.images.keys(),
                        v.rendering
                    );
                    std::thread::sleep(Duration::from_millis(5));
                }
            };
            settle(&mut rt);
            let pages = slot(&mut rt.state).as_ref().unwrap().total;
            assert!(pages >= 2);
            for target in 1..pages {
                tap(&mut rt, "next-page");
                rt.frame(0.5);
                settle(&mut rt);
                let v = slot(&mut rt.state).as_ref().unwrap();
                assert_eq!(v.current, target, "{size:?} library={library}");
                assert!(v.images.contains_key(&target));
            }
            for target in (0..pages - 1).rev() {
                tap(&mut rt, "prev-page");
                rt.frame(0.5);
                settle(&mut rt);
                assert_eq!(slot(&mut rt.state).as_ref().unwrap().current, target);
            }
            let max = rt.scroll_max_f64("pdf-scroll").unwrap().1;
            assert!(max > 250., "{size:?} {max}");
            let (x, y) = rt.find("pdf-scroll").unwrap();
            for _ in 0..((max / 300.) as usize + 6) {
                rt.wheel_event(WheelEvent::new(0., -330.).at(x, y).precise(true));
                rt.frame(0.1);
                settle(&mut rt);
                if slot(&mut rt.state).as_ref().unwrap().visible.end == pages {
                    break;
                }
            }
            let v = slot(&mut rt.state).as_ref().unwrap();
            assert_eq!(v.visible.end, pages, "{size:?} {:?}", v.visible);
            assert!(v.images.contains_key(&(pages - 1)));
            assert!(v.images.len() <= v.visible.len() + 2);
            tap(&mut rt, "prev-page");
            rt.frame(0.5);
            settle(&mut rt);
            assert!(slot(&mut rt.state).as_ref().unwrap().visible.start < pages - 1);
            tap(&mut rt, if library { "reader-back" } else { "close-file" });
            assert!(slot(&mut rt.state).is_none());
        }
    }
}
