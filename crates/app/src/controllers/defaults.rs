#![allow(non_snake_case, dead_code)]

use std::ffi::c_void;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use slint::ComponentHandle;
use windows::core::{interface, w, IUnknown, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND};
use windows::Win32::System::Com::{
    CLSIDFromString, CoAllowSetForegroundWindow, CoCreateInstance, CoInitializeEx, CoUninitialize,
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Registry::{
    RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsWindow, IsWindowVisible};

use super::dialog;
use super::dialog::toast::{self, Kind};
use crate::app::{MainWindow, SettingsState};

const EXTENSION: &str = ".pdf";
const PAGE: &str = "ms-settings:defaultapps?registeredAppUser=PdfReader";
const OPEN_WITH_FLAGS: i32 = 0x2004;
const CANCELLED: HRESULT = HRESULT(0x8007_04C7_u32 as i32);
const PROG_ID_PREFIX: &str = "PdfReader";
const APP_ID: &str = "Applications\\pdfreader.exe";
const WATCH_EVERY: Duration = Duration::from_secs(3);
const BLOCKING: Duration = Duration::from_millis(1500);
const POLL: Duration = Duration::from_millis(50);
const FIND_TRIES: u32 = 60;
const AWAY_TRIES: u32 = 4;
const DWMWA_CLOAKED: u32 = 14;

#[interface("6A283FE2-ECFA-4599-91C4-E80957137B26")]
unsafe trait IOpenWithLauncher: IUnknown {
    unsafe fn Launch(&self, parent: HWND, path: PCWSTR, flags: i32) -> HRESULT;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmGetWindowAttribute(
        hwnd: *mut c_void,
        attribute: u32,
        value: *mut c_void,
        size: u32,
    ) -> i32;
}

thread_local! {
    static WATCH: slint::Timer = slint::Timer::default();
}

fn registry_text(root: HKEY, key: PCWSTR, name: PCWSTR) -> Option<Vec<u16>> {
    let mut buffer = [0u16; 128];
    let mut bytes = (buffer.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            root,
            key,
            name,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast::<c_void>()),
            Some(&mut bytes as *mut u32),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let units = (bytes as usize / 2).saturating_sub(1).min(buffer.len());
    Some(buffer[..units].to_vec())
}

fn launcher_clsid() -> Option<GUID> {
    let mut text = registry_text(
        HKEY_LOCAL_MACHINE,
        w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\OpenWith"),
        w!("OpenWithLauncher"),
    )?;
    text.push(0);
    unsafe { CLSIDFromString(PCWSTR::from_raw(text.as_ptr())).ok() }
}

fn is_default() -> bool {
    let key =
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.pdf\\UserChoice");
    let Some(text) = registry_text(HKEY_CURRENT_USER, key, w!("ProgId")) else {
        return false;
    };
    let id = String::from_utf16_lossy(&text);
    id.starts_with(PROG_ID_PREFIX) || id.eq_ignore_ascii_case(APP_ID)
}

unsafe fn launch(clsid: &GUID, parent: HWND, path: &[u16]) -> bool {
    let created: windows::core::Result<IOpenWithLauncher> =
        CoCreateInstance(clsid, None, CLSCTX_LOCAL_SERVER);
    let Ok(launcher) = created else {
        return false;
    };
    let _ = CoAllowSetForegroundWindow(&launcher, None);
    let result = launcher.Launch(parent, PCWSTR::from_raw(path.as_ptr()), OPEN_WITH_FLAGS);
    result.is_ok() || result == CANCELLED
}

fn show_dialog(parent: usize) -> bool {
    let Some(clsid) = launcher_clsid() else {
        return false;
    };
    let path: Vec<u16> = EXTENSION.encode_utf16().chain(Some(0)).collect();
    let parent = HWND(parent as *mut c_void);
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return false;
        }
        let shown = launch(&clsid, parent, &path);
        CoUninitialize();
        shown
    }
}

fn foreground() -> usize {
    unsafe { GetForegroundWindow() }.0 as usize
}

fn cloaked(window: HWND) -> bool {
    let mut value: u32 = 0;
    let status = unsafe {
        DwmGetWindowAttribute(
            window.0,
            DWMWA_CLOAKED,
            (&mut value as *mut u32).cast::<c_void>(),
            4,
        )
    };
    status >= 0 && value != 0
}

fn closed(id: usize) -> bool {
    let window = HWND(id as *mut c_void);
    unsafe {
        !IsWindow(Some(window)).as_bool() || !IsWindowVisible(window).as_bool() || cloaked(window)
    }
}

fn watch_dialog(parent: usize) {
    let mut dialog = 0;
    for _ in 0..FIND_TRIES {
        let front = foreground();
        if front != 0 && front != parent {
            dialog = front;
            break;
        }
        thread::sleep(POLL);
    }
    if dialog == 0 {
        return;
    }
    let mut away = 0;
    while away < AWAY_TRIES {
        thread::sleep(POLL);
        if closed(dialog) {
            return;
        }
        if foreground() == dialog {
            away = 0;
        } else {
            away += 1;
        }
    }
}

fn open_page(window: &MainWindow) {
    let opened = Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", PAGE])
        .spawn()
        .is_ok();
    if !opened {
        dialog::confirm::tell(
            window,
            "Pengaturan Windows",
            "Halaman aplikasi bawaan tidak bisa dibuka",
        );
    }
}

fn refresh(window: &MainWindow) {
    window
        .global::<SettingsState>()
        .set_is_default(is_default());
}

fn finish(window: &MainWindow, shown: bool) {
    let state = window.global::<SettingsState>();
    let was = state.get_is_default();
    state.set_dialog_open(false);
    if !shown {
        open_page(window);
    }
    refresh(window);
    if !was && state.get_is_default() {
        toast::show(
            window,
            Kind::Ok,
            "PDF Reader kini menjadi aplikasi PDF bawaan",
        );
    }
}

fn watch(window: &MainWindow) {
    let weak = window.as_weak();
    WATCH.with(|timer| {
        timer.start(slint::TimerMode::Repeated, WATCH_EVERY, move || {
            if let Some(window) = weak.upgrade() {
                refresh(&window);
            }
        });
    });
}

pub fn wire(window: &MainWindow) {
    refresh(window);
    let weak = window.as_weak();
    window
        .global::<SettingsState>()
        .on_default_app_open(move || {
            let Some(window) = weak.upgrade() else { return };
            let state = window.global::<SettingsState>();
            if state.get_dialog_open() {
                return;
            }
            state.set_dialog_open(true);
            let parent = foreground();
            let weak = weak.clone();
            thread::spawn(move || {
                let started = Instant::now();
                let shown = show_dialog(parent);
                if shown && started.elapsed() < BLOCKING {
                    watch_dialog(parent);
                }
                let _ = weak.upgrade_in_event_loop(move |window| finish(&window, shown));
            });
        });
    watch(window);
}
