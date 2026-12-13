//! One generation of drivers after another, in slices of time that fit between two frames.
//!
//! ```mermaid
//! graph LR
//!     R[race: everybody on every track] --> S[sort by score]
//!     S --> E[exam: the champion on unseen tracks]
//!     S --> B[breed: elites, tournament, crossover, mutation]
//!     B --> R
//! ```
//!
//! On a single track, drivers learn that track by heart. With [`Courses::Any`], every generation
//! therefore gets new ones, and the average counts. How well a champion drives in general shows
//! in the exam: [`EXAM`] tracks that nobody is bred on.
//!
//! The genetic algorithm of [`evolutionary_planning::ga`] scores genomes one at a time and runs
//! to its end. This one needs to score them in parallel or bit by bit, so it is put together
//! from the same operators.

use std::sync::Arc;
use std::time::Duration;

use evolutionary_planning::SplitMix64;
use evolutionary_planning::operators::real::{Bounds, Clamp, Gaussian, UniformReset};
use evolutionary_planning::operators::selection::{Selection, Tournament};
use evolutionary_planning::operators::sequence::UniformCrossover;
use evolutionary_planning::operators::{Initializer, Variation, mix};
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use web_time::Instant;

use crate::driver::{Brain, GENES};
use crate::lap::{Lap, Status};
use crate::track::Track;

/// Tracks per generation with [`Courses::Any`].
const COURSES: usize = 3;
/// Tracks in the exam.
pub const EXAM: usize = 10;
/// Drivers that go on to the next generation as they are.
pub const ELITES: usize = 4;
/// Weights of the first generation are in `-FIRST..=FIRST`.
const FIRST: f64 = 1.0;
/// Weights never leave `-LAST..=LAST`.
const LAST: f64 = 6.0;
/// Share of children with two parents.
const CROSSOVER: f64 = 0.6;
/// Share of the mutations that redraw weights instead of nudging them.
const REDRAWN: f64 = 0.1;
/// Laps that are driven at the same time. The browser has only one thread, and fewer laps in
/// progress need less memory.
const CONCURRENT: usize = if cfg!(target_arch = "wasm32") { 1 } else { 64 };
/// Simulation steps between two looks at the clock. Threads need more to do than the browser, or
/// they mostly wait for each other.
const STRIDE: usize = if cfg!(target_arch = "wasm32") {
    240
} else {
    1200
};

/// Identifies a driver within an experiment.
pub type DriverId = u64;

/// Where the drivers have to prove themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Courses {
    /// On one track, the same in every generation.
    This,
    /// On several tracks that are new in every generation.
    Any,
}

impl Courses {
    /// The tracks for generation `number` of the experiment with `seed`.
    fn lay_out(self, seed: u64, number: usize) -> Vec<Arc<Track>> {
        let (first, amount) = match self {
            Self::This => (seed, 1),
            Self::Any => (seed.wrapping_add((number * COURSES) as u64), COURSES),
        };

        (0..)
            .take(amount)
            .map(|i| Arc::new(Track::new(first.wrapping_add(i))))
            .collect()
    }
}

/// The knobs of the evolution; changes apply from the next generation on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Where to drive.
    pub courses: Courses,
    /// Drivers per generation, more than [`ELITES`].
    pub population: usize,
    /// Expected share of weights that change in a child.
    pub mutation_rate: f64,
    /// How much they change; weights are mostly between `-2` and `2`.
    pub mutation_size: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            courses: Courses::Any,
            population: 60,
            mutation_rate: 0.1,
            mutation_size: 0.4,
        }
    }
}

/// Somebody who wants to drive.
#[derive(Debug, Clone, PartialEq)]
pub struct Driver {
    /// Unique within the experiment.
    pub id: DriverId,
    /// The generation it was bred for.
    pub born: usize,
    /// The weights of its [`Brain`].
    pub genes: Vec<f64>,
}

impl Driver {
    /// Puts the driver on the start line of `track`.
    #[must_use]
    pub fn enter(&self, track: &Arc<Track>) -> Lap {
        Lap::new(Brain::new(&self.genes), track)
    }
}

/// A driver with its results.
#[derive(Debug, Clone, PartialEq)]
pub struct Contender {
    /// The driver.
    pub driver: Driver,
    /// Its results on the tracks of the generation.
    pub results: Results,
}

/// Results on several tracks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Results {
    /// The average [score](Lap::score).
    pub score: f64,
    /// How many tracks the driver got around.
    pub finished: usize,
    /// The average speed on those, in m/s; `0.0` if there are none.
    pub speed: f32,
}

