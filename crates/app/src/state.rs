use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use engine::{PageBitmap, PageSize, Worker};
use slint::{Image, Model, ModelRc, VecModel};

use crate::app::PageItem;
use crate::bridge;
use crate::layout::Layout;

const RENDER_STEP: f32 = 64.0;
const MAX_RENDER_WIDTH: f32 = 2400.0;
const KEEP_PAGES: usize = 2;

#[derive(Clone, Copy, Default)]
pub struct View {
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub dpr: f32,
}

pub struct Update {
    pub total: f32,
    pub scroll_to: Option<f32>,
}

pub struct State {
    worker: Option<Worker>,
    sizes: Vec<PageSize>,
    layout: Layout,
    view: View,
    range: Range<usize>,
    images: HashMap<usize, (u32, Image)>,
    model: Rc<VecModel<PageItem>>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::new());
}

/// Hanya dari UI thread. Jangan memanggil setter window di dalam `f`.
pub fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

impl State {
    fn new() -> Self {
        Self {
            worker: None,
            sizes: Vec::new(),
            layout: Layout::default(),
            view: View::default(),
            range: 0..0,
            images: HashMap::new(),
            model: Rc::new(VecModel::default()),
        }
    }

    pub fn attach(&mut self, worker: Worker) {
        self.worker = Some(worker);
    }

    pub fn model(&self) -> ModelRc<PageItem> {
        ModelRc::from(Rc::clone(&self.model))
    }

    pub fn open_file(&self, path: PathBuf) {
        if let Some(worker) = &self.worker {
            worker.open(path);
        }
    }

    pub fn open(&mut self, sizes: Vec<PageSize>) -> Update {
        self.sizes = sizes;
        self.images.clear();
        self.range = 0..0;
        self.model.set_vec(Vec::new());
        self.view.top = 0.0;
        self.layout = Layout::new(&self.sizes, self.view.width);
        let mut update = self.view_changed(self.view);
        update.scroll_to = Some(0.0);
        update
    }

    pub fn view_changed(&mut self, mut view: View) -> Update {
        let relaid = (view.width - self.view.width).abs() > 0.5;
        let mut scroll_to = None;
        if relaid {
            let old_total = self.layout.total();
            self.layout = Layout::new(&self.sizes, view.width);
            if old_total > 0.0 {
                view.top *= self.layout.total() / old_total;
                scroll_to = Some(view.top);
            }
        }
        let range = self.layout.visible(view.top, view.height, view.height);
        let changed = relaid || range != self.range;
        self.view = view;
        if changed {
            self.range = range;
            self.rebuild();
            self.request_render();
        }
        Update {
            total: self.layout.total(),
            scroll_to,
        }
    }

    pub fn page_rendered(&mut self, page: i32, width: u32, bitmap: &PageBitmap) {
        let Ok(page) = usize::try_from(page) else {
            return;
        };
        let current = self.images.get(&page).is_some_and(|(w, _)| *w == width);
        if current || !self.range.contains(&page) {
            return;
        }
        self.images.insert(page, (width, bridge::to_image(bitmap)));
        if let Some(item) = self.row(page) {
            self.model.set_row_data(page - self.range.start, item);
        }
    }

    fn rebuild(&mut self) {
        let keep = self.range.start.saturating_sub(KEEP_PAGES)..self.range.end + KEEP_PAGES;
        self.images.retain(|page, _| keep.contains(page));
        let rows: Vec<PageItem> = self.range.clone().filter_map(|p| self.row(p)).collect();
        self.model.set_vec(rows);
    }

    fn row(&self, page: usize) -> Option<PageItem> {
        let slot = self.layout.slot(page)?;
        let image = self.images.get(&page).map(|(_, image)| image.clone());
        Some(PageItem {
            x: slot.x,
            y: slot.y,
            w: slot.w,
            h: slot.h,
            ready: image.is_some(),
            source: image.unwrap_or_default(),
        })
    }

    fn request_render(&self) {
        let center = self.view.top + self.view.height / 2.0;
        let dpr = self.view.dpr.max(1.0);
        let mut pages: Vec<(f32, i32, u32)> = self
            .range
            .clone()
            .filter_map(|p| {
                let slot = self.layout.slot(p)?;
                let width = ((slot.w * dpr / RENDER_STEP).ceil() * RENDER_STEP)
                    .min(MAX_RENDER_WIDTH) as u32;
                Some(((slot.y + slot.h / 2.0 - center).abs(), p as i32, width))
            })
            .collect();
        pages.sort_by(|a, b| a.0.total_cmp(&b.0));
        if let (Some(worker), false) = (&self.worker, pages.is_empty()) {
            worker.render(pages.into_iter().map(|(_, p, w)| (p, w)).collect());
        }
    }
}