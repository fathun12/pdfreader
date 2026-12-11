//! Penulis ZIP minimal untuk DOCX, XLSX, dan PPTX: tanpa ZIP64, berkas ditulis berurutan.

use std::borrow::Cow;
use std::io::Write;

use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};

use crate::Error;

// 1 Januari 1980, tanggal terkecil yang sah di ZIP.
const DOS_DATE: u16 = 0x0021;

struct Entry {
    name: String,
    method: u16,
    crc: u32,
    packed: u32,
    size: u32,
    offset: u32,
}

pub struct ZipWriter<W: Write> {
    out: W,
    entries: Vec<Entry>,
    written: u64,
}

fn to_u32(n: usize) -> Result<u32, Error> {
    u32::try_from(n).map_err(|_| Error::TooBig)
}

fn to_u16(n: usize) -> Result<u16, Error> {
    u16::try_from(n).map_err(|_| Error::TooBig)
}

impl<W: Write> ZipWriter<W> {
    pub fn new(out: W) -> Self {
        Self {
            out,
            entries: Vec::new(),
            written: 0,
        }
    }

    /// `deflate` false menyimpan apa adanya (untuk JPEG yang sudah terkompresi).
    pub fn add(&mut self, name: &str, data: &[u8], deflate: bool) -> Result<(), Error> {
        let mut crc = Crc::new();
        crc.update(data);
        let body: Cow<[u8]> = if deflate {
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(data)?;
            Cow::Owned(encoder.finish()?)
        } else {
            Cow::Borrowed(data)
        };
        let entry = Entry {
            name: name.to_string(),
            method: if deflate { 8 } else { 0 },
            crc: crc.sum(),
            packed: to_u32(body.len())?,
            size: to_u32(data.len())?,
            offset: u32::try_from(self.written).map_err(|_| Error::TooBig)?,
        };
        let mut head = Vec::with_capacity(30 + name.len());
        head.extend_from_slice(&0x0403_4b50_u32.to_le_bytes());
        head.extend_from_slice(&20_u16.to_le_bytes());
        head.extend_from_slice(&0_u16.to_le_bytes());
        head.extend_from_slice(&entry.method.to_le_bytes());
        head.extend_from_slice(&0_u16.to_le_bytes());
        head.extend_from_slice(&DOS_DATE.to_le_bytes());
        head.extend_from_slice(&entry.crc.to_le_bytes());
        head.extend_from_slice(&entry.packed.to_le_bytes());
        head.extend_from_slice(&entry.size.to_le_bytes());
        head.extend_from_slice(&to_u16(name.len())?.to_le_bytes());
        head.extend_from_slice(&0_u16.to_le_bytes());
        head.extend_from_slice(name.as_bytes());
        self.put(&head)?;
        self.put(&body)?;
        self.entries.push(entry);
        Ok(())
    }

    pub fn finish(mut self) -> Result<(), Error> {
        let start = u32::try_from(self.written).map_err(|_| Error::TooBig)?;
        let count = to_u16(self.entries.len())?;
        let mut dir = Vec::new();
        for e in &self.entries {
            dir.extend_from_slice(&0x0201_4b50_u32.to_le_bytes());
            dir.extend_from_slice(&20_u16.to_le_bytes());
            dir.extend_from_slice(&20_u16.to_le_bytes());
            dir.extend_from_slice(&0_u16.to_le_bytes());
            dir.extend_from_slice(&e.method.to_le_bytes());
            dir.extend_from_slice(&0_u16.to_le_bytes());
            dir.extend_from_slice(&DOS_DATE.to_le_bytes());
            dir.extend_from_slice(&e.crc.to_le_bytes());
            dir.extend_from_slice(&e.packed.to_le_bytes());
            dir.extend_from_slice(&e.size.to_le_bytes());
            dir.extend_from_slice(&to_u16(e.name.len())?.to_le_bytes());
            // extra, komentar, nomor disk, atribut internal dan eksternal
            dir.extend_from_slice(&[0; 12]);
            dir.extend_from_slice(&e.offset.to_le_bytes());
            dir.extend_from_slice(e.name.as_bytes());
        }
        let size = to_u32(dir.len())?;
        dir.extend_from_slice(&0x0605_4b50_u32.to_le_bytes());
        dir.extend_from_slice(&[0; 4]);
        dir.extend_from_slice(&count.to_le_bytes());
        dir.extend_from_slice(&count.to_le_bytes());
        dir.extend_from_slice(&size.to_le_bytes());
        dir.extend_from_slice(&start.to_le_bytes());
        dir.extend_from_slice(&0_u16.to_le_bytes());
        self.put(&dir)?;
        self.out.flush()?;
        Ok(())
    }

    fn put(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.out.write_all(bytes)?;
        self.written += bytes.len() as u64;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use flate2::read::DeflateDecoder;

    use super::*;

    #[test]
    fn entries_can_be_read_back() {
        let mut bytes = Vec::new();
        let mut zip = ZipWriter::new(&mut bytes);
        zip.add("a.txt", b"hello hello hello hello", true).unwrap();
        zip.add("b.bin", b"xyz", false).unwrap();
        zip.finish().unwrap();
        let end = bytes.len() - 22;
        assert_eq!(&bytes[end..end + 4], &0x0605_4b50_u32.to_le_bytes());
        assert_eq!(&bytes[end + 10..end + 12], &2_u16.to_le_bytes());
        let packed = u32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]) as usize;
        let mut plain = String::new();
        DeflateDecoder::new(&bytes[35..35 + packed])
            .read_to_string(&mut plain)
            .unwrap();
        assert_eq!(plain, "hello hello hello hello");
    }
}
