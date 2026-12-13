//! Evolves without a window and prints one line per generation:
//! `cargo run --release --example evolve -- [generations] [seed] [this]`, the last one to stay
//! on one track.

use std::time::Instant;

use evolutionary_driving::evolution::{Courses, EXAM, Evolution, Settings};

/// Runs the experiment described by the command line.
fn main() {
    let mut args = std::env::args().skip(1);
    let generations = args.next().and_then(|a| a.parse().ok()).unwrap_or(50);
    let seed = args.next().and_then(|a| a.parse().ok()).unwrap_or(1);
    let mut settings = Settings::default();
    if args.next().is_some_and(|a| a == "this") {
        settings.courses = Courses::This;
    }

    let start = Instant::now();
    let mut evolution = Evolution::new(settings, seed);
    for _ in 0..generations {
        let generation = evolution.complete();
        let best = generation.contenders[0].results;
        println!(
            "gen {:3}  score {:5.3}  finished {}/{}  {:4.1} m/s   exam {:5.3}  {:2}/{EXAM}  \
             {:4.1} m/s   {:5.1} s elapsed",
            generation.number,
            best.score,
            best.finished,
            generation.tracks.len(),
            best.speed,
            generation.exam.score,
            generation.exam.finished,
            generation.exam.speed,
            start.elapsed().as_secs_f32(),
        );
    }
}
