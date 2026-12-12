mod annots;
mod art;
mod badges;
mod compress;
mod conversion;
mod hits;
mod home;
mod ink;
mod merge;
mod notes;
mod organize;
mod persist;
mod place;
mod prefs;
mod scan_results;
mod scans;
mod searchable;
mod select;
mod split;
mod strips;
mod tabs;
mod undo;

pub use conversion::ConvertJob;
pub use home::{documents, stat, Item, Section};
pub use merge::MergeJob;
pub use organize::Apply;
pub use persist::Job;
pub use place::{Click, Job as RetypeJob};
use prefs::Prefs;
pub use searchable::TextJob;
pub use split::{SplitJob, SplitTarget};
use tabs::Tabs;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use engine::{PageBitmap, PageSize, PageText, Worker};
use slint::{Image, Model, ModelRc, Timer, TimerMode, VecModel};

use crate::app::{BadgeItem, CellItem, CommentItem, MergeRow, OverlayItem, PageItem, ThumbItem};
use crate::find::Find;
use crate::layout::{self, Layout, MARGIN_Y, MAX_SCALE, MIN_SCALE};
use crate::merge::Merger;
use crate::organize::Organizer;
use crate::outline::Outline;
use crate::scans::Scans;
use crate::split::Splitter;
use crate::thumbs::{self, Thumbs};
use crate::tools::draw::{self, Pen, Tool};
use crate::tools::highlight;
use crate::tools::select::Selection;

const MAX_RENDER_WIDTH: f32 = 2400.0;
const KEEP_PAGES: usize = 2;
const RENDER_DELAY: Duration = Duration::from_millis(150);
const KEY_ZOOM: f32 = 1.25;
// 100% = 96 dpi, yaitu 96/72 piksel per point.
const PERCENT_PER_SCALE: f32 = 75.0;

#[derive(Clone, Copy, Default)]
pub struct View {
    pub top: f32,
    pub left: f32,
    pub width: f32,
    pub height: f32,
    pub dpr: f32,
}

#[derive(Clone, Copy)]
enum Fit {
    Width,
    Page,
}

pub struct Update {
    pub total: f32,
    pub width: f32,
    pub scroll_to: Option<(f32, f32)>,
    pub page: i32,
    pub page_count: i32,
    pub zoom_percent: i32,
    pub thumbs_total: f32,
    pub mark: Option<[f32; 4]>,
    pub bar: Option<[f32; 2]>,
    /// Indeks palet anotasi terpilih (-1 di luar palet); None bila tidak ada.
    pub picked: Option<i32>,
    /// Anotasi terpilih adalah goresan: toolbar memakai palet pena.
    pub ink: bool,
    /// Posisi editor komentar (x kiri, y bawah anotasi) di koordinat konten.
    pub note: Option<[f32; 2]>,
    /// Ada perubahan anotasi yang belum disimpan ke file.
    pub dirty: bool,
    /// Kotak tanda tangan terpilih di koordinat konten.
    pub art: Option<[f32; 4]>,
    /// Tanda tangan sedang mengikuti kursor, siap ditempel.
    pub armed: bool,
}

