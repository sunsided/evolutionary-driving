//! Lays a road into the country, the way an engineer would: find a way around the lakes first,
//! then make the corners drivable.
//!
//! ```mermaid
//! graph LR
//!     lakes --> posts[posts all around the country]
//!     posts -- Theta* from post to post --> polygon
//!     polygon -- clothoids --> road
//!     road --> survey{dry, winding, apart?}
//!     survey -- no --> lakes
//!     survey -- yes --> done
//! ```

use std::f64::consts::TAU;

use clothoid::prelude::*;
use evolutionary_planning::SplitMix64;
use evolutionary_planning::rng::{below, chance, uniform};
use glam::{DVec2, Vec2};
use heuristic_search::{Limits, LineOfSight, UniformGrid, theta_star};

use super::{BARRIER, Board, COUNTRY, Lake, MIN_RADIUS, Sample};

/// Side of a cell of the planning grid in metres.
const CELL: f64 = 10.0;
/// The road keeps this far from the border, in metres.
const BORDER: f64 = 22.0;
/// Corners of the polygon closer than this many metres are merged.
const SHORTEST_EDGE: f64 = 32.0;
/// Turns below this angle are ironed out, in radians.
const FLATTEST_TURN: f64 = 0.08;
/// Corners with less curvature than this do not get a [`Board`].
const GENTLE: f64 = 1.0 / 70.0;
/// Parts of the road further apart than this along the road, in metres, must not meet.
const NEIGHBOURHOOD: f32 = 45.0;

/// Range of the posts far from the middle of the country, as shares of the way to its border.
const FAR: (f64, f64) = (0.75, 1.0);
/// Range of the posts close to the middle.
const CLOSE: (f64, f64) = (0.3, 0.75);
/// Every road has at least this many corners to the left, and as many to the right.
const LEAST_CORNERS: usize = 3;

/// A finished design.
pub struct Layout {
    /// The middle of the road.
    pub samples: Vec<Sample>,
    /// Length of the road in metres.
    pub length: f32,
    /// The lakes.
    pub lakes: Vec<Lake>,
    /// The boards, by distance.
    pub boards: Vec<Board>,
}

/// Draws designs from `seed` until one passes the survey.
pub fn generate(seed: u64) -> Layout {
    let mut rng = SplitMix64::new(seed).fork(0);
    loop {
        if let Some(layout) = attempt(&mut rng) {
            return layout;
        }
    }
}

/// Draws one design; `None` if it is no good.
fn attempt(rng: &mut SplitMix64) -> Option<Layout> {
    let lakes = flood(rng);
    let corners = simplify(connect(&place_posts(rng), &Terrain::new(&lakes))?);
    let road = Road::new(&corners, rng)?;
    let boards = road.boards();
    is_winding(&boards).then_some(())?;
    let samples = road.samples();
    is_dry(&samples, &lakes).then_some(())?;
    is_apart(&samples).then_some(())?;

    Some(Layout {
        boards,
        length: narrow(road.length),
        samples,
        lakes,
    })
}

/// Puts a few lakes into the country.
fn flood(rng: &mut SplitMix64) -> Vec<Lake> {
    (0..4 + below(rng, 5))
        .map(|_| Lake {
            at: Vec2::new(
                narrow(uniform(rng, 0.1, 0.9)) * COUNTRY.x,
                narrow(uniform(rng, 0.1, 0.9)) * COUNTRY.y,
            ),
            radius: narrow(uniform(rng, 10.0, 34.0)),
        })
        .collect()
}

/// Picks the points the road should visit, around the middle of the country in one direction or
/// the other. They are far from it and close to it in turns, so that the road has to wind.
fn place_posts(rng: &mut SplitMix64) -> Vec<DVec2> {
    let posts = 2 * (4 + below(rng, 3));
    let slice = TAU / f64::from(crate::count(posts));
    let reach = COUNTRY.as_dvec2() / 2.0 - BORDER;
    let mut posts: Vec<DVec2> = (0..posts)
        .map(|i| {
            let angle = (f64::from(crate::count(i)) + uniform(rng, -0.35, 0.35)) * slice;
            let (least, most) = [FAR, CLOSE][i % 2];

            COUNTRY.as_dvec2() / 2.0 + DVec2::from_angle(angle) * reach * uniform(rng, least, most)
        })
        .collect();
    if chance(rng, 0.5) {
        posts.reverse();
    }

    posts
}

/// Where a road can be, as a grid.
struct Terrain {
    /// Columns of the grid.
    width: usize,
    /// Rows of the grid.
    height: usize,
    /// Whether the cells are dry and off the border, row by row.
    dry: Vec<bool>,
}

