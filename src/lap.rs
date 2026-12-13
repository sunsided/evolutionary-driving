//! One driver in one car, trying to get around one track.

use std::sync::Arc;

use crate::car::{ASPHALT, Car, GRASS, STEP};
use crate::driver::{Brain, Senses, Thought};
use crate::track::{Place, Track};

/// Simulation steps between two thoughts; drivers react 30 times per second.
const REACTION: u32 = 4;
/// Seconds without progress until a driver has to give up.
const PATIENCE: f32 = 3.0;
/// Metres that count as progress.
const PROGRESS: f32 = 4.0;
/// Average speed in m/s that everybody has to reach at least.
const SLOWEST: f32 = 7.0;
/// Average speed in m/s that scores a full extra lap. With more, speed counts so little that
/// timid drivers who never crash push out those who look for a faster line.
const PAR: f32 = 10.0;

/// What became of a lap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Still driving.
    Driving,
    /// Got around.
    Finished,
    /// Hit the barrier.
    Crashed,
    /// Got stuck, went the wrong way or took too long.
    GaveUp,
}

/// A lap in progress, or a finished one. The same brain always drives the same lap.
#[derive(Debug, Clone)]
pub struct Lap {
    /// Where.
    pub track: Arc<Track>,
    /// Who.
    pub brain: Brain,
    /// The car.
    pub car: Car,
    /// Where the car is on the track.
    pub place: Place,
    /// What the driver sensed last.
    pub senses: Senses,
    /// What the driver made of it.
    pub thought: Thought,
    /// Whether it goes on.
    pub status: Status,
    /// Metres along the road since the start; negative in the wrong direction.
    pub progress: f32,
    /// The most progress so far, in metres.
    best: f32,
    /// Steps since the start.
    steps: u32,
    /// The time in seconds of the last progress worth mentioning, and how far the car was.
    milestone: (f32, f32),
}

impl Lap {
    /// Puts a driver with `brain` on the start line.
    #[must_use]
    pub fn new(brain: Brain, track: &Arc<Track>) -> Self {
        let start = track.samples[0];
        let car = Car::new(start.at, start.heading);
        let place = Place {
            distance: 0.0,
            offset: 0.0,
        };

        Self {
            senses: Senses::new(track, &car, place),
            track: Arc::clone(track),
            brain,
            car,
            place,
            thought: Thought::default(),
            status: Status::Driving,
            progress: 0.0,
            best: 0.0,
            steps: 0,
            milestone: (0.0, 0.0),
        }
    }

    /// Whether the lap has ended, one way or another.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.status != Status::Driving
    }

    /// Seconds since the start, or from start to end.
    #[must_use]
    pub fn time(&self) -> f32 {
        // In two halves, because `f32` has no lossless conversion from `u32`.
        let (high, low) = (self.steps >> 16, self.steps & 0xffff);
        let part = |n: u32| f32::from(u16::try_from(n).unwrap_or(u16::MAX));

        (part(high) * 65_536.0 + part(low)) * STEP
    }

    /// Drives on for one [`STEP`]; does nothing once the lap is over.
    pub fn advance(&mut self) {
        if self.is_over() {
            return;
        }

        if self.steps.is_multiple_of(REACTION) {
            self.senses = Senses::new(&self.track, &self.car, self.place);
            self.thought = self.brain.think(&self.senses.signals);
        }

        let surface = if self.place.is_on_road() {
            ASPHALT
        } else {
            GRASS
        };
        self.car.advance(self.thought.controls, surface);
        self.steps += 1;
        self.judge();
    }

    /// Finds out where the car is now, and whether that ends the lap.
    fn judge(&mut self) {
        let Some(place) = self.track.locate(self.car.at) else {
            self.status = Status::Crashed;
            return;
        };

        // The start line is nothing special: a step is much shorter than half a lap.
        let half = self.track.length / 2.0;
        let moved = place.distance - self.place.distance;
        self.progress += (moved + half).rem_euclid(self.track.length) - half;
        self.place = place;
        self.best = self.best.max(self.progress);

        let time = self.time();
        if self.best > self.milestone.1 + PROGRESS {
            self.milestone = (time, self.best);
        }
        if self.progress >= self.track.length {
            self.status = Status::Finished;
        } else if time > self.milestone.0 + PATIENCE || time > self.track.length / SLOWEST {
            self.status = Status::GaveUp;
        }
    }

    /// How good the lap is: the share of the track, plus a bonus for speed once that is all of
    /// it. So any finisher beats everybody else.
    #[must_use]
    pub fn score(&self) -> f64 {
        let score = if self.status == Status::Finished {
            1.0 + self.speed() / PAR
        } else {
            (self.best / self.track.length).clamp(0.0, 1.0)
        };

        f64::from(score)
    }

    /// Average speed along the road in m/s.
    #[must_use]
    pub fn speed(&self) -> f32 {
        self.best / self.time().max(STEP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::GENES;

    /// Drives a lap to its end.
    fn finish(genes: &[f64], seed: u64) -> Lap {
        let mut lap = Lap::new(Brain::new(genes), &Arc::new(Track::new(seed)));
        while !lap.is_over() {
            lap.advance();
        }

        lap
    }

    /// A brain without wishes stays where it is, and has to give up.
    #[test]
    fn idlers_get_nowhere() {
        let lap = finish(&[0.0; GENES], 1);

        assert_eq!(lap.status, Status::GaveUp);
        assert!(lap.score() < 0.01 && lap.time() < PATIENCE + 0.1);
    }

    /// Full throttle and no steering ends at the barrier, after some progress.
    #[test]
    fn going_straight_ends_at_the_barrier() {
        let mut genes = [0.0; GENES];
        genes[GENES - 1] = 5.0;
        let lap = finish(&genes, 1);

        assert_eq!(lap.status, Status::Crashed);
        assert!((0.005..0.5).contains(&lap.score()), "{}", lap.score());
    }
}
