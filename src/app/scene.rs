//! The race from above: country, road, cars, and what the star among them sees.

use evolutionary_driving::car::{Car, SIZE};
use evolutionary_driving::count;
use evolutionary_driving::driver::outline_sight;
use evolutionary_driving::lap::{Lap, Status};
use evolutionary_driving::track::{BARRIER, Board, HALF_WIDTH, MIN_RADIUS, Track};
use game_toolkit::prelude::Color;
use glam::Vec2;

use super::ink::{
    ASPHALT, Area, CORAL, Camera, FENCE, INK, Ink, LIGHT, MUTED, PAPER, RUBBER, SHORE, TEAL, VERGE,
    WATER,
};
use super::state::State;

/// Metres from side to side when the camera follows a car.
const CLOSE: f32 = 130.0;
/// Space around the track when all of it is visible, in metres.
const MARGIN: f32 = 18.0;
/// Corners at most this wide, in metres, get kerbs.
const KERB_RADIUS: f32 = 55.0;
/// Cars are drawn at least this long, in points.
const SHORTEST_CAR: f32 = 13.0;
/// The layer of text and other things above the cars.
const OVERLAY: i16 = 2;

/// Draws the race into `area` and returns where the cars are, topmost first, as indices into
/// the laps of the race.
pub fn draw(ink: &mut Ink<'_, '_>, state: &State, area: Area) -> Vec<(Area, usize)> {
    let Some(track) = state.race.track() else {
        let at = area.centre() - Vec2::new(130.0, 10.0) * ink.k;
        ink.text(at, "the founders take their first lesson ...", 16.0, INK);
        return Vec::new();
    };

    let race = &state.race;
    let camera = if state.follow {
        Camera {
            target: race.target,
            middle: area.centre(),
            scale: area.size().max_element() / CLOSE,
        }
    } else {
        survey(track, area)
    };
    let star = race.star();
    draw_country(ink, track, &camera);
    draw_road(ink, track, &camera);
    for &(a, b) in &race.marks {
        let width = (0.25 * camera.scale).max(0.7);
        let color = RUBBER.with_alpha(0.4);
        ink.line(camera.show(a), camera.show(b), width, color);
    }

    draw_sight(ink, &race.laps[star], &camera);
    for board in &track.boards {
        let seen = race.laps[star].senses.board == Some(*board);
        draw_board(ink, track, board, &camera, seen);
    }
    let hits = draw_cars(ink, &race.laps, star, &camera);
    draw_heading(ink, state, area);

    hits
}

/// A camera that shows all of `track`.
fn survey(track: &Track, area: Area) -> Camera {
    let points = || track.samples.iter().map(|sample| sample.at);
    let low = points().fold(Vec2::INFINITY, Vec2::min) - MARGIN;
    let high = points().fold(Vec2::NEG_INFINITY, Vec2::max) + MARGIN;

    Camera {
        target: (low + high) * 0.5,
        middle: area.centre(),
        scale: (area.size() / (high - low)).min_element(),
    }
}

/// The lakes.
fn draw_country(ink: &mut Ink<'_, '_>, track: &Track, camera: &Camera) {
    for (grow, color) in [(0.0, SHORE), (-3.0, WATER)] {
        for lake in &track.lakes {
            let radius = (lake.radius + grow) * camera.scale;
            ink.disc(camera.show(lake.at), radius, color);
        }
    }
}

/// The road between its verges, with kerbs in the corners and the start line.
fn draw_road(ink: &mut Ink<'_, '_>, track: &Track, camera: &Camera) {
    let edge = |offset: f32| -> Vec<Vec2> {
        (track.samples.iter())
            .map(|s| camera.show(s.at + Vec2::from_angle(s.heading).perp() * offset))
            .collect()
    };
    let line = (0.35 * camera.scale).max(ink.k) / camera.scale;
    for (reach, color) in [
        (BARRIER + line, FENCE),
        (BARRIER, VERGE),
        (HALF_WIDTH, PAPER),
        (HALF_WIDTH - line, ASPHALT),
    ] {
        ink.loop_strip(&edge(reach), &edge(-reach), color);
    }

    for side in [-1.0, 1.0] {
        draw_kerbs(
            ink,
            track,
            [edge(side * HALF_WIDTH), edge(side * (HALF_WIDTH - 1.0))],
        );
    }
    draw_start(ink, track, camera);
}

