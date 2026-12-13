//! The driver: senses that only know what is visible from the car, and a small brain.

use std::f32::consts::PI;

use glam::Vec2;

use crate::car::{Car, Controls};
use crate::track::{Board, HALF_WIDTH, Place, Track, wrap_angle};

/// The directions in which the driver looks for the edge of the road, in radians from straight
/// ahead, positive to the left. The outermost ones bound the viewing cone.
pub const GAZES: [f32; 7] = [1.05, 0.6, 0.25, 0.0, -0.25, -0.6, -1.05];
/// How far the driver sees the road, in metres.
pub const SIGHT: f32 = 70.0;
/// How far the driver sees boards, in metres. They are made for that.
pub const BOARD_SIGHT: f32 = 100.0;
/// How far ahead the driver guesses where the road leads, in metres.
const ANTICIPATION: f32 = 25.0;

/// The number of [senses](Senses::signals).
pub const SENSES: usize = GAZES.len() + 9;
/// The number of neurons between senses and controls.
pub const HIDDEN: usize = 8;
/// The number of [`Controls`].
pub const CONTROLS: usize = 2;
/// The number of genes: one weight per connection, and one bias per neuron.
pub const GENES: usize = HIDDEN * (SENSES + 1) + CONTROLS * (HIDDEN + 1);

/// What the senses are called, in the order of [`Senses::signals`].
pub const SENSE_NAMES: [&str; SENSES] = [
    "sight, far left",
    "sight, left",
    "sight, half left",
    "sight, ahead",
    "sight, half right",
    "sight, right",
    "sight, far right",
    "speed",
    "sliding",
    "spinning",
    "place on the road",
    "road direction",
    "road ahead",
    "board: near",
    "board: side",
    "board: corner",
];

/// The senses with a side, which is the sign of their signal. The [gazes](GAZES) have one too,
/// but there it is the order.
const SIDED: [usize; 7] = [8, 9, 10, 11, 12, 14, 15];

/// What a driver perceives at one moment, all from inside the car.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Senses {
    /// Metres of visible road in the direction of every [gaze](GAZES).
    pub sight: [f32; GAZES.len()],
    /// The next board, if it is in the viewing cone and close enough.
    pub board: Option<Board>,
    /// Everything as numbers of about `-1.0..=1.0`, the way the brain gets it.
    pub signals: [f32; SENSES],
}

impl Senses {
    /// Looks around from `car`, which is at `place`.
    #[must_use]
    pub fn new(track: &Track, car: &Car, place: Place) -> Self {
        let sight = GAZES.map(|gaze| track.look(car.at, car.heading + gaze, SIGHT));
        let seen = find_board(track, car, place);
        let direction = |ahead: f32| {
            let road = track.sample(place.distance + ahead).heading;

            (wrap_angle(road - car.heading) / 2.0).sin()
        };

        let [near, side, corner] = seen.map_or([0.0; 3], |(board, distance, bearing)| {
            [
                1.0 - distance / BOARD_SIGHT,
                bearing / GAZES[0],
                board.signal,
            ]
        });
        let mut signals = [0.0; SENSES];
        let (eyes, rest) = signals.split_at_mut(GAZES.len());
        for (signal, metres) in eyes.iter_mut().zip(sight) {
            // Close edges matter more than distant ones.
            *signal = (metres / SIGHT).sqrt();
        }
        rest.copy_from_slice(&[
            car.velocity.x / 30.0,
            car.velocity.y / 8.0,
            car.yaw_rate / 2.0,
            place.offset / HALF_WIDTH,
            direction(0.0),
            direction(ANTICIPATION),
            near,
            side,
            corner,
        ]);

        Self {
            sight,
            board: seen.map(|(board, ..)| board),
            signals,
        }
    }
}

