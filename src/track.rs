//! The race track: a closed road around some lakes, and boards that announce its corners.

mod layout;

use std::f32::consts::{PI, TAU};

use glam::Vec2;

/// Size of the country in metres. The road keeps away from its borders.
pub const COUNTRY: Vec2 = Vec2::new(440.0, 320.0);
/// From the middle of the road to its edge, in metres.
pub const HALF_WIDTH: f32 = 5.0;
/// From the middle of the road to the barrier behind the grass, in metres.
pub const BARRIER: f32 = 10.0;
/// No corner is tighter than this, in metres. More than [`BARRIER`], so the inner barrier never
/// folds over.
pub const MIN_RADIUS: f32 = 13.0;
/// Side of a cell of the [nearest sample](Track::nearest) table, in metres.
const CELL: f32 = 1.0;
/// Marks cells far away from the road.
const NOWHERE: u16 = u16::MAX;

/// The middle of the road at one point. Samples are about a metre apart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    /// Position in metres.
    pub at: Vec2,
    /// Driving direction in radians.
    pub heading: f32,
    /// Change of the heading in radians per metre, positive to the left.
    pub curvature: f32,
}

/// A lake, round like all lakes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lake {
    /// Its middle, in metres.
    pub at: Vec2,
    /// Its radius in metres.
    pub radius: f32,
}

/// A landmark: a board on the outside of a corner, where everybody who approaches can see it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Board {
    /// Where it stands.
    pub at: Vec2,
    /// Distance along the road to the apex of its corner, in metres.
    pub distance: f32,
    /// What it announces: the direction of the corner, positive to the left, and how tight it
    /// is, with `1.0` at [`MIN_RADIUS`].
    pub signal: f32,
}

/// Where something is, relative to the road.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// Metres along the middle of the road from the start, `0..length`.
    pub distance: f32,
    /// Metres from the middle of the road, positive to the left.
    pub offset: f32,
}

impl Place {
    /// Whether this is asphalt.
    #[must_use]
    pub fn is_on_road(&self) -> bool {
        self.offset.abs() < HALF_WIDTH
    }
}

/// A closed road. It starts in the middle of its longest straight.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// What it was generated from.
    pub seed: u64,
    /// Length of a lap in metres.
    pub length: f32,
    /// The middle of the road, evenly spaced; the last sample is followed by the first.
    pub samples: Vec<Sample>,
    /// What the road had to avoid.
    pub lakes: Vec<Lake>,
    /// The boards, by distance.
    pub boards: Vec<Board>,
    /// For every cell of the country the sample closest to it, or [`NOWHERE`]; row by row.
    nearest: Vec<u16>,
}

impl Track {
    /// Generates the track of `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let layout = layout::generate(seed);
        let nearest = map_nearest(&layout.samples);

        Self {
            seed,
            length: layout.length,
            samples: layout.samples,
            lakes: layout.lakes,
            boards: layout.boards,
            nearest,
        }
    }

    /// Where `point` is relative to the road; `None` behind the barrier.
    #[must_use]
    pub fn locate(&self, point: Vec2) -> Option<Place> {
        let index = *self.nearest.get(cell_index(point)?)?;
        let sample = self.samples.get(usize::from(index))?;
        let tangent = Vec2::from_angle(sample.heading);
        let from = point - sample.at;
        let along = from.dot(tangent);
        // The road bends away from the tangent.
        let offset = tangent.perp_dot(from) - 0.5 * sample.curvature * along * along;

        (offset.abs() < BARRIER).then(|| Place {
            distance: (f32::from(index) * self.spacing() + along).rem_euclid(self.length),
            offset,
        })
    }

    /// The road `distance` metres after the start, also after several laps.
    #[must_use]
    pub fn sample(&self, distance: f32) -> &Sample {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a distance in 0..length gives a small positive index"
        )]
        let index = (distance.rem_euclid(self.length) / self.spacing()).round() as usize;

        &self.samples[index % self.samples.len()]
    }

    /// Metres between two samples.
    fn spacing(&self) -> f32 {
        self.length / crate::count(self.samples.len())
    }

    /// How far one can see from `from` in the direction `angle` until the road ends, at most
    /// `range` metres; `0.0` from off the road.
    #[must_use]
    pub fn look(&self, from: Vec2, angle: f32, range: f32) -> f32 {
        /// Metres to go at least, so that the search ends.
        const MIN_STEP: f32 = 0.4;

        let direction = Vec2::from_angle(angle);
        let mut seen = 0.0;
        while seen < range {
            let place = self.locate(from + direction * seen);
            let Some(place) = place.filter(Place::is_on_road) else {
                return seen;
            };

            // The edge cannot be closer than this in any direction.
            seen += (HALF_WIDTH - place.offset.abs()).max(MIN_STEP);
        }

        range
    }

    /// The next board after `distance`, and the metres of road to its corner.
    #[must_use]
    pub fn next_board(&self, distance: f32) -> Option<(&Board, f32)> {
        let next = self.boards.partition_point(|b| b.distance <= distance);
        let board = self.boards.get(next).or(self.boards.first())?;

        Some((board, (board.distance - distance).rem_euclid(self.length)))
    }
}

