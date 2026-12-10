/// Jari-jari penghapus di layar, piksel logis.
/// Cincin kursor di page-list.slint (24 px) memakai ukuran yang sama.
pub const RADIUS: f32 = 12.0;

/// Titik dari `from` ke `to` (koordinat layar), berjarak paling jauh setengah jari-jari,
/// supaya goresan tidak terlewat saat mouse bergerak cepat.
pub fn samples(from: (f32, f32), to: (f32, f32)) -> impl Iterator<Item = (f32, f32)> {
    let steps = ((to.0 - from.0).hypot(to.1 - from.1) / (RADIUS / 2.0))
        .ceil()
        .max(1.0) as usize;
    (0..=steps).map(move |i| {
        let t = i as f32 / steps as f32;
        (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
    })
}
