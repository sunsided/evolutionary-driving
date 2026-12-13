//! Evolves drivers that race skidding cars around generated tracks.
//!
//! This library is the headless half: it knows nothing about windows or drawing. The binary
//! shows what it produces.
//!
//! ```mermaid
//! graph LR
//!     layout[track::layout: lakes, Theta*, clothoids] --> track[track: road, boards]
//!     track --> senses[driver: senses]
//!     genes --> brain[driver: brain]
//!     senses --> brain
//!     brain -- wheel, pedal --> car[car: tyres that slide]
//!     car --> lap[lap: one car on one track]
//!     track --> lap
//!     lap --> evolution[evolution: select, cross, mutate]
//!     evolution --> genes
//! ```

pub mod car;
pub mod driver;
pub mod evolution;
pub mod lap;
pub mod track;

/// A small count as `f32`, for layout, averages and interpolation.
#[must_use]
pub fn count(n: usize) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "counts of cars, samples, weights and generations are far below 2^24"
    )]
    let n = n as f32;

    n
}
