//! The race on the screen: one lap per driver, all at the same time, simulated live. Cars are
//! ghosts to each other.

use std::collections::VecDeque;
use std::sync::Arc;

use evolutionary_driving::car::STEP;
use evolutionary_driving::evolution::{DriverId, Generation};
use evolutionary_driving::lap::{Lap, Status};
use evolutionary_driving::track::Track;
use glam::Vec2;

/// The race goes on for this many seconds after the first car finished.
const CELEBRATION: f32 = 5.0;
/// Tyre marks that stay on the road.
const MARKS: usize = 3000;
/// Simulation steps between two tyre marks of a car.
const MARK_EVERY: u32 = 8;
/// Tyres that slide less than this leave no marks.
const VISIBLE_SKID: f32 = 0.15;

/// A race of one generation on one track.
#[derive(Default)]
pub struct Race {
    /// The generation that races; `None` before the first one.
    generation: Option<Generation>,
    /// Which of its tracks to show.
    course: usize,
    /// One lap for every contender, in the same order.
    pub laps: Vec<Lap>,
    /// Short lines in metres where tyres slid, oldest first.
    pub marks: VecDeque<(Vec2, Vec2)>,
    /// The car the user picked. It stays picked in later generations as long as it is in them.
    pinned: Option<DriverId>,
    /// Simulation steps since the start.
    steps: u32,
    /// Seconds that are due but do not fill a step yet.
    rest: f32,
    /// Seconds since the first car finished.
    celebrated: Option<f32>,
    /// Whether time stands still.
    pub paused: bool,
    /// What the camera looks at, in metres. It follows the [star](Race::star) with a delay.
    pub target: Vec2,
}

impl Race {
    /// Sends `generation` on the track.
    pub fn start(&mut self, generation: Generation) {
        self.course = self.course.min(generation.tracks.len() - 1);
        self.generation = Some(generation);
        self.restart();
    }

    /// Puts everybody back on the start line.
    pub fn restart(&mut self) {
        let Some(generation) = &self.generation else {
            return;
        };

        let track = &generation.tracks[self.course];
        self.laps = (generation.contenders.iter())
            .map(|c| c.driver.enter(track))
            .collect();
        self.marks.clear();
        self.target = track.samples[0].at;
        (self.steps, self.rest, self.celebrated) = (0, 0.0, None);
    }

    /// The generation that races.
    pub fn generation(&self) -> Option<&Generation> {
        self.generation.as_ref()
    }

    /// The track on the screen.
    pub fn track(&self) -> Option<&Arc<Track>> {
        self.generation.as_ref()?.tracks.get(self.course)
    }

    /// Which of the tracks that is.
    pub fn course(&self) -> usize {
        self.course
    }

    /// Runs the same race on another of its tracks.
    pub fn watch_course(&mut self, course: usize) {
        self.course = course;
        self.restart();
    }

    /// Picks a car by its place in the [laps](Race::laps), or with `None` leaves that to the
    /// results.
    pub fn pin(&mut self, lap: Option<usize>) {
        let generation = self.generation.as_ref();
        self.pinned = lap.and_then(|lap| Some(generation?.contenders[lap].driver.id));
    }

    /// Whether the user picked the star.
    pub fn is_pinned(&self) -> bool {
        self.pinned_lap().is_some()
    }

    /// The car the user picked, if it takes part.
    fn pinned_lap(&self) -> Option<usize> {
        let id = self.pinned?;

        (self.generation.as_ref()?.contenders.iter()).position(|c| c.driver.id == id)
    }

    /// The car in focus, as an index into the [laps](Race::laps): the one the user picked, or
    /// the best one that is still driving.
    pub fn star(&self) -> usize {
        let driving = || self.laps.iter().position(|lap| !lap.is_over());

        self.pinned_lap().or_else(driving).unwrap_or(0)
    }

    /// Lets `dt` seconds pass, unless paused.
    pub fn advance(&mut self, dt: f32) {
        if self.paused || self.laps.is_empty() {
            return;
        }

        self.rest += dt;
        while self.rest >= STEP {
            self.rest -= STEP;
            self.step();
        }
        if let Some(seconds) = &mut self.celebrated {
            *seconds += dt;
        } else if self.laps.iter().any(|lap| lap.status == Status::Finished) {
            self.celebrated = Some(0.0);
        }

        let subject = self.laps[self.star()].car.at;
        self.target = self.target.lerp(subject, 1.0 - (-5.0 * dt).exp());
    }

    /// One simulation step for everybody.
    fn step(&mut self) {
        self.steps += 1;
        let marks = self.steps.is_multiple_of(MARK_EVERY);
        for lap in self.laps.iter_mut().filter(|lap| !lap.is_over()) {
            lap.advance();
            if marks && lap.car.skid > VISIBLE_SKID {
                self.marks.extend(rubber(lap));
            }
        }

        let surplus = self.marks.len().saturating_sub(MARKS);
        self.marks.drain(..surplus);
    }

    /// Whether there is nothing left to see.
    pub fn is_over(&self) -> bool {
        self.celebrated.is_some_and(|seconds| seconds > CELEBRATION)
            || self.laps.iter().all(Lap::is_over)
    }
}

/// The lines that the rear tyres of a sliding car draw until the next mark.
fn rubber(lap: &Lap) -> [(Vec2, Vec2); 2] {
    let car = &lap.car;
    let nose = Vec2::from_angle(car.heading);
    let way = nose.rotate(car.velocity) * STEP * f32::from(u8::try_from(MARK_EVERY).unwrap_or(1));

    [-0.8, 0.8].map(|side| {
        let tyre = car.at + nose.rotate(Vec2::new(-1.3, side));

        (tyre - way, tyre)
    })
}
