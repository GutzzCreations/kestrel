//! Things that can appear on the canvas. Each source is polled once per output frame.

pub mod browser;
pub mod image;
pub mod list;
pub mod text;
pub mod webcam;
pub mod wgc;

use crate::{
    engine::compositor::{Frame, Mode},
    gpu::Gpu,
    model::SourceKind,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Starting,
    Live,
    /// Not available right now. The text is shown to the user.
    Waiting(String),
}

/// Sources live on the engine thread and never leave it.
pub trait Source {
    /// Picks up new content. Returns true when the canvas needs redrawing.
    fn poll(&mut self) -> bool;
    fn frame(&self) -> Option<&Frame>;
    fn status(&self) -> Status;
}

/// Creates a source. Slow work happens on background threads, so this returns promptly.
pub fn open(gpu: &Gpu, kind: &SourceKind, fps: f64) -> Box<dyn Source> {
    match kind {
        SourceKind::Game | SourceKind::Window { .. } | SourceKind::Screen { .. } => {
            Box::new(wgc::WgcSource::new(gpu, kind.clone(), fps))
        }
        SourceKind::Webcam { link, name } => Box::new(webcam::Webcam::new(gpu, link.clone(), name.clone())),
        SourceKind::Browser { url, size, css, muted, .. } => {
            let page = browser::Page { url: url.clone(), size: *size, css: css.clone(), muted: *muted };
            Box::new(browser::BrowserSource::new(gpu, page, fps))
        }
        SourceKind::Image { path } => Box::new(image::ImageSource::new(gpu, path.clone())),
        SourceKind::Text { text, font, size, color, bold } => {
            Box::new(Still::new(text::render(gpu, text, font, *size, *color, *bold)))
        }
        SourceKind::Color { color } => Box::new(Still::new(Ok(Frame {
            planes: [None, None],
            mode: Mode::Solid,
            size: (1920.0, 1080.0),
            texture_size: (1920.0, 1080.0),
            color: color.map(|c| c as f32 / 255.0),
        }))),
    }
}

/// A source that never changes after it is created.
struct Still {
    frame: windows::core::Result<Frame>,
    fresh: bool,
}

impl Still {
    fn new(frame: windows::core::Result<Frame>) -> Self {
        Self { frame, fresh: true }
    }
}

impl Source for Still {
    fn poll(&mut self) -> bool {
        std::mem::take(&mut self.fresh)
    }
    fn frame(&self) -> Option<&Frame> {
        self.frame.as_ref().ok()
    }
    fn status(&self) -> Status {
        match &self.frame {
            Ok(_) => Status::Live,
            Err(e) => Status::Waiting(e.message()),
        }
    }
}