impl Terrain {
    /// Surveys the country.
    fn new(lakes: &[Lake]) -> Self {
        let (width, height) = cell_of(COUNTRY.as_dvec2());
        let is_dry = |i: usize| {
            let at = middle_of((i % width, i / width));
            let inside =
                at.cmpge(DVec2::splat(BORDER)).all() && at.cmple(COUNTRY.as_dvec2() - BORDER).all();
            let clear = |lake: &Lake| {
                at.distance(lake.at.as_dvec2()) > f64::from(lake.radius + BARRIER) + CELL / 2.0
            };

            inside && lakes.iter().all(clear)
        };

        Self {
            width,
            height,
            dry: (0..width * height).map(is_dry).collect(),
        }
    }
}

impl UniformGrid for Terrain {
    fn width(&self) -> usize {
        self.width
    }

    fn height(&self) -> usize {
        self.height
    }

    fn is_passable(&self, x: usize, y: usize) -> bool {
        self.dry[y * self.width + x]
    }
}

impl LineOfSight for Terrain {}

/// The grid cell around `point`.
fn cell_of(point: DVec2) -> (usize, usize) {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "points are inside the country, so these are small positive numbers"
    )]
    let cell = ((point.x / CELL) as usize, (point.y / CELL) as usize);

    cell
}

/// The middle of a grid cell.
fn middle_of((x, y): (usize, usize)) -> DVec2 {
    (DVec2::new(f64::from(crate::count(x)), f64::from(crate::count(y))) + 0.5) * CELL
}

/// Finds the shortest way around the lakes from post to post and back to the first one. Posts
/// in the water are left out. `None` if there is no way.
fn connect(posts: &[DVec2], terrain: &Terrain) -> Option<Vec<DVec2>> {
    let cells: Vec<_> = (posts.iter().map(|post| cell_of(*post)))
        .filter(|&(x, y)| terrain.is_passable(x, y))
        .collect();
    let mut corners = Vec::new();
    for (i, &from) in cells.iter().enumerate() {
        let to = cells[(i + 1) % cells.len()];
        let result = theta_star(terrain, from, to, Limits::NONE);
        let way = &result.solution()?.states;
        // The last corner is the first one of the next leg.
        corners.extend(way[..way.len() - 1].iter().map(|&cell| middle_of(cell)));
    }

    Some(corners)
}

/// Removes corners that are too close to the one before, or hardly turn at all.
fn simplify(mut corners: Vec<DVec2>) -> Vec<DVec2> {
    let is_needless = |corners: &[DVec2], i: usize| {
        let n = corners.len();
        let (before, at, after) = (corners[(i + n - 1) % n], corners[i], corners[(i + 1) % n]);

        at.distance(before) < SHORTEST_EDGE
            || (at - before).angle_to(after - at).abs() < FLATTEST_TURN
    };
    while corners.len() > 3
        && let Some(i) = (0..corners.len()).find(|&i| is_needless(&corners, i))
    {
        corners.remove(i);
    }

    corners
}

/// A road made of straights and spirals.
struct Road {
    /// The pieces with their distance from the start. Straights are spirals without curvature.
    pieces: Vec<(f64, ClothoidArc)>,
    /// Length of a lap.
    length: f64,
}

impl Road {
    /// Rounds the `corners` of a polygon: each as much as it has to be, and chance decides how
    /// much of the remaining space it gets. `None` if one of them would be too tight.
    fn new(corners: &[DVec2], rng: &mut SplitMix64) -> Option<Self> {
        let n = corners.len();
        let edge = |i: usize| corners[(i + 1) % n] - corners[i % n];
        let turn = |i: usize| edge(i + n - 1).angle_to(edge(i % n));
        let needs: Option<Vec<f64>> = (0..n).map(|i| shortest_tangent(turn(i))).collect();
        let needs = needs?;
        // What is left of the edge after a corner, for both of its ends.
        let slack = |i: usize| edge(i % n).length() - needs[i % n] - needs[(i + 1) % n];

        let mut pieces = Vec::with_capacity(2 * n);
        for (i, corner) in corners.iter().enumerate() {
            let room = slack(i + n - 1).min(slack(i));
            if room < 0.0 {
                return None;
            }

            let vertex = Point2 {
                x: corner.x,
                y: corner.y,
            };
            let tangent = needs[i] + room / 2.0 * uniform(rng, 0.0, 0.95);
            let heading = edge(i + n - 1).to_angle();
            let (entry, exit) =
                ClothoidArc::symmetric_pair(vertex, heading, turn(i), tangent).ok()?;
            pieces.extend([entry.with_n_steps(32), exit.with_n_steps(32)]);
        }

        Some(Self::link(&pieces))
    }