/// An angle in radians, brought into `-π..=π`.
#[must_use]
pub fn wrap_angle(angle: f32) -> f32 {
    angle - TAU * ((angle + PI) / TAU).floor()
}

/// Columns of the table of nearest samples.
const fn columns() -> usize {
    cells(COUNTRY.x)
}

/// Rows of the table of nearest samples.
const fn rows() -> usize {
    cells(COUNTRY.y)
}

/// The number of cells over `metres`.
const fn cells(metres: f32) -> usize {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the size of the country is a small positive constant"
    )]
    let cells = (metres / CELL) as usize;

    cells
}

/// The index of the cell around `point`; `None` abroad.
fn cell_index(point: Vec2) -> Option<usize> {
    let inside = point.cmpge(Vec2::ZERO).all() && point.cmplt(COUNTRY).all();

    inside.then(|| cells(point.y) * columns() + cells(point.x))
}

/// Finds the closest sample for every cell around the road.
fn map_nearest(samples: &[Sample]) -> Vec<u16> {
    // Every point in front of the barrier is in a cell whose middle is this close.
    let reach = BARRIER + 2.0 * CELL;
    let mut nearest = vec![(NOWHERE, reach * reach); columns() * rows()];
    for (number, sample) in (0..NOWHERE).zip(samples) {
        let low = (sample.at - reach).max(Vec2::ZERO);
        let high = (sample.at + reach).min(COUNTRY - CELL);
        for row in cells(low.y)..=cells(high.y) {
            for column in cells(low.x)..=cells(high.x) {
                let middle = (Vec2::new(crate::count(column), crate::count(row)) + 0.5) * CELL;
                let distance = middle.distance_squared(sample.at);
                let cell = &mut nearest[row * columns() + column];
                if distance < cell.1 {
                    *cell = (number, distance);
                }
            }
        }
    }

    nearest.into_iter().map(|(number, _)| number).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every seed gives a closed and smooth road that is wide enough everywhere, stays dry and
    /// keeps away from itself.
    #[test]
    fn tracks_are_sound() {
        for seed in 0..300 {
            let track = Track::new(seed);
            let n = track.samples.len();
            assert!(
                (350.0..2500.0).contains(&track.length),
                "{seed}: {}",
                track.length
            );
            for side in [-1.0, 1.0] {
                let corners = track.boards.iter().filter(|b| b.signal * side > 0.0);
                assert!(corners.count() >= 3, "{seed}");
            }

            for i in 0..n {
                let (a, b) = (&track.samples[i], &track.samples[(i + 1) % n]);
                let step = a.at.distance(b.at);
                assert!((step - track.spacing()).abs() < 0.02, "{seed} {i}: {step}");
                assert!(wrap_angle(b.heading - a.heading).abs() < 1.2 / MIN_RADIUS);
                assert!(a.curvature.abs() <= 1.0 / MIN_RADIUS + 1e-4);
                for lake in &track.lakes {
                    assert!(a.at.distance(lake.at) > lake.radius + BARRIER);
                }
            }
        }
    }

    /// Looking a point up gives back where it was, all over the road and the grass, and nothing
    /// behind the barrier unless that is another part of the road.
    #[test]
    fn places_are_found_again() {
        for seed in 0..20 {
            let track = Track::new(seed);
            for (i, sample) in track.samples.iter().enumerate() {
                let distance = crate::count(i) * track.spacing();
                for offset in [-9.5, -5.0, 0.0, 3.0, 9.5] {
                    let side = Vec2::from_angle(sample.heading).perp();
                    let place = track.locate(sample.at + side * offset).unwrap();
                    let off = (place.distance - distance + track.length / 2.0)
                        .rem_euclid(track.length)
                        - track.length / 2.0;

                    assert!((place.offset - offset).abs() < 0.3, "{place:?} {offset}");
                    assert!(off.abs() < 3.0, "{place:?} {distance}");
                }
            }
        }
    }

    /// One can see along the road and not across its edge.
    #[test]
    fn sight_ends_at_the_edge() {
        let track = Track::new(1);
        let start = track.samples[0];
        let look = |turn: f32| track.look(start.at, start.heading + turn, 60.0);

        assert!(look(0.0) > 20.0);
        assert!((look(PI / 2.0) - HALF_WIDTH).abs() < 0.5);
        assert!((look(-PI / 2.0) - HALF_WIDTH).abs() < 0.5);
    }

    /// The same seed gives the same track, and another seed another one.
    #[test]
    fn seeds_decide_everything() {
        assert_eq!(Track::new(7), Track::new(7));
        assert_ne!(Track::new(7).samples, Track::new(8).samples);
    }
}
