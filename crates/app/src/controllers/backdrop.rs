//! Latar akrilik DWM (Windows 11 build 22621 ke atas). Jendela Slint sudah transparan;
//! Theme.glass baru menyala setelah DWM menerima permintaannya, karena tanpa backdrop
//! piksel beralpha 0 tampil hitam.

use std::ffi::c_void;
use std::time::Duration;

use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, Timer, Weak};

use super::dialog::toast::{self, Kind};
use crate::app::{MainWindow, Theme};
use crate::state;

const ATTR_DARK: u32 = 20;
const ATTR_BACKDROP: u32 = 38;
const BACKDROP_NONE: i32 = 1;
const BACKDROP_ACRYLIC: i32 = 3;
const VALUE_SIZE: u32 = 4;

const RETRY: Duration = Duration::from_millis(50);
const RETRIES: u32 = 60;
const RELEASE_DELAY: Duration = Duration::from_millis(120);
const UNAVAILABLE: &str = "Efek kaca tidak tersedia di Windows ini, memakai tampilan solid";

#[repr(C)]
struct Margins {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: isize, attribute: u32, value: *const c_void, size: u32) -> i32;
    fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const Margins) -> i32;
}

pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window.on_dark_changed(move |dark| {
        let Some(window) = weak.upgrade() else { return };
        if !window.global::<Theme>().get_glass() {
            return;
        }
        if let Some(hwnd) = hwnd_of(&window) {
            set_attribute(hwnd, ATTR_DARK, i32::from(dark));
        }
    });
    if state::with(|s| s.settings().glass) {
        engage_soon(window.as_weak(), RETRIES);
    }
}

/// Pilihan di Beranda: kaca menyala atau kembali solid, tanpa restart.
pub fn set(window: &MainWindow, on: bool) {
    if on {
        engage_soon(window.as_weak(), RETRIES);
        return;
    }
    window.global::<Theme>().set_glass(false);
    let Some(hwnd) = hwnd_of(window) else { return };
    // Tema solid digambar dulu, backdrop dilepas sesudahnya supaya tidak berkedip hitam.
    let weak = window.as_weak();
    Timer::single_shot(RELEASE_DELAY, move || {
        let Some(window) = weak.upgrade() else { return };
        if !window.global::<Theme>().get_glass() {
            release(hwnd);
        }
    });
}

// Jendela winit baru ada setelah window.run() mulai, jadi dicoba berkala sampai HWND tersedia.
fn engage_soon(weak: Weak<MainWindow>, left: u32) {
    Timer::single_shot(RETRY, move || {
        let Some(window) = weak.upgrade() else { return };
        let Some(hwnd) = hwnd_of(&window) else {
            if left > 0 {
                engage_soon(weak, left - 1);
            } else {
                toast::show(&window, Kind::Info, UNAVAILABLE);
            }
            return;
        };
        let theme = window.global::<Theme>();
        if engage(hwnd, theme.get_dark()) {
            theme.set_glass(true);
        } else {
            toast::show(&window, Kind::Info, UNAVAILABLE);
        }
    });
}

fn hwnd_of(window: &MainWindow) -> Option<isize> {
    window
        .window()
        .with_winit_window(|w| match w.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
            _ => None,
        })
        .flatten()
}

fn engage(hwnd: isize, dark: bool) -> bool {
    if set_attribute(hwnd, ATTR_BACKDROP, BACKDROP_ACRYLIC) < 0 {
        return false;
    }
    let margins = Margins {
        left: -1,
        right: -1,
        top: -1,
        bottom: -1,
    };
    // SAFETY: hwnd milik jendela ini dan margins hidup selama pemanggilan.
    if unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) } < 0 {
        set_attribute(hwnd, ATTR_BACKDROP, BACKDROP_NONE);
        return false;
    }
    set_attribute(hwnd, ATTR_DARK, i32::from(dark));
    true
}

fn release(hwnd: isize) {
    let margins = Margins {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
    };
    // SAFETY: hwnd milik jendela ini dan margins hidup selama pemanggilan.
    unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) };
    set_attribute(hwnd, ATTR_BACKDROP, BACKDROP_NONE);
}

fn set_attribute(hwnd: isize, attribute: u32, value: i32) -> i32 {
    // SAFETY: pointer menunjuk i32 lokal dan ukurannya sesuai.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            attribute,
            std::ptr::from_ref(&value).cast(),
            VALUE_SIZE,
        )
    }
}
