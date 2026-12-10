use std::fs;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::cache::file_key;
use crate::error::Error;
use crate::model_pack::{local_dir, missing};
use crate::source::{BYTES, SHA256, URL};

const NO_WINDOW: u32 = 0x0800_0000;
const POLL: Duration = Duration::from_millis(250);

/// Mengunduh OCR pack lalu memasangnya di folder data pengguna.
/// `on_progress` menerima (byte diterima, byte total).
pub fn install(on_progress: impl Fn(u64, u64)) -> Result<(), Error> {
    if BYTES == 0 {
        return Err(Error::Download("alamat unduhan belum diatur".into()));
    }
    let root = local_dir();
    let base = root
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| Error::Download("folder tujuan tidak valid".into()))?;
    fs::create_dir_all(&base)?;
    let zip = base.join("ocr-pack.zip.part");
    let fresh = base.join("pack.new");
    let result = unpack(&root, &zip, &fresh, &on_progress);
    let _ = fs::remove_file(&zip);
    let _ = fs::remove_dir_all(&fresh);
    result
}

fn unpack(
    root: &Path,
    zip: &Path,
    fresh: &Path,
    on_progress: &impl Fn(u64, u64),
) -> Result<(), Error> {
    let _ = fs::remove_file(zip);
    let _ = fs::remove_dir_all(fresh);
    download(zip, on_progress)?;
    verify(zip)?;
    fs::create_dir_all(fresh)?;
    extract(zip, fresh)?;
    if !missing(fresh).is_empty() {
        return Err(Error::Download("isi paket tidak lengkap".into()));
    }
    let _ = fs::remove_dir_all(root);
    fs::rename(fresh, root)?;
    Ok(())
}

fn download(zip: &Path, on_progress: &impl Fn(u64, u64)) -> Result<(), Error> {
    let mut child = system_tool("curl.exe")
        .args(["-L", "--fail", "--silent", "--show-error"])
        .args(["--retry", "5", "--retry-all-errors", "-C", "-", "-o"])
        .arg(zip)
        .arg(URL)
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Download(format!("curl.exe tidak bisa dijalankan: {e}")))?;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        let got = fs::metadata(zip).map_or(0, |m| m.len());
        on_progress(got, BYTES);
        thread::sleep(POLL);
    };
    if status.success() {
        on_progress(BYTES, BYTES);
        return Ok(());
    }
    let mut why = String::new();
    if let Some(mut err) = child.stderr.take() {
        let _ = err.read_to_string(&mut why);
    }
    Err(Error::Download(why.trim().to_string()))
}

fn verify(zip: &Path) -> Result<(), Error> {
    let size = fs::metadata(zip)?.len();
    let hash = file_key(zip)?;
    if size != BYTES || !hash.eq_ignore_ascii_case(SHA256) {
        return Err(Error::Download(
            "file unduhan rusak atau tidak cocok".into(),
        ));
    }
    Ok(())
}

fn extract(zip: &Path, into: &Path) -> Result<(), Error> {
    let status = system_tool("tar.exe")
        .arg("-xf")
        .arg(zip)
        .arg("-C")
        .arg(into)
        .status()
        .map_err(|e| Error::Download(format!("tar.exe tidak bisa dijalankan: {e}")))?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::Download("gagal membuka paket".into()))
    }
}

// Alat dari System32, bukan dari PATH. Handle standar dinullkan karena aplikasi
// berjalan tanpa konsol.
fn system_tool(name: &str) -> Command {
    let windows =
        std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let mut command = Command::new(windows.join("System32").join(name));
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .creation_flags(NO_WINDOW);
    command
}
