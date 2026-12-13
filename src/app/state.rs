//! What the app knows about the experiment, and how it moves on.

use std::time::Duration;

use evolutionary_driving::evolution::{Evolution, Generation, Settings};

use super::race::Race;

/// How much of every frame belongs to the evolution, as long as it has something to do. It
/// leaves a few milliseconds at 60 Hz.
const SLICE: Duration = Duration::from_millis(8);

/// The figures of one generation that the chart shows.
#[derive(Debug, Clone, Copy)]
pub struct Progress {
    /// How many of the exam tracks the champion got around.
    pub finished: usize,
    /// The average speed on those, in m/s.
    pub speed: f32,
}

/// Everything there is to show.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent switches, every combination makes sense"
)]
pub struct State {
    /// The evolution. Its knobs are the ones in the panel.
    pub evolution: Evolution,
    /// Seed for the next fresh start.
    pub seed: u64,
    /// Every generation of the experiment in figures.
    pub progress: Vec<Progress>,
    /// The latest generation, waiting for the current race to end.
    next: Option<Generation>,
    /// The race on the screen.
    pub race: Race,
    /// Seconds of race per second.
    pub speed: f32,
    /// Whether the evolution goes on during races, instead of staying one generation ahead.
    pub turbo: bool,
    /// Whether the next generation must not wait for the end of the race.
    impatient: bool,
    /// Whether the camera stays close to one car, instead of showing the whole track.
    pub follow: bool,
    /// Whether the controls are open; only small windows can close them.
    pub controls_open: bool,
}

impl State {
    /// Starts an experiment from `seed`.
    pub fn new(seed: u64) -> Self {
        Self {
            evolution: Evolution::new(Settings::default(), seed),
            seed,
            progress: Vec::new(),
            next: None,
            race: Race::default(),
            speed: 1.5,
            turbo: false,
            impatient: false,
            follow: false,
            controls_open: false,
        }
    }

    /// One frame: evolves a little, if that is due, and runs the race.
    pub fn update(&mut self, dt: f32) {
        if self.turbo || self.next.is_none() {
            self.evolve();
        }

        self.race.advance(dt * self.speed);
        if (self.impatient || self.race.is_over())
            && let Some(generation) = self.next.take()
        {
            self.impatient = false;
            self.race.start(generation);
        } else if self.race.is_over() {
            // The next generation is late.
            self.race.restart();
        }
    }

    /// Works on the evolution for a moment.
    fn evolve(&mut self) {
        if let Some(generation) = self.evolution.work(SLICE) {
            self.progress.push(Progress {
                finished: generation.exam.finished,
                speed: generation.exam.speed,
            });
            self.next = Some(generation);
        }
    }

    /// Shows the next generation as soon as it is there.
    pub fn hurry(&mut self) {
        self.impatient = true;
    }

    /// Starts over with the current seed and settings.
    pub fn restart(&mut self) {
        self.evolution = Evolution::new(self.evolution.settings, self.seed);
        self.progress.clear();
        self.next = None;
        self.race = Race::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Updates until `done`.
    fn run(state: &mut State, done: impl Fn(&State) -> bool) {
        while !done(state) {
            state.update(0.1);
        }
    }

    /// The number of the generation on the screen.
    fn racing(state: &State) -> Option<usize> {
        state.race.generation().map(|g| g.number)
    }

    /// Without turbo, every generation races, and the evolution stays one ahead.
    #[test]
    fn every_generation_is_shown() {
        let mut state = State::new(1);
        state.speed = 20.0;
        for number in 0..4 {
            run(&mut state, |s| racing(s) == Some(number));
            assert!(state.progress.len() <= number + 2);
        }
    }

    /// Turbo leaves the race alone, and the race after that is between the latest.
    #[test]
    fn turbo_skips_generations() {
        let mut state = State::new(1);
        state.turbo = true;
        state.speed = 0.0;
        run(&mut state, |s| s.progress.len() > 4);
        assert_eq!(racing(&state), Some(0));

        state.hurry();
        run(&mut state, |s| racing(s) != Some(0));
        assert!(racing(&state) >= Some(4));
    }

    /// After a restart nothing of the old experiment is left.
    #[test]
    fn restarts_are_clean() {
        let mut state = State::new(1);
        run(&mut state, |s| s.progress.len() > 1);
        state.seed = 2;
        state.restart();
        assert!(state.progress.is_empty() && state.race.generation().is_none());

        run(&mut state, |s| racing(s).is_some());
        assert_eq!(racing(&state), Some(0));
    }
}
