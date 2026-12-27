//! Explicit local previews. A worker owns the document and its page cache.
use super::*;
use hayro::{PixmapSettings, RenderCache, hayro_syntax::Pdf};
use std::{sync::mpsc, time::Duration};

pub(super) struct Viewer {
    origin: Option<(Page, network::Map)>,
    name: String,
    page: usize,
    total: usize,
    image: Option<Pixels>,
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
fn open_inner(s: &mut State, path: &str, initial: usize, indexed: bool) -> Outcome {
    let folder: Option<std::sync::Arc<dyn sakina_storage::Vault>> =
        if let Some(r) = s.library.reader.as_ref().filter(|r| !r.local) {
            Some(r.book.folder.clone().ok_or("No folder open.")?)
        } else if s.demo {
            None
        } else {
            Some(s.current_notes_folder()?.clone())
        };
    let guide = sample::story(s.onboarding.look());
    if folder.is_none() && path != guide.file {
        return Err("Only the sample guide is available here.".into());
    }
    let name = path.to_owned();
    let (requests, pages) = mpsc::channel();
    let (output, frames) = mpsc::channel();
    std::thread::Builder::new()
        .spawn(move || {
            let data = match folder.map_or_else(
                || Ok(guide.pdf.to_vec()),
                |f| {
                    if indexed {
                        f.indexed_attachment(&name)
                    } else {
                        f.attachment(&name)
                    }
                },
            ) {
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
    let origin = s.map.map(|map| (s.page, map));
    if s.library.reader.is_none() && s.page != Page::Notes {
        s.navigate(Page::Notes);
    }
    *slot(s) = Some(Viewer {
        origin,
        name: path.to_owned(),
        page: initial,
        total: 0,
        image: None,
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
    if v.image.is_some() {
        return false;
    }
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
            v.total = f.pages;
            v.image = Some(Pixels::from_rgba(f.width, f.height, f.rgba));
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
        return;
    }
    if let Some((page, map)) = s.notebook.viewer.take().and_then(|v| v.origin) {
        s.navigate(page);
        s.map = Some(map);
    }
}

impl Viewer {
    pub(super) fn view(&self, s: &State, t: Theme, width: f32, window_height: f32) -> El {
        let mut bar = row()
            .w_full()
            .center_y()
            .gap(8.)
            .flex_wrap()
            .child(t.button("close-file", "Back", |s| {
                close(s);
                Ok(())
            }));
        if self.total > 1 && self.image.is_some() {
            bar = bar.child(labelled(
                format!("{} of {}", self.page + 1, self.total),
                14.,
                500.,
                t.quiet,
            ));
            for (key, label, page) in [
                ("prev-page", "Previous", self.page.checked_sub(1)),
                ("next-page", "Next", Some(self.page + 1)),
            ] {
                if let Some(i) = page.filter(|&i| i < self.total) {
                    bar = bar.child(t.button(key, label, move |s| {
                        let v = slot(s).as_mut().ok_or("Preview closed.")?;
                        v.requests.send(i).map_err(|_| "Preview stopped.")?;
                        v.image = None;
                        v.page = i;
                        Ok(())
                    }));
                }
            }
        }
        if self.image.is_some() && width >= 760. {
            bar = bar.child(t.button(
                "page-fit",
                if self.whole_page {
                    "Fit width"
                } else {
                    "Whole page"
                },
                |s| {
                    let v = slot(s).as_mut().ok_or("Preview closed.")?;
                    v.whole_page = !v.whole_page;
                    Ok(())
                },
            ));
        }
        col()
            .w_full()
            .gap(10.)
            .child(bar)
            .child(t.small(&self.name).wrap_anywhere())
            .child(match &self.image {
                Some(img) => {
                    let (w, h) = img.size();
                    let available = if s.library.reader.is_some() {
                        width
                    } else {
                        nav::content_width(s, width)
                    };
                    let height = if self.whole_page && width >= 760. {
                        (window_height - 200.).max(120.)
                    } else {
                        (available * h as f32 / w as f32).clamp(1., 1440.)
                    };
                    el().w_full().h(height).pixels_fit(img, SurfaceFit::Fit)
                }
                None => t.body("Loading preview…"),
            })
    }
}