/// Red and white stones between the two `edges`, wherever the road bends enough.
fn draw_kerbs(ink: &mut Ink<'_, '_>, track: &Track, [outer, inner]: [Vec<Vec2>; 2]) {
    /// Length of a stone in samples, which are about a metre apart.
    const STONE: usize = 3;

    let last = track.samples.len() - 1;
    for (i, from) in (0..last).step_by(STONE).enumerate() {
        let to = (from + STONE).min(last);
        if track.samples[from].curvature.abs() > 1.0 / KERB_RADIUS {
            let color = if i % 2 == 0 { CORAL } else { PAPER };
            ink.polygon(&[outer[from], outer[to], inner[to], inner[from]], color);
        }
    }
}

/// A chequered line across the road.
fn draw_start(ink: &mut Ink<'_, '_>, track: &Track, camera: &Camera) {
    let start = track.samples[0];
    let ahead = Vec2::from_angle(start.heading);
    let square = HALF_WIDTH * 2.0 / 8.0;
    for i in 0..16 {
        let (row, column) = (i / 8, i % 8);
        let corner = Vec2::new(count(row) * square, count(column) * square - HALF_WIDTH);
        let at = |x: f32, y: f32| {
            camera.show(start.at + ahead.rotate(corner + Vec2::new(x, y) * square))
        };
        let color = if (row + column) % 2 == 0 { INK } else { PAPER };
        ink.polygon(
            &[at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)],
            color,
        );
    }
}

/// A landmark: an arrow on a board that faces the road and points into the corner, the redder
/// the tighter. Highlighted if the star has `seen` it.
fn draw_board(ink: &mut Ink<'_, '_>, track: &Track, board: &Board, camera: &Camera, seen: bool) {
    let heading = track.sample(board.distance).heading;
    let grow = (5.0 * ink.k / camera.scale / 2.0).max(1.0);
    let (along, across) = (
        Vec2::from_angle(heading) * 3.0 * grow,
        Vec2::from_angle(heading).perp() * 1.2 * grow,
    );
    let corner = |x: f32, y: f32| camera.show(board.at + along * x + across * y);
    let plate = |rim: f32| {
        let (x, y) = (1.0 + rim, 1.0 + 2.5 * rim);

        [corner(-x, -y), corner(x, -y), corner(x, y), corner(-x, y)]
    };

    let tight = board.signal.abs();
    let rim = if seen { LIGHT } else { INK };
    ink.polygon(&plate(if seen { 0.35 } else { 0.12 }), rim);
    ink.polygon(&plate(0.0), PAPER.lerp(CORAL, tight));
    for x in [-0.6, 0.1] {
        let tip = corner(x + 0.5, 0.0);
        ink.polygon(&[corner(x, -0.8), tip, corner(x, 0.8)], INK);
    }
}

/// The viewing cone of a driver, up to the edges of the road, and a line to the board it sees.
fn draw_sight(ink: &mut Ink<'_, '_>, lap: &Lap, camera: &Camera) {
    if lap.is_over() {
        return;
    }

    let eyes = camera.show(lap.car.at);
    let outline = outline_sight(&lap.senses, lap.car.at, lap.car.heading);
    let outline = outline.map(|point| camera.show(point));
    for pair in outline.windows(2) {
        ink.polygon(&[eyes, pair[0], pair[1]], LIGHT.with_alpha(0.3));
    }
    for point in outline {
        ink.line(eyes, point, ink.k, LIGHT.with_alpha(0.7));
        ink.disc(point, 2.5 * ink.k, LIGHT);
    }

    if let Some(board) = lap.senses.board {
        ink.line(
            eyes,
            camera.show(board.at),
            1.5 * ink.k,
            CORAL.with_alpha(0.8),
        );
    }
}

