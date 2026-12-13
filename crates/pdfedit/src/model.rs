use std::sync::Arc;

use crate::coords::Frame;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id(pub u32);

/// Kotak di ruang PDF (point). `x`, `y` adalah sudut kiri-bawah.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RectPt {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectPt {
    pub fn moved(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorRgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    Normal,
    Super,
    Sub,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKind {
    None,
    Bullet,
    Number,
}

/// Menentukan apa yang boleh diubah: semuanya, warna dan ukuran saja, atau tidak ada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontStatus {
    Installed,
    EmbeddedOnly,
    Missing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    pub font_family: String,
    pub font_size: f32,
    pub color: ColorRgba,
    pub align: TextAlign,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    /// Kelipatan ukuran huruf.
    pub line_spacing: f32,
    pub char_spacing: f32,
    pub paragraph_spacing: f32,
    /// Persen.
    pub horizontal_scale: f32,
    pub script: Script,
    pub list: ListKind,
}

impl TextStyle {
    pub fn new(font_family: impl Into<String>, font_size: f32) -> Self {
        Self {
            font_family: font_family.into(),
            font_size,
            color: ColorRgba {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            align: TextAlign::Left,
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
            line_spacing: 1.2,
            char_spacing: 0.0,
            paragraph_spacing: 0.0,
            horizontal_scale: 100.0,
            script: Script::Normal,
            list: ListKind::None,
        }
    }
}

/// Potongan `content` berurutan yang gayanya sama; `len` dalam karakter.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub len: usize,
    pub style: TextStyle,
    pub font: FontStatus,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextBlock {
    pub content: String,
    /// Gaya terbanyak di kotak ini.
    pub style: TextStyle,
    pub font: FontStatus,
    pub spans: Vec<Span>,
}

/// Piksel gambar baru, RGB 8 bit; `alpha` satu byte per piksel bila ada tembus pandang.
#[derive(Debug, PartialEq)]
pub struct RawImage {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
    pub alpha: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImageObject {
    /// Nomor objek XObject di file; 0 untuk gambar baru.
    pub key: u32,
    pub flip_h: bool,
    pub flip_v: bool,
    pub crop: Option<RectPt>,
    pub opacity: f32,
    /// Data gambar yang belum ada di file.
    pub fresh: Option<Arc<RawImage>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LinkTarget {
    Uri(String),
    Page(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub target: LinkTarget,
    pub visible_border: bool,
    pub origin: Option<(u32, u16)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ObjectKind {
    Text(TextBlock),
    Image(ImageObject),
    Path,
    Form,
    Link(Link),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColorOp {
    pub operator: String,
    pub operands: Vec<lopdf::Object>,
}

impl From<&lopdf::content::Operation> for ColorOp {
    fn from(op: &lopdf::content::Operation) -> Self {
        Self {
            operator: op.operator.clone(),
            operands: op.operands.clone(),
        }
    }
}

/// Keadaan teks saat operator tampil berjalan; penulis memakainya untuk meneruskan
/// posisi dan gaya.
#[derive(Clone, Debug, PartialEq)]
pub struct TextState {
    /// Nama sumber daya font dan ukuran Tf.
    pub font: Vec<u8>,
    pub size: f32,
    pub char_space: f32,
    /// Tz: 1 = 100%.
    pub scale: f32,
    pub color: ColorRgba,
    pub color_ops: Vec<ColorOp>,
    /// Skala ruang teks ke halaman (x, y).
    pub unit: [f32; 2],
    /// Titik awal teks di halaman.
    pub origin: [f32; 2],
    /// Tidak terputar dan tidak terbalik.
    pub upright: bool,
    /// Tm sama dengan awal baris.
    pub line_start: bool,
}

/// Operator sumber di content stream halaman, atau di dalam Form XObject `form`.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceOp {
    pub form: Option<(u32, u16)>,
    pub index: usize,
    pub state: TextState,
    pub key: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageObject {
    pub id: Id,
    pub bounds: RectPt,
    pub rotation_deg: f32,
    /// Matriks asal dari file.
    pub matrix: [f32; 6],
    /// Kosong untuk objek baru.
    pub source: Vec<SourceOp>,
    pub kind: ObjectKind,
}

/// Urutan `objects` adalah urutan gambar: yang terakhir paling depan.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfPageModel {
    pub page_index: usize,
    pub frame: Frame,
    pub objects: Vec<PageObject>,
}

impl PdfPageModel {
    pub fn width_pt(&self) -> f32 {
        self.frame.view_size().0
    }

    pub fn height_pt(&self) -> f32 {
        self.frame.view_size().1
    }

    pub fn position(&self, id: Id) -> Option<usize> {
        self.objects.iter().position(|o| o.id == id)
    }
}
