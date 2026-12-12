use std::f32::consts::TAU;

/// Sisi kotak tanda dalam point: kecil, sedang, besar.
pub const SIZES: [f32; 3] = [10.0, 14.0, 20.0];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Check,
    Cross,
    Circle,
    Dot,
}

impl Shape {
    pub fn from_id(id: &str) -> Self {
        match id {
            "cross" => Self::Cross,
            "circle" => Self::Circle,
            "dot" => Self::Dot,
            _ => Self::Check,
        }
    }

    /// Goresan relatif terhadap pusat (x ke kanan, y ke bawah, point) dan tebal garisnya.
    pub fn strokes(self, size: f32) -> (Vec<Vec<[f32; 2]>>, f32) {
        let at = |x: f32, y: f32| [x * size, y * size];
        let thin = (size * 0.14).max(1.2);
        match self {
            // Titik sudut ditulis dua kali supaya sudutnya tidak membulat.
            Self::Check => (
                vec![vec![
                    at(-0.45, 0.05),
                    at(-0.15, 0.4),
                    at(-0.15, 0.4),
                    at(0.5, -0.4),
                ]],
                thin,
            ),
            Self::Cross => (
                vec![
                    vec![at(-0.4, -0.4), at(0.4, 0.4)],
                    vec![at(0.4, -0.4), at(-0.4, 0.4)],
                ],
                thin,
            ),
            Self::Circle => {
                let ring = (0..=24)
                    .map(|i| {
                        let angle = i as f32 / 24.0 * TAU;
                        at(0.5 * angle.cos(), 0.5 * angle.sin())
                    })
                    .collect();
                (vec![ring], thin)
            }
            Self::Dot => (vec![vec![[0.0, 0.0]]], size * 0.5),
        }
    }
}