/// All cars, the star on top, those that are out in the background.
fn draw_cars(
    ink: &mut Ink<'_, '_>,
    laps: &[Lap],
    star: usize,
    camera: &Camera,
) -> Vec<(Area, usize)> {
    let ghosts = |over: bool| {
        (0..laps.len())
            .rev()
            .filter(move |&i| i != star && laps[i].is_over() == over)
    };
    let grow = (SHORTEST_CAR * ink.k / camera.scale / SIZE.x).max(1.0);
    let mut hits = Vec::with_capacity(laps.len());
    for i in ghosts(true).chain(ghosts(false)).chain([star]) {
        let lap = &laps[i];
        let color = match lap.status {
            _ if i == star => CORAL,
            Status::Driving | Status::Finished => TEAL.with_alpha(0.75),
            Status::Crashed | Status::GaveUp => MUTED.with_alpha(0.35),
        };
        draw_car(ink, &lap.car, color, grow, camera);

        let reach = (SIZE.x * grow * camera.scale * 0.6).max(10.0 * ink.k);
        hits.push((Area::around(camera.show(lap.car.at), reach), i));
    }
    // What is drawn last is found first.
    hits.reverse();

    hits
}

/// A car from above, `grow` times its real size.
fn draw_car(ink: &mut Ink<'_, '_>, car: &Car, color: Color, grow: f32, camera: &Camera) {
    let alpha = color.to_array()[3];
    let nose = Vec2::from_angle(car.heading);
    let place = |point: Vec2| camera.show(car.at + nose.rotate(point * grow));
    let block = |centre: Vec2, size: Vec2, turn: f32| {
        let turn = Vec2::from_angle(turn);

        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, y)| place(centre + turn.rotate(Vec2::new(x, y) * size * 0.5)))
    };

    let wheel = Vec2::new(0.8, 0.35);
    for (x, turn) in [(1.3, car.steer), (-1.3, 0.0)] {
        for y in [-0.95, 0.95] {
            ink.polygon(&block(Vec2::new(x, y), wheel, turn), INK.with_alpha(alpha));
        }
    }
    let (half, width) = (SIZE.x / 2.0, SIZE.y / 2.0 - 0.1);
    let body = [
        Vec2::new(-half, -width),
        Vec2::new(half - 0.9, -width),
        Vec2::new(half, -width * 0.5),
        Vec2::new(half, width * 0.5),
        Vec2::new(half - 0.9, width),
        Vec2::new(-half, width),
    ];
    ink.polygon(&body.map(place), color);
    let glass = Vec2::new(1.5, 1.4);
    ink.polygon(
        &block(Vec2::new(-0.3, 0.0), glass, 0.0),
        INK.with_alpha(alpha * 0.7),
    );
}

/// What is going on.
fn draw_heading(ink: &mut Ink<'_, '_>, state: &State, area: Area) {
    let race = &state.race;
    let Some(generation) = race.generation() else {
        return;
    };

    let k = ink.k;
    let corner = area.min + 16.0 * k;
    let amount = |status: Status| race.laps.iter().filter(|l| l.status == status).count();
    let title = format!("generation {}", generation.number);
    let figures = format!(
        "{} driving, {} finished, {} in the barrier, {} gave up",
        amount(Status::Driving),
        amount(Status::Finished),
        amount(Status::Crashed),
        amount(Status::GaveUp),
    );
    ink.layer = OVERLAY;
    ink.text(corner, &title, 22.0, INK);
    ink.text(corner + Vec2::new(0.0, 28.0 * k), &figures, 14.0, INK);
    ink.layer = 0;
}

const _: () = assert!(MIN_RADIUS > BARRIER, "or the inner fence folds over");