pub struct State {
    worker: Option<Worker>,
    sizes: Vec<PageSize>,
    extent: (f32, f32),
    layout: Layout,
    view: View,
    scale: f32,
    fit: Option<Fit>,
    range: Range<usize>,
    images: HashMap<usize, (u32, Image)>,
    bitmaps: HashMap<usize, (u32, Arc<PageBitmap>)>,
    strips: HashMap<(usize, u32), strips::Strip>,
    strip_want: Vec<(usize, u32)>,
    model: Rc<VecModel<PageItem>>,
    timer: Timer,
    thumbs: Thumbs,
    pub find: Find,
    pub outline: Outline,
    texts: HashMap<usize, Arc<PageText>>,
    asked: HashSet<usize>,
    selection: Selection,
    dragging: bool,
    overlays: Rc<VecModel<OverlayItem>>,
    badges: Rc<VecModel<BadgeItem>>,
    store: annot::Store,
    marker: Option<highlight::Marker>,
    picked: Option<u64>,
    press: Option<(f32, f32)>,
    color: usize,
    edit: Option<notes::Edit>,
    comments: Rc<VecModel<CommentItem>>,
    tool: Tool,
    pen: Option<Pen>,
    erasing: Option<(f32, f32)>,
    ink_color: usize,
    pen_width: usize,
    ink_opacity: u8,
    hl_opacity: u8,
    path: Option<PathBuf>,
    saving: bool,
    job: Option<Job>,
    stamp: annot::Stamp,
    ready: bool,
    drafted: u64,
    scans: Scans,
    tabs: Tabs,
    prefs: Prefs,
    organizer: Option<Organizer>,
    org_cells: Rc<VecModel<CellItem>>,
    applying: Option<Apply>,
    merger: Option<Merger>,
    merge_rows: Rc<VecModel<MergeRow>>,
    splitter: Option<Splitter>,
    squeeze: Option<compress::Squeeze>,
    exporting: bool,
    home: home::Home,
    place: place::Place,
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
            extent: (1.0, 1.0),
            layout: Layout::default(),
            view: View::default(),
            scale: 1.0,
            fit: Some(Fit::Width),
            range: 0..0,
            images: HashMap::new(),
            bitmaps: HashMap::new(),
            strips: HashMap::new(),
            strip_want: Vec::new(),
            model: Rc::new(VecModel::default()),
            timer: Timer::default(),
            thumbs: Thumbs::default(),
            find: Find::default(),
            outline: Outline::default(),
            texts: HashMap::new(),
            asked: HashSet::new(),
            selection: Selection::default(),
            dragging: false,
            overlays: Rc::new(VecModel::default()),
            badges: Rc::new(VecModel::default()),
            store: annot::Store::default(),
            marker: None,
            picked: None,
            press: None,
            color: highlight::DEFAULT,
            edit: None,
            comments: Rc::new(VecModel::default()),
            tool: Tool::Other,
            pen: None,
            erasing: None,
            ink_color: draw::DEFAULT_COLOR,
            pen_width: draw::DEFAULT_WIDTH,
            ink_opacity: 100,
            hl_opacity: 100,
            path: None,
            saving: false,
            job: None,
            stamp: annot::Stamp::default(),
            ready: false,
            drafted: 0,
            scans: Scans::default(),
            tabs: Tabs::default(),
            prefs: Prefs::default(),
            organizer: None,
            org_cells: Rc::new(VecModel::default()),
            applying: None,
            merger: None,
            merge_rows: Rc::new(VecModel::default()),
            splitter: None,
            squeeze: None,
            exporting: false,
            home: home::Home::default(),
            place: place::Place::default(),
        }
    }

    pub fn attach(&mut self, worker: Worker) {
        self.worker = Some(worker);
    }

    pub fn model(&self) -> ModelRc<PageItem> {
        ModelRc::from(Rc::clone(&self.model))
    }

    pub(super) fn request_open(&self, path: PathBuf) {
        if let Some(worker) = &self.worker {
            worker.open(path);
        }
    }

    pub fn open(&mut self, sizes: Vec<PageSize>) -> Update {
        self.extent = layout::extent(&sizes);
        self.sizes = sizes;
        self.thumbs.reset(&self.sizes);
        self.find.clear();
        self.scans.reset();
        self.texts.clear();
        self.asked.clear();
        self.selection.clear();
        self.dragging = false;
        self.overlays.set_vec(Vec::new());
        self.badges.set_vec(Vec::new());
        self.store = annot::Store::default();
        self.picked = None;
        self.edit = None;
        self.pen = None;
        self.erasing = None;
        self.comments.set_vec(Vec::new());
        self.organizer = None;
        self.org_cells.set_vec(Vec::new());
        self.fit = Some(Fit::Width);
        self.images.clear();
        self.bitmaps.clear();
        self.strips.clear();
        self.strip_want.clear();
        self.model.set_vec(Vec::new());
        let view = View {
            top: 0.0,
            left: 0.0,
            ..self.view
        };
        self.scale = self.target_scale(view);
        self.layout = Layout::new(&self.sizes, self.scale, view.width);
        self.settle(view)
    }

    pub fn view_changed(&mut self, view: View) -> Update {
        let moved = (view.width - self.view.width).abs() > 0.5;
        if !self.sizes.is_empty() && (moved || (self.target_scale(view) - self.scale).abs() > 1e-4)
        {
            return self.relayout(view, self.target_scale(view), (0.0, 0.0));
        }
        self.view = view;
        let range = self.layout.visible(view.top, view.height, view.height);
        if range != self.range {
            self.range = range;
            self.rebuild();
            self.request_render();
        } else if self.strips_moved() && !self.timer.running() {
            self.request_render();
        }
        self.steady()
    }

    /// `anchor` adalah titik layar (x, y) yang tetap diam saat zoom.
    pub fn zoom_by(&mut self, factor: f32, anchor: (f32, f32)) -> Update {
        if self.sizes.is_empty() {
            return self.steady();
        }
        self.fit = None;
        let scale = (self.scale * factor).clamp(MIN_SCALE, MAX_SCALE);
        self.relayout(self.view, scale, anchor)
    }

    pub fn zoom_key(&mut self, key: &str) -> Update {
        let center = (self.view.width / 2.0, self.view.height / 2.0);
        match key {
            "in" => self.zoom_by(KEY_ZOOM, center),
            "out" => self.zoom_by(1.0 / KEY_ZOOM, center),
            "fit-width" => self.set_fit(Fit::Width),
            "fit-page" => self.set_fit(Fit::Page),
            _ => self.steady(),
        }
    }

    pub fn thumbs_model(&self) -> ModelRc<ThumbItem> {
        self.thumbs.model()
    }

    pub fn thumbs_view(&mut self, top: f32, height: f32) -> Update {
        if self.thumbs.set_view(top, height) {
            self.request_render();
        }
        self.steady()
    }

    pub fn thumbs_close(&mut self) {
        self.thumbs.close();
    }

    pub fn zoom_click(&mut self, anchor: (f32, f32), out: bool) -> Update {
        let factor = if out { 1.0 / KEY_ZOOM } else { KEY_ZOOM };
        self.zoom_by(factor, anchor)
    }

    pub fn goto_page(&mut self, page: usize) -> Update {
        let Some(slot) = self.layout.slot(page) else {
            return self.steady();
        };
        let max_top = (self.layout.total() - self.view.height).max(0.0);
        let top = (slot.y - MARGIN_Y).clamp(0.0, max_top);
        self.settle(View { top, ..self.view })
    }

    /// Menggeser tampilan sejauh (dx, dy) piksel layar, dibatasi tepi dokumen.
    /// Render mengikuti lewat view_changed, sama seperti gulir roda.
    pub fn scroll_by(&self, dx: f32, dy: f32) -> Update {
        let max_top = (self.layout.total() - self.view.height).max(0.0);
        let max_left = (self.layout.width() - self.view.width).max(0.0);
        let top = (self.view.top + dy).clamp(0.0, max_top);
        let left = (self.view.left + dx).clamp(0.0, max_left);
        Update {
            scroll_to: Some((left, top)),
            ..self.steady()
        }
    }

    pub fn page_rendered(&mut self, page: i32, width: u32, bitmap: Arc<PageBitmap>) {
        let Ok(page) = usize::try_from(page) else {
            return;
        };
        if width == thumbs::WIDTH {
            self.organize_rendered(page, &bitmap);
            self.thumbs.rendered(page, &bitmap);
            return;
        }
        let current = self.images.get(&page).is_some_and(|(w, _)| *w == width);
        if current || !self.range.contains(&page) {
            return;
        }
        let image = self.page_image(page, &bitmap);
        self.bitmaps.insert(page, (width, bitmap));
        self.set_image(page, width, image);
    }

    fn set_image(&mut self, page: usize, width: u32, image: Image) {
        self.images.insert(page, (width, image));
        if !self.range.contains(&page) {
            return;
        }
        if let Some(item) = self.row(page) {
            self.model.set_row_data(page - self.range.start, item);
        }
    }

    fn set_fit(&mut self, fit: Fit) -> Update {
        if self.sizes.is_empty() {
            return self.steady();
        }
        self.fit = Some(fit);
        let scale = self.target_scale(self.view);
        self.relayout(self.view, scale, (0.0, 0.0))
    }

    fn target_scale(&self, view: View) -> f32 {
        let (by_width, by_page) = layout::fit_scales(self.extent, view.width, view.height);
        let scale = match self.fit {
            Some(Fit::Width) => by_width,
            Some(Fit::Page) => by_page,
            None => self.scale,
        };
        scale.clamp(MIN_SCALE, MAX_SCALE)
    }

    fn relayout(&mut self, mut view: View, scale: f32, anchor: (f32, f32)) -> Update {
        let (page, frac) = self.layout.locate(view.top + anchor.1);
        let old_width = self.layout.width();
        self.scale = scale;
        self.layout = Layout::new(&self.sizes, scale, view.width);
        let new_width = self.layout.width();
        let max_top = (self.layout.total() - view.height).max(0.0);
        let max_left = (new_width - view.width).max(0.0);
        view.top = (self.layout.position(page, frac) - anchor.1).clamp(0.0, max_top);
        view.left = if old_width > 0.0 {
            ((view.left + anchor.0) * new_width / old_width - anchor.0).clamp(0.0, max_left)
        } else {
            0.0
        };
        self.settle(view)
    }

    fn settle(&mut self, view: View) -> Update {
        self.view = view;
        self.range = self.layout.visible(view.top, view.height, view.height);
        self.rebuild();
        self.schedule_render();
        Update {
            scroll_to: Some((view.left, view.top)),
            ..self.steady()
        }
    }

    fn steady(&self) -> Update {
        self.sync_tabs();
        let (page, _) = self.layout.locate(self.view.top + self.view.height / 2.0);
        Update {
            total: self.layout.total(),
            width: self.layout.width(),
            scroll_to: None,
            page: page as i32 + 1,
            page_count: self.sizes.len() as i32,
            zoom_percent: (self.scale * PERCENT_PER_SCALE).round() as i32,
            thumbs_total: self.thumbs.total(),
            mark: self.mark(),
            bar: self.bar(),
            picked: self.picked_color(),
            ink: self.picked_is_ink(),
            note: self.editor_at(),
            dirty: self.store.dirty(),
            art: self.picked_art(),
            armed: self.place.armed.is_some(),
        }
    }

    fn rebuild(&mut self) {
        let keep = self.range.start.saturating_sub(KEEP_PAGES)..self.range.end + KEEP_PAGES;
        self.images.retain(|page, _| keep.contains(page));
        self.bitmaps.retain(|page, _| keep.contains(page));
        let selected = self.selected_pages();
        self.texts
            .retain(|page, _| keep.contains(page) || selected.contains(page));
        self.asked
            .retain(|page| keep.contains(page) || selected.contains(page));
        let rows: Vec<PageItem> = self.range.clone().filter_map(|p| self.row(p)).collect();
        self.model.set_vec(rows);
        self.refresh_overlay();
    }

    // Bitmap dengan lebar yang diminta tampil 1:1 (ukuran aslinya): tidak di-resample.
    // Bitmap lama selama zoom diregangkan ke slot sampai render tajam datang.
    fn row(&self, page: usize) -> Option<PageItem> {
        let slot = self.layout.slot(page)?;
        let image = self.images.get(&page);
        let wanted = self.pixel_width(self.snap(slot.w));
        let dpr = self.dpr();
        // Di atas batas lebar render, bitmap lebih kecil dari slot: diregangkan, bukan 1:1.
        let fits = (self.snap(slot.w) * dpr).round() <= MAX_RENDER_WIDTH;
        let (w, h, sharp) = match image {
            Some((width, img)) if *width == wanted && fits => {
                let size = img.size();
                (size.width as f32 / dpr, size.height as f32 / dpr, true)
            }
            _ => (self.snap(slot.w), self.snap(slot.h), false),
        };
        Some(PageItem {
            x: self.snap(slot.x),
            y: self.snap(slot.y),
            w,
            h,
            sharp,
            ready: image.is_some(),
            source: image.map(|(_, img)| img.clone()).unwrap_or_default(),
            strips: self.strip_items(page),
        })
    }

    fn dpr(&self) -> f32 {
        self.view.dpr.max(1.0)
    }

    // Halaman jatuh tepat di piksel fisik supaya Slint tidak me-resample bitmap.
    fn snap(&self, value: f32) -> f32 {
        let dpr = self.dpr();
        (value * dpr).round() / dpr
    }

    // Lebar tepat sama dengan tampilan fisik. Lebar 260 dipakai thumbnail, jadi dihindari.
    fn pixel_width(&self, logical: f32) -> u32 {
        let px = (logical * self.dpr()).round().clamp(1.0, MAX_RENDER_WIDTH) as u32;
        if px == thumbs::WIDTH {
            px + 1
        } else {
            px
        }
    }

    // Selama zoom berjalan, bitmap lama diskalakan; render tajam menunggu zoom berhenti.
    fn schedule_render(&self) {
        self.timer.start(TimerMode::SingleShot, RENDER_DELAY, || {
            with(|s| s.request_render());
        });
    }

    fn request_render(&mut self) {
        self.scan_follow();
        self.request_texts();
        let center = self.view.top + self.view.height / 2.0;
        let mut pages: Vec<(f32, i32, u32)> = self
            .range
            .clone()
            .filter_map(|p| {
                let slot = self.layout.slot(p)?;
                let width = self.page_width(p)?;
                Some(((slot.y + slot.h / 2.0 - center).abs(), p as i32, width))
            })
            .collect();
        pages.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut wanted = self.organize_wanted();
        wanted.extend(pages.into_iter().map(|(_, p, w)| (p, w)));
        wanted.extend(self.thumbs.wanted());
        let strips = self.strip_tasks();
        if let (Some(worker), false) = (&self.worker, wanted.is_empty() && strips.is_empty()) {
            worker.render_strips(strips, wanted);
        }
    }
}
