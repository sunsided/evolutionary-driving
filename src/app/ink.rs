//! Drawing on top of the toolkit's painter: colours, areas, the camera and a few shapes.

use evolutionary_driving::count;
use game_toolkit::prelude::{Color, Painter};
use glam::Vec2;

/// Everything that is nothing else.
pub const LAND: Color = Color::hex(0x00c9_d8a8);
/// The grass between the road and the barrier.
pub const VERGE: Color = Color::hex(0x00a9_c487);
/// Barriers around the grass.
pub const FENCE: Color = Color::hex(0x006f_8a5a);
/// Lakes.
pub const WATER: Color = Color::hex(0x007f_b4c9);
/// The shallow end of lakes.
pub const SHORE: Color = Color::hex(0x00a5_cdd6);
/// The road.
pub const ASPHALT: Color = Color::hex(0x0048_4c55);
/// Tyre marks.
pub const RUBBER: Color = Color::hex(0x0020_2227);
/// Background of the panels, lines on the road.
pub const PAPER: Color = Color::hex(0x00f7_f4ec);
/// Lines that should stay in the background.
pub const GRID: Color = Color::hex(0x00dd_d8ca);
/// Text and outlines.
pub const INK: Color = Color::hex(0x001d_2a30);
/// Secondary text.
pub const MUTED: Color = Color::hex(0x0062_6a66);
/// The car in focus, kerbs, and weights that calm a neuron.
pub const CORAL: Color = Color::hex(0x00e0_5a36);
/// All other cars, and weights that excite a neuron.
pub const TEAL: Color = Color::hex(0x0012_a594);
/// What a driver sees.
pub const LIGHT: Color = Color::hex(0x00ff_e58a);

/// A rectangle in window pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Area {
    /// Upper left corner.
    pub min: Vec2,
    /// Lower right corner.
    pub max: Vec2,
}

impl Area {
    /// The square around `centre` that reaches `reach` pixels in every direction.
    pub fn around(centre: Vec2, reach: f32) -> Self {
        Self {
            min: centre - reach,
            max: centre + reach,
        }
    }

    /// Width and height.
    pub fn size(&self) -> Vec2 {
        self.max - self.min
    }

    /// The middle.
    pub fn centre(&self) -> Vec2 {
        (self.min + self.max) * 0.5
    }

    /// Whether `point` is inside.
    pub fn contains(&self, point: Vec2) -> bool {
        point.cmpge(self.min).all() && point.cmplt(self.max).all()
    }
}

/// Maps the country (metres, `y` up) to the window (pixels, `y` down).
#[derive(Debug, Clone, Copy)]
pub struct Camera {
    /// The point in metres that appears at `middle`.
    pub target: Vec2,
    /// Where `target` appears, in pixels.
    pub middle: Vec2,
    /// Pixels per metre.
    pub scale: f32,
}

impl Camera {
    /// The pixel that shows `point`.
    pub fn show(&self, point: Vec2) -> Vec2 {
        let offset = (point - self.target) * self.scale;

        self.middle + Vec2::new(offset.x, -offset.y)
    }
}

/// A painter with a current layer. Within a layer, later shapes cover earlier ones (it draws
/// everything as triangles, since the painter sorts other primitives by kind), and text covers
/// them all.
pub struct Ink<'p, 'a> {
    /// The toolkit's painter.
    painter: &'p mut Painter<'a>,
    /// Pixels per point: how much bigger everything is on a high-resolution display.
    pub k: f32,
    /// The current layer.
    pub layer: i16,
}

impl<'p, 'a> Ink<'p, 'a> {
    /// Starts on layer 0.
    pub fn new(painter: &'p mut Painter<'a>, k: f32) -> Self {
        Self {
            painter,
            k,
            layer: 0,
        }
    }

    /// A filled convex polygon.
    pub fn polygon(&mut self, points: &[Vec2], color: Color) {
        let points: Vec<[f32; 2]> = points.iter().map(Vec2::to_array).collect();
        self.painter.polygon(&points, color, self.layer);
    }

    /// The closed strip between two lines with the same number of points.
    pub fn loop_strip(&mut self, left: &[Vec2], right: &[Vec2], color: Color) {
        let pairs = left.iter().zip(right);
        let vertices: Vec<[f32; 2]> = pairs
            .flat_map(|(l, r)| [l.to_array(), r.to_array()])
            .collect();
        let end = u32::try_from(vertices.len()).unwrap_or(0);
        let indices: Vec<u32> = (0..end)
            .step_by(2)
            .flat_map(|a| {
                let (b, c, d) = (a + 1, (a + 2) % end, (a + 3) % end);

                [a, b, c, c, b, d]
            })
            .collect();
        self.painter
            .triangles(&vertices, &indices, color, self.layer);
    }

    /// A straight line, `width` pixels wide.
    pub fn line(&mut self, a: Vec2, b: Vec2, width: f32, color: Color) {
        let side = (b - a).normalize_or_zero().perp() * width * 0.5;
        self.polygon(&[a - side, b - side, b + side, a + side], color);
    }

    /// A filled circle.
    pub fn disc(&mut self, centre: Vec2, radius: f32, color: Color) {
        let corners = if radius > 12.0 { 48 } else { 14 };
        let points: Vec<Vec2> = (0..corners)
            .map(|i| {
                let turn = count(i) / count(corners) * std::f32::consts::TAU;

                centre + Vec2::from_angle(turn) * radius
            })
            .collect();
        self.polygon(&points, color);
    }

    /// One line of text from `at`, its upper left corner, `size` points high.
    pub fn text(&mut self, at: Vec2, text: &str, size: f32, color: Color) {
        self.painter
            .text_ex(at.to_array(), text, size * self.k, color, self.layer);
    }
}
