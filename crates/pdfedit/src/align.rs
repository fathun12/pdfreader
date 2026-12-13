use crate::model::RectPt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

pub const EDGES: [Edge; 6] = [
    Edge::Left,
    Edge::Center,
    Edge::Right,
    Edge::Top,
    Edge::Middle,
    Edge::Bottom,
];

/// Geseran tiap kotak (kotak sumbu-lurus di ruang halaman) agar rata ke sisi gabungannya.
pub fn shifts(boxes: &[RectPt], edge: Edge) -> Vec<[f32; 2]> {
    let left = boxes.iter().map(|r| r.x).fold(f32::INFINITY, f32::min);
    let right = boxes
        .iter()
        .map(|r| r.x + r.w)
        .fold(f32::NEG_INFINITY, f32::max);
    let low = boxes.iter().map(|r| r.y).fold(f32::INFINITY, f32::min);
    let high = boxes
        .iter()
        .map(|r| r.y + r.h)
        .fold(f32::NEG_INFINITY, f32::max);
    boxes
        .iter()
        .map(|r| match edge {
            Edge::Left => [left - r.x, 0.0],
            Edge::Center => [(left + right) / 2.0 - (r.x + r.w / 2.0), 0.0],
            Edge::Right => [right - (r.x + r.w), 0.0],
            Edge::Bottom => [0.0, low - r.y],
            Edge::Middle => [0.0, (low + high) / 2.0 - (r.y + r.h / 2.0)],
            Edge::Top => [0.0, high - (r.y + r.h)],
        })
        .collect()
}
