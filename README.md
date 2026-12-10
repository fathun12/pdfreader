# PDF Reader

PDF reader ringan untuk Windows dengan anotasi (sorot, garis bawah, catatan, gambar) dan OCR untuk PDF hasil scan (Latin dan Arab).

- Anotasi disimpan sebagai anotasi PDF standar, terbaca di Acrobat, Edge, dan reader lain.
- OCR berjalan di komputer sendiri. Tidak ada dokumen yang dikirim ke mana pun.
- Tab, tema terang dan gelap, pencarian, thumbnail, daftar isi, undo dan redo, pemulihan draft.

## Pasang

- Installer: jalankan `pdfreader-setup-<versi>.exe`.
- Portable: ekstrak zip, jalankan `pdfreader.exe` (`pdfium.dll` harus satu folder dengannya).

Butuh Windows 10 versi 1803 atau lebih baru (64-bit).

## OCR

Model OCR tidak ikut di paket. Saat OCR dijalankan pertama kali, aplikasi menawarkan unduhan sekali (puluhan MB) ke `%LOCALAPPDATA%\pdfreader\pack`, memakai `curl.exe` dan `tar.exe` bawaan Windows. Hanya unduhan itu yang memakai internet.

## Pintasan

| Pintasan | Fungsi |
|---|---|
| Ctrl+O | Buka file (atau seret file PDF ke jendela) |
| Ctrl+S / Ctrl+Shift+S | Simpan / Simpan sebagai |
| Ctrl+Z / Ctrl+Y | Urungkan / Ulangi |
| Ctrl+F | Cari |
| Ctrl+W / Ctrl+Tab | Tutup tab / Pindah tab |
| Ctrl+C | Salin teks terpilih |
| Ctrl+scroll, Ctrl+plus, Ctrl+minus | Zoom |
| Ctrl+0 / Ctrl+9 | Lebar halaman / Satu halaman |
| Esc / Delete | Lepas pilihan / Hapus anotasi terpilih |

## Lisensi pihak ketiga

Lihat [THIRD-PARTY.md](THIRD-PARTY.md). Antarmuka dibuat dengan [Slint](https://slint.dev).