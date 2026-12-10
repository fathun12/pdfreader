# PDF Reader

PDF reader ringan untuk Windows dengan anotasi (sorot, garis bawah, catatan, gambar) dan OCR untuk PDF hasil scan (Latin dan Arab).

- Anotasi disimpan sebagai anotasi PDF standar, terbaca di Acrobat, Edge, dan reader lain.
- OCR berjalan di komputer sendiri. Tidak ada dokumen yang dikirim ke mana pun.
- Tab, tema terang dan gelap, pencarian, thumbnail, daftar isi, undo dan redo, pemulihan draft.
- Edit halaman: urutkan, putar, hapus, gabung, pecah, ekstrak, kompres.

## Pasang

Unduh dari halaman [Releases](../../releases):

- Installer: jalankan `pdfreader-setup-<versi>.exe`.
- Portable: ekstrak zip, jalankan `pdfreader.exe` (`pdfium.dll` harus satu folder dengannya).

Butuh Windows 10 versi 1803 atau lebih baru (64-bit).

## OCR

Model OCR ikut di paket (folder `models` dan `onnxruntime.dll` di samping `pdfreader.exe`). Tidak ada yang perlu diunduh. OCR berjalan di komputer sendiri dan tidak ada dokumen yang dikirim ke mana pun. Pada versi portable, jangan pisahkan folder `models` dari exe.

## Pintasan

| Pintasan | Fungsi |
|---|---|
| Ctrl+O | Buka file (atau seret file PDF ke jendela) |
| Ctrl+S / Ctrl+Shift+S | Simpan / Simpan sebagai |
| Ctrl+Z / Ctrl+Y | Urungkan / Ulangi |
| Ctrl+F | Cari |
| Ctrl+K | Palet perintah |
| Ctrl+W / Ctrl+Tab | Tutup tab / Pindah tab |
| Ctrl+C | Salin teks terpilih |
| Ctrl+scroll, Ctrl+plus, Ctrl+minus | Zoom |
| Ctrl+0 / Ctrl+9 | Lebar halaman / Satu halaman |
| Esc / Delete | Lepas pilihan / Hapus anotasi terpilih |

## Lisensi pihak ketiga

Lihat [THIRD-PARTY.md](THIRD-PARTY.md).

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)