    /// Adds the straights between the corners and starts in the middle of the longest one.
    fn link(corners: &[ClothoidArc]) -> Self {
        let mut pieces = Vec::with_capacity(corners.len() * 2);
        for (i, corner) in corners.iter().enumerate() {
            pieces.push(*corner);
            let (end, next) = (corner.end_pose(), corners[(i + 1) % corners.len()].start);
            // Even pieces are entries, which go straight over into their exits.
            if i % 2 == 1 {
                let gap = (next.x - end.x).hypot(next.y - end.y);
                let half = |x, y| ClothoidArc::new(Pose::new(x, y, end.angle), 0.0, 0.0, gap / 2.0);
                let middle = (f64::midpoint(end.x, next.x), f64::midpoint(end.y, next.y));
                pieces.extend([half(end.x, end.y), half(middle.0, middle.1)]);
            }
        }

        // Only the second half of a straight has an equally long straight before it.
        let start = (0..pieces.len())
            .skip(3)
            .step_by(4)
            .max_by(|&a, &b| pieces[a].length.total_cmp(&pieces[b].length))
            .unwrap_or(0);
        pieces.rotate_left(start);
        let mut length = 0.0;
        let pieces = pieces
            .into_iter()
            .map(|piece| {
                let at = length;
                length += piece.length;

                (at, piece)
            })
            .collect();

        Self { pieces, length }
    }

    /// The road about every metre.
    fn samples(&self) -> Vec<Sample> {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the length of the road is a positive number of at most a few thousand"
        )]
        let n = self.length.round() as usize;

        (0..n)
            .map(|i| {
                let distance =
                    self.length * f64::from(crate::count(i)) / f64::from(crate::count(n));

                self.sample(distance)
            })
            .collect()
    }

    /// The road `distance` metres after the start.
    fn sample(&self, distance: f64) -> Sample {
        let next = self.pieces.partition_point(|(at, _)| *at <= distance);
        let (at, piece) = &self.pieces[next.max(1) - 1];
        let s = (distance - at).min(piece.length);
        let point = if s > 0.0 {
            ClothoidArc::new(piece.start, piece.ks, piece.curvature_at_s(s), s)
                .with_n_steps(32)
                .end_pose()
        } else {
            piece.start
        };

        Sample {
            at: Vec2::new(narrow(point.x), narrow(point.y)),
            heading: super::wrap_angle(narrow(piece.heading_at_s(s))),
            curvature: narrow(piece.curvature_at_s(s)),
        }
    }

    /// A board for every corner that deserves one, on the outside of the apex and right behind
    /// the barrier.
    fn boards(&self) -> Vec<Board> {
        (self.pieces.iter())
            .filter(|(_, piece)| piece.ke.abs() > GENTLE)
            .map(|(at, entry)| {
                let apex = entry.end_pose();
                let outside = -entry.ke.signum() * (f64::from(BARRIER) + 1.5);
                let side = DVec2::from_angle(apex.angle).perp() * outside;

                Board {
                    at: Vec2::new(narrow(apex.x + side.x), narrow(apex.y + side.y)),
                    distance: narrow(at + entry.length),
                    signal: narrow(entry.ke * f64::from(MIN_RADIUS)),
                }
            })
            .collect()
    }
}

/// How long before a corner that turns by `turn` radians the road has to start bending, in
/// metres, to stay within [`MIN_RADIUS`]. `None` for a turn on the spot.
fn shortest_tangent(turn: f64) -> Option<f64> {
    // Each spiral turns by half of it, from no curvature to the most there is.
    let spiral = turn.abs() * f64::from(MIN_RADIUS);

    ClothoidArc::symmetric_spiral_length(turn, 1.0)
        .ok()
        .map(|per_metre| spiral / per_metre)
}

/// Whether there are enough corners in both directions.
fn is_winding(boards: &[Board]) -> bool {
    let left = boards.iter().filter(|board| board.signal > 0.0).count();

    left.min(boards.len() - left) >= LEAST_CORNERS
}

/// Whether the road and its grass are out of the water.
fn is_dry(samples: &[Sample], lakes: &[Lake]) -> bool {
    lakes.iter().all(|lake| {
        let clearance = lake.radius + BARRIER + 1.0;

        (samples.iter()).all(|s| s.at.distance_squared(lake.at) > clearance * clearance)
    })
}

/// Whether the grass on both sides never meets that of another part of the road.
fn is_apart(samples: &[Sample]) -> bool {
    /// Every how many samples to look; they are a metre apart.
    const STRIDE: usize = 3;
    /// Distance in metres between the middles of two roads side by side.
    const APART: f32 = 2.0 * BARRIER + 3.0;

    let lap = crate::count(samples.len());
    let checked: Vec<_> = samples.iter().enumerate().step_by(STRIDE).collect();

    checked.iter().enumerate().all(|(n, (i, a))| {
        checked[n + 1..].iter().all(|(j, b)| {
            let along = crate::count(j - i);

            along.min(lap - along) < NEIGHBOURHOOD || a.at.distance_squared(b.at) > APART * APART
        })
    })
}

/// Metres and radians for the simulation, which needs less precision than the planning.
fn narrow(value: f64) -> f32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "losing precision is the point; the values are small"
    )]
    let value = value as f32;

    value
}