impl Results {
    /// Sums up finished `laps`.
    fn new(laps: &[Lap]) -> Self {
        let finishers = || laps.iter().filter(|lap| lap.status == Status::Finished);
        let finished = finishers().count();
        let amount = f64::from(crate::count(laps.len()));

        Self {
            score: laps.iter().map(Lap::score).sum::<f64>() / amount,
            finished,
            speed: finishers().map(Lap::speed).fold(0.0, |a, b| a + b)
                / crate::count(finished.max(1)),
        }
    }
}

/// A generation that has driven.
#[derive(Debug, Clone, PartialEq)]
pub struct Generation {
    /// Counts from `0`, the random founders.
    pub number: usize,
    /// Everybody, best first. Never empty.
    pub contenders: Vec<Contender>,
    /// The tracks they drove. Never empty.
    pub tracks: Vec<Arc<Track>>,
    /// How the champion did in the exam.
    pub exam: Results,
}

/// What is going on right now.
enum Stage {
    /// Everybody drives. The laps of a driver are next to each other.
    Race(Vec<Lap>),
    /// The champion takes the exam.
    Exam {
        /// Everybody, best first.
        contenders: Vec<Contender>,
        /// The laps of the champion.
        laps: Vec<Lap>,
    },
}

/// The evolution of drivers.
pub struct Evolution {
    /// The knobs.
    pub settings: Settings,
    /// Decides the tracks, see [`Courses::lay_out`].
    seed: u64,
    /// Source of all other randomness.
    rng: SplitMix64,
    /// The id of the next driver.
    next_id: DriverId,
    /// The number of the current generation.
    number: usize,
    /// The current generation.
    drivers: Vec<Driver>,
    /// The tracks of the current generation.
    tracks: Vec<Arc<Track>>,
    /// The tracks of the exam.
    exam: Vec<Arc<Track>>,
    /// What the current generation is doing.
    stage: Stage,
}

impl Evolution {
    /// Starts from scratch; `seed` decides everything that follows.
    #[must_use]
    pub fn new(settings: Settings, seed: u64) -> Self {
        let mut rng = SplitMix64::new(seed);
        let mut random = Bounds::uniform(GENES, -FIRST, FIRST);
        let drivers = (0..)
            .take(settings.population)
            .map(|id| Driver {
                id,
                born: 0,
                genes: random.initialize(&mut rng),
            })
            .collect();
        // Nobody gets there by counting up from a seed of their own.
        let exam = (0..)
            .take(EXAM)
            .map(|i| Arc::new(Track::new(u64::MAX - i)))
            .collect();
        let mut evolution = Self {
            settings,
            seed,
            rng,
            next_id: settings.population as DriverId,
            number: 0,
            drivers,
            tracks: Vec::new(),
            exam,
            stage: Stage::Race(Vec::new()),
        };
        evolution.line_up();

        evolution
    }

    /// Puts the current generation on the start lines.
    fn line_up(&mut self) {
        self.tracks = self.settings.courses.lay_out(self.seed, self.number);
        let laps = (self.drivers.iter())
            .flat_map(|driver| self.tracks.iter().map(|track| driver.enter(track)))
            .collect();

        self.stage = Stage::Race(laps);
    }

    /// Lets everybody drive on for about as long as `slice`. Returns the generation if that
    /// completed it, and has already bred the next one then.
    pub fn work(&mut self, slice: Duration) -> Option<Generation> {
        let start = Instant::now();
        loop {
            let (Stage::Race(laps) | Stage::Exam { laps, .. }) = &mut self.stage;
            if drive_on(laps) {
                let generation = self.conclude_stage();
                if generation.is_some() {
                    return generation;
                }
            }

            if start.elapsed() >= slice {
                return None;
            }
        }
    }

    /// Works until the current generation is complete.
    ///
    /// # Panics
    ///
    /// Never: every lap ends.
    pub fn complete(&mut self) -> Generation {
        self.work(Duration::MAX)
            .expect("only the clock ends work early")
    }

    /// Moves on once nobody drives any more: from the race to the exam, from there to the
    /// race of the next generation.
    fn conclude_stage(&mut self) -> Option<Generation> {
        match std::mem::replace(&mut self.stage, Stage::Race(Vec::new())) {
            Stage::Race(laps) => {
                let contenders = self.rank(&laps);
                let champion = &contenders[0].driver;
                let laps = self
                    .exam
                    .iter()
                    .map(|track| champion.enter(track))
                    .collect();
                self.stage = Stage::Exam { contenders, laps };

                None
            }
            Stage::Exam { contenders, laps } => {
                let generation = Generation {
                    number: self.number,
                    exam: Results::new(&laps),
                    tracks: std::mem::take(&mut self.tracks),
                    contenders,
                };
                self.number += 1;
                self.breed(&generation.contenders);
                self.line_up();

                Some(generation)
            }
        }
    }

