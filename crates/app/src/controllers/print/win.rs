//! Dialog dan perangkat cetak Windows (GDI). Hanya dipakai dari thread kerja, bukan thread UI.

use std::ffi::c_void;
use std::mem::{size_of, zeroed};

use engine::PageBitmap;
use windows_sys::Win32::Foundation::GlobalFree;
use windows_sys::Win32::Graphics::Gdi::{
    DeleteDC, GetDeviceCaps, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HDC,
    HORZRES, LOGPIXELSX, SRCCOPY, VERTRES,
};
use windows_sys::Win32::Storage::Xps::{AbortDoc, EndDoc, EndPage, StartDocW, StartPage, DOCINFOW};
use windows_sys::Win32::UI::Controls::Dialogs::{
    PrintDlgW, PD_NOSELECTION, PD_PAGENUMS, PD_RETURNDC, PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

/// Printer pilihan pengguna beserta rentang halamannya (dari 1, urut naik).
pub struct Choice {
    pub printer: Printer,
    pub from: i32,
    pub to: i32,
}

pub struct Printer {
    dc: HDC,
}

/// Jendela yang sedang aktif, diambil di thread UI sebagai induk dialog.
pub fn owner() -> usize {
    // SAFETY: fungsi tanpa argumen.
    unsafe { GetForegroundWindow() as usize }
}

/// None bila dialog dibatalkan atau gagal.
pub fn ask(owner: usize, pages: i32) -> Option<Choice> {
    let last = u16::try_from(pages).unwrap_or(u16::MAX).max(1);
    // SAFETY: PRINTDLGW struktur C; nol berarti "tidak diisi" untuk semua fieldnya.
    let mut dlg: PRINTDLGW = unsafe { zeroed() };
    dlg.lStructSize = size_of::<PRINTDLGW>() as u32;
    dlg.hwndOwner = owner as _;
    dlg.Flags = PD_RETURNDC | PD_USEDEVMODECOPIESANDCOLLATE | PD_NOSELECTION;
    dlg.nMinPage = 1;
    dlg.nMaxPage = last;
    dlg.nFromPage = 1;
    dlg.nToPage = last;
    dlg.nCopies = 1;
    // SAFETY: dlg hidup selama pemanggilan dan ukurannya sudah diisi.
    let accepted = unsafe { PrintDlgW(&mut dlg) } != 0;
    let printer = Printer { dc: dlg.hDC };
    // SAFETY: setelah dialog ditutup kedua memori ini menjadi milik pemanggil.
    unsafe {
        if dlg.hDevMode as usize != 0 {
            GlobalFree(dlg.hDevMode);
        }
        if dlg.hDevNames as usize != 0 {
            GlobalFree(dlg.hDevNames);
        }
    }
    if !accepted || printer.dc as usize == 0 {
        return None;
    }
    let (from, to) = if dlg.Flags & PD_PAGENUMS != 0 {
        (i32::from(dlg.nFromPage), i32::from(dlg.nToPage))
    } else {
        (1, pages)
    };
    let (from, to) = (from.max(1), to.min(pages));
    (from <= to).then_some(Choice { printer, from, to })
}

impl Printer {
    /// Lebar dan tinggi area cetak dalam piksel perangkat, dan resolusi horizontalnya (dpi).
    pub fn area(&self) -> (u32, u32, u32) {
        // SAFETY: dc milik kita dan masih hidup.
        let (w, h, dpi) = unsafe {
            (
                GetDeviceCaps(self.dc, HORZRES as i32),
                GetDeviceCaps(self.dc, VERTRES as i32),
                GetDeviceCaps(self.dc, LOGPIXELSX as i32),
            )
        };
        (w.max(1) as u32, h.max(1) as u32, dpi.max(1) as u32)
    }

    pub fn begin(&self, name: &str) -> bool {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: nol sah untuk DOCINFOW; wide hidup sampai StartDocW kembali.
        let mut info: DOCINFOW = unsafe { zeroed() };
        info.cbSize = size_of::<DOCINFOW>() as i32;
        info.lpszDocName = wide.as_ptr();
        // SAFETY: info valid selama pemanggilan.
        unsafe { StartDocW(self.dc, &info) > 0 }
    }

    pub fn start_page(&self) -> bool {
        // SAFETY: dc milik kita.
        unsafe { StartPage(self.dc) > 0 }
    }

    pub fn end_page(&self) -> bool {
        // SAFETY: dc milik kita.
        unsafe { EndPage(self.dc) > 0 }
    }

    pub fn finish(&self) {
        // SAFETY: dc milik kita.
        unsafe { EndDoc(self.dc) };
    }

    pub fn abort(&self) {
        // SAFETY: dc milik kita.
        unsafe { AbortDoc(self.dc) };
    }

    /// Menaruh halaman di tengah area cetak. False bila Windows menolak.
    pub fn draw(&self, bitmap: PageBitmap) -> bool {
        let (w, h) = (bitmap.width as usize, bitmap.height as usize);
        if w == 0 || h == 0 {
            return false;
        }
        let (area_w, area_h, _) = self.area();
        let scale = (area_w as f32 / w as f32).min(area_h as f32 / h as f32);
        let (out_w, out_h) = ((w as f32 * scale) as i32, (h as f32 * scale) as i32);
        let (x, y) = ((area_w as i32 - out_w) / 2, (area_h as i32 - out_h) / 2);
        // DIB dari bawah ke atas dan urutan BGR: bentuk yang diterima semua driver.
        let mut dib = Vec::with_capacity(bitmap.rgba.len());
        for row in bitmap.rgba.chunks_exact(w * 4).rev() {
            for p in row.as_chunks::<4>().0 {
                dib.extend_from_slice(&[p[2], p[1], p[0], 255]);
            }
        }
        // SAFETY: nol sah untuk BITMAPINFO; field yang dipakai diisi di bawah.
        let mut info: BITMAPINFO = unsafe { zeroed() };
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: h as i32,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: 0,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        // SAFETY: dib berisi w x h piksel 32 bit sesuai info; dc milik kita.
        let lines = unsafe {
            StretchDIBits(
                self.dc,
                x,
                y,
                out_w,
                out_h,
                0,
                0,
                w as i32,
                h as i32,
                dib.as_ptr().cast::<c_void>(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            )
        };
        lines > 0
    }
}

impl Drop for Printer {
    fn drop(&mut self) {
        if self.dc as usize != 0 {
            // SAFETY: dc dibuat dialog cetak untuk kita dan dilepas sekali di sini.
            unsafe { DeleteDC(self.dc) };
        }
    }
}
