#![allow(non_snake_case, dead_code)]

use std::ffi::c_void;
use std::process::Command;

use slint::ComponentHandle;
use windows::core::{interface, w, IUnknown, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND};
use windows::Win32::System::Com::{
    CLSIDFromString, CoAllowSetForegroundWindow, CoCreateInstance, CoInitializeEx, CoUninitialize,
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use super::dialog;
use crate::app::{MainWindow, SettingsState};

const EXTENSION: &str = ".pdf";
const PAGE: &str = "ms-settings:defaultapps?registeredAppUser=PdfReader";
const OPEN_WITH_FLAGS: i32 = 0x2004;
const CANCELLED: HRESULT = HRESULT(0x8007_04C7_u32 as i32);

#[interface("6A283FE2-ECFA-4599-91C4-E80957137B26")]
unsafe trait IOpenWithLauncher: IUnknown {
    unsafe fn Launch(&self, parent: HWND, path: PCWSTR, flags: i32) -> HRESULT;
}

fn launcher_clsid() -> Option<GUID> {
    let mut buffer = [0u16; 64];
    let mut bytes = (buffer.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\OpenWith"),
            w!("OpenWithLauncher"),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast::<c_void>()),
            Some(&mut bytes as *mut u32),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    unsafe { CLSIDFromString(PCWSTR::from_raw(buffer.as_ptr())).ok() }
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

pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window
        .global::<SettingsState>()
        .on_default_app_open(move || {
            let parent = unsafe { GetForegroundWindow() }.0 as usize;
            let weak = weak.clone();
            std::thread::spawn(move || {
                if show_dialog(parent) {
                    return;
                }
                let _ = weak.upgrade_in_event_loop(|window| open_page(&window));
            });
        });
}