/// The next board with its distance in metres and its bearing in radians, if one can see it.
fn find_board(track: &Track, car: &Car, place: Place) -> Option<(Board, f32, f32)> {
    let (board, along) = track.next_board(place.distance)?;
    let to_board = board.at - car.at;
    let (distance, bearing) = (
        to_board.length(),
        wrap_angle(to_board.to_angle() - car.heading),
    );

    // By road it can be much further than as the crow flies; such boards are not for us yet.
    let visible = along < BOARD_SIGHT * 1.5 && distance < BOARD_SIGHT && bearing.abs() < GAZES[0];

    visible.then_some((*board, distance, bearing))
}

/// A neural network with one hidden layer, which turns [`Senses`] into [`Controls`].
///
/// It [thinks](Brain::think) about every situation twice, the second time as if seen in a mirror,
/// and does what is in the middle. So it treats left and right alike, and what it learns in one
/// corner it can do in the opposite one. Without that, evolution soon settles for drivers that
/// follow one edge of the road all the time.
#[derive(Debug, Clone, PartialEq)]
pub struct Brain {
    /// For every hidden neuron its weights for the senses, and its bias.
    hidden: [[f32; SENSES + 1]; HIDDEN],
    /// For every control its weights for the hidden neurons, and its bias.
    controls: [[f32; HIDDEN + 1]; CONTROLS],
}

/// A thought: how active the hidden neurons are, not counting the mirror image, and what comes
/// of it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Thought {
    /// The hidden neurons, `-1.0..=1.0`.
    pub hidden: [f32; HIDDEN],
    /// What to do.
    pub controls: Controls,
}

impl Brain {
    /// Grows a brain from [`GENES`] genes, neuron by neuron.
    ///
    /// # Panics
    ///
    /// Panics if there are fewer genes.
    #[must_use]
    pub fn new(genes: &[f64]) -> Self {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "weights are small and need no precision"
        )]
        let gene = |i: usize| genes[i] as f32;
        let (first, second) = (SENSES + 1, HIDDEN + 1);

        Self {
            hidden: std::array::from_fn(|n| std::array::from_fn(|i| gene(n * first + i))),
            controls: std::array::from_fn(|n| {
                std::array::from_fn(|i| gene(HIDDEN * first + n * second + i))
            }),
        }
    }

    /// The weight from a sense to a hidden neuron.
    #[must_use]
    pub fn input_weight(&self, sense: usize, neuron: usize) -> f32 {
        self.hidden[neuron][sense]
    }

    /// The weight from a hidden neuron to a control, the steering wheel being the first.
    #[must_use]
    pub fn output_weight(&self, neuron: usize, control: usize) -> f32 {
        self.controls[control][neuron]
    }

    /// Reacts to what the driver senses, and does the mirrored thing in a mirrored situation.
    #[must_use]
    pub fn think(&self, signals: &[f32; SENSES]) -> Thought {
        let direct = self.think_once(signals);
        let mirrored = self.think_once(&mirror(signals)).controls;

        Thought {
            controls: Controls {
                wheel: (direct.controls.wheel - mirrored.wheel) / 2.0,
                pedal: f32::midpoint(direct.controls.pedal, mirrored.pedal),
            },
            ..direct
        }
    }

    /// One pass through the network.
    fn think_once(&self, signals: &[f32; SENSES]) -> Thought {
        let hidden = self.hidden.map(|weights| fire(&weights, signals));
        let [wheel, pedal] = self.controls.map(|weights| fire(&weights, &hidden));

        Thought {
            hidden,
            controls: Controls { wheel, pedal },
        }
    }
}

/// What the driver would sense with left and right swapped.
fn mirror(signals: &[f32; SENSES]) -> [f32; SENSES] {
    let mut mirrored = *signals;
    mirrored[..GAZES.len()].reverse();
    for i in SIDED {
        mirrored[i] = -mirrored[i];
    }

    mirrored
}

/// The activity of a neuron. The last of its weights is the bias.
fn fire(weights: &[f32], inputs: &[f32]) -> f32 {
    let (bias, weights) = weights.split_last().unwrap_or((&0.0, &[]));
    let sum: f32 = weights.iter().zip(inputs).map(|(w, x)| w * x).sum();

    (sum + bias).tanh()
}