    /// Sorts the current generation by what its `laps` were worth.
    fn rank(&mut self, laps: &[Lap]) -> Vec<Contender> {
        let drivers = std::mem::take(&mut self.drivers).into_iter();
        let mut contenders: Vec<Contender> = drivers
            .zip(laps.chunks(self.tracks.len()))
            .map(|(driver, laps)| Contender {
                driver,
                results: Results::new(laps),
            })
            .collect();
        contenders.sort_by(|a, b| b.results.score.total_cmp(&a.results.score));

        contenders
    }

    /// Makes the next generation out of the last one, which is sorted.
    fn breed(&mut self, contenders: &[Contender]) {
        let Settings {
            population,
            mutation_rate,
            mutation_size,
            ..
        } = self.settings;
        let rate = Some(mutation_rate);
        let bounds = Bounds::uniform(GENES, -LAST, LAST);
        let mut variation = Variation {
            init: (),
            crossover: UniformCrossover::default(),
            mutation: mix(
                Gaussian {
                    sigma: mutation_size,
                    rate,
                },
                1.0 - REDRAWN,
                UniformReset {
                    bounds: Bounds::uniform(GENES, -2.0 * FIRST, 2.0 * FIRST),
                    rate,
                },
                REDRAWN,
            ),
            repair: Clamp(bounds),
        };
        let costs: Vec<f64> = contenders.iter().map(|c| -c.results.score).collect();
        let mut parents = Vec::new();
        Tournament { size: 3 }.select(&costs, population + 1, &mut self.rng, &mut parents);

        self.drivers = (contenders.iter().take(ELITES))
            .map(|c| c.driver.clone())
            .collect();
        for pair in parents.as_chunks::<2>().0 {
            let [a, b] = pair.map(|i| &contenders[i].driver.genes);
            for genes in variation.breed(a, b, CROSSOVER, 1.0, &mut self.rng) {
                self.drivers.push(Driver {
                    id: self.next_id,
                    born: self.number,
                    genes,
                });
                self.next_id += 1;
            }
        }
        self.drivers.truncate(population);
    }
}

/// Moves the first few `laps` that are not over, on all cores if there are any. Returns whether
/// all of them are over now.
fn drive_on(laps: &mut [Lap]) -> bool {
    let mut running: Vec<&mut Lap> = laps
        .iter_mut()
        .filter(|lap| !lap.is_over())
        .take(CONCURRENT)
        .collect();
    if running.is_empty() {
        return true;
    }

    #[cfg(not(target_arch = "wasm32"))]
    let running = running.par_iter_mut();
    #[cfg(target_arch = "wasm32")]
    let running = running.iter_mut();
    running.for_each(|lap| (0..STRIDE).for_each(|_| lap.advance()));

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settings for small experiments.
    fn small(courses: Courses) -> Settings {
        Settings {
            courses,
            population: 24,
            ..Settings::default()
        }
    }

    /// On one track, champions never get worse and soon get much better.
    #[test]
    fn evolution_makes_progress() {
        let mut evolution = Evolution::new(small(Courses::This), 1);
        let scores: Vec<f64> = (0..20)
            .map(|_| evolution.complete().contenders[0].results.score)
            .collect();

        assert!(scores.is_sorted(), "{scores:?}");
        assert!(scores[19] > 2.0 * scores[0], "{scores:?}");
    }

    /// A seed reproduces everything, also if the work is done in the smallest of slices.
    #[test]
    fn slices_add_up_to_the_same_evolution() {
        let mut whole = Evolution::new(small(Courses::Any), 5);
        let mut sliced = Evolution::new(small(Courses::Any), 5);
        for _ in 0..3 {
            let generation = std::iter::repeat_with(|| sliced.work(Duration::ZERO))
                .flatten()
                .next();

            assert_eq!(generation, Some(whole.complete()));
        }
    }

    /// Every generation has the size it should have, the best of the last one in it, and tracks
    /// of its own.
    #[test]
    fn bookkeeping_adds_up() {
        let mut evolution = Evolution::new(small(Courses::Any), 2);
        let mut last = evolution.complete();
        assert_eq!(last.contenders.len(), 24);
        for population in [31, 10] {
            // Applies to the generation after the one that is already on its way.
            evolution.settings.population = population;
            evolution.complete();
            let next = evolution.complete();
            assert_eq!(next.contenders.len(), population);
            assert_eq!(next.tracks.len(), COURSES);
            assert!(next.tracks.iter().all(|t| !last.tracks.contains(t)));
            last = next;
        }

        let next = evolution.complete();
        for elite in &last.contenders[..ELITES] {
            assert!(next.contenders.iter().any(|c| c.driver == elite.driver));
        }
        assert_eq!(next.number, 5);
    }
}