/// The outline of what a driver sees of the road, as points around the car at `at` heading for
/// `heading`, from left to right.
#[must_use]
pub fn outline_sight(senses: &Senses, at: Vec2, heading: f32) -> [Vec2; GAZES.len()] {
    std::array::from_fn(|i| at + Vec2::from_angle(heading + GAZES[i]) * senses.sight[i])
}

const _: () = assert!(GAZES[0] < PI / 2.0, "drivers have no eyes in the back");

#[cfg(test)]
mod tests {
    use super::*;

    /// Senses do not know left from right: in a mirrored position, what is on the left in one
    /// is on the right in the other, and behind the car nothing is visible.
    #[test]
    fn senses_are_those_of_the_car() {
        let track = Track::new(3);
        let start = track.samples[0];
        let look = |offset: f32, turn: f32| {
            let side = Vec2::from_angle(start.heading).perp();
            let car = Car::new(start.at + side * offset, start.heading + turn);
            let place = track.locate(car.at).unwrap();

            Senses::new(&track, &car, place)
        };

        let (left, right) = (look(3.0, 0.0), look(-3.0, 0.0));
        assert!((left.sight[0] - right.sight[6]).abs() < 0.8);
        assert!((left.signals[10] + right.signals[10]).abs() < 0.1);
        assert!(look(0.0, 0.5).signals[11] < -0.2);
        assert!(look(0.0, PI).signals[11].abs() > 0.99);
    }

    /// Boards are seen from where one approaches the corner, and not once it is behind.
    #[test]
    fn boards_come_into_view() {
        let mut seen = 0;
        for seed in 0..10 {
            let track = Track::new(seed);
            for board in &track.boards {
                let sample = track.sample(board.distance - 40.0);
                let car = Car::new(sample.at, sample.heading);
                let place = track.locate(car.at).unwrap();
                seen += usize::from(Senses::new(&track, &car, place).board == Some(*board));
            }
        }
        assert!(seen > 40, "{seen}");
    }

    /// Whatever the genes, a driver does the same in left and right corners. The mirrored
    /// situation comes from a mirrored car on a straight, not from the code under test.
    #[test]
    fn drivers_have_no_favourite_side() {
        let genes: Vec<f64> = (0..GENES)
            .map(|i| (f64::from(crate::count(i)) * 1.7).sin())
            .collect();
        let brain = Brain::new(&genes);
        let mut track = Track::new(3);
        // Without boards, the start is the same in the mirror as far as the driver can see.
        track.boards.clear();
        let start = track.samples[0];
        let react = |side: f32| {
            let across = Vec2::from_angle(start.heading).perp();
            let mut car = Car::new(
                start.at + across * 2.0 * side,
                start.heading + PI / 2.0 * side,
            );
            car.velocity = Vec2::new(9.0, 2.0 * side);
            car.yaw_rate = 0.7 * side;
            let place = track.locate(car.at).unwrap();

            brain
                .think(&Senses::new(&track, &car, place).signals)
                .controls
        };

        let (left, right) = (react(1.0), react(-1.0));
        assert!(left.wheel.abs() > 0.02, "{left:?}");
        assert!(
            (left.wheel + right.wheel).abs() < 0.05,
            "{left:?} {right:?}"
        );
        assert!(
            (left.pedal - right.pedal).abs() < 0.05,
            "{left:?} {right:?}"
        );
    }

    /// Every gene has its place in the brain.
    #[test]
    fn genes_become_weights() {
        let genes: Vec<f64> = (0..GENES).map(|i| f64::from(crate::count(i))).collect();
        let brain = Brain::new(&genes);

        assert!((brain.input_weight(2, 1) - crate::count(SENSES + 3)).abs() < f32::EPSILON);
        let last = brain.controls[CONTROLS - 1][HIDDEN];
        assert!((last - crate::count(GENES - 1)).abs() < f32::EPSILON);
    }
}
