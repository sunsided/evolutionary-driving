//! The car: four wheels seen as two, with tyres that slide.
//!
//! This is the dynamic single-track model. Each axle has one tyre, and its grip is limited by
//! the weight on it, which shifts to the rear under power and to the front under braking.
//! Whatever a tyre spends on pushing or braking is missing for cornering, so braking too late
//! sends the car straight on, and too much power in a corner sends the tail out.

use glam::Vec2;

/// Seconds per simulation step.
pub const STEP: f32 = 1.0 / 120.0;
/// Length and width of the body in metres.
pub const SIZE: Vec2 = Vec2::new(4.4, 2.0);
/// The front wheels turn at most this far, in radians.
pub const MAX_STEER: f32 = 0.55;

/// Mass in kilograms.
const MASS: f32 = 1100.0;
/// Resistance against turning in kg m².
const INERTIA: f32 = 1500.0;
/// From the centre of mass to the front axle, in metres.
const FRONT: f32 = 1.25;
/// From the centre of mass to the rear axle, in metres.
const REAR: f32 = 1.3;
/// Height of the centre of mass in metres.
const HEIGHT: f32 = 0.45;
/// Gravity in m/s².
const GRAVITY: f32 = 9.81;
/// Most force of the engine in newtons; it drives the rear wheels.
const ENGINE_FORCE: f32 = 7000.0;
/// Most power of the engine in watts; it limits the force at speed.
const ENGINE_POWER: f32 = 170_000.0;
/// Force of the brakes in newtons.
const BRAKE_FORCE: f32 = 13_000.0;
/// Share of the brake force at the front.
const BRAKE_BALANCE: f32 = 0.62;
/// Air resistance in N/(m/s)².
const DRAG: f32 = 0.9;
/// How fast the front wheels turn, in radians per second.
const STEER_RATE: f32 = 3.0;
/// Below this speed in m/s, slip angles are underestimated; else they explode at a standstill.
const SLOW: f32 = 3.0;
/// How quickly the side force of a tyre builds up with its slip angle.
const STIFFNESS: f32 = 11.0;
/// How much of the side force is lost again in a full slide.
const SHAPE: f32 = 1.45;
/// The slip angle with the most side force, in radians; beyond it, the tyre slides.
const PEAK_SLIP: f32 = 0.17;

/// What is under the wheels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surface {
    /// The most force of a tyre, relative to the weight on it.
    pub grip: f32,
    /// Rolling resistance in newtons.
    pub resistance: f32,
}

/// The road.
pub const ASPHALT: Surface = Surface {
    grip: 1.1,
    resistance: 150.0,
};
/// What is next to the road.
pub const GRASS: Surface = Surface {
    grip: 0.5,
    resistance: 2200.0,
};

/// What the driver does.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Controls {
    /// The steering wheel, from `-1.0` (right) to `1.0` (left).
    pub wheel: f32,
    /// The pedals, from `-1.0` (full brakes) to `1.0` (full throttle).
    pub pedal: f32,
}

/// A car in motion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Car {
    /// Centre of mass in metres.
    pub at: Vec2,
    /// Where the nose points, in radians.
    pub heading: f32,
    /// Speed in m/s in the car's own frame: forwards, and to the left.
    pub velocity: Vec2,
    /// Turn to the left in radians per second.
    pub yaw_rate: f32,
    /// Angle of the front wheels in radians, positive to the left.
    pub steer: f32,
    /// How much the rear tyres slide, from `0.0` (they grip) to `1.0`.
    pub skid: f32,
    /// Forward acceleration in the last step in m/s²; it shifts the weight.
    acceleration: f32,
}

impl Car {
    /// Parks a car.
    #[must_use]
    pub fn new(at: Vec2, heading: f32) -> Self {
        Self {
            at,
            heading,
            velocity: Vec2::ZERO,
            yaw_rate: 0.0,
            steer: 0.0,
            skid: 0.0,
            acceleration: 0.0,
        }
    }

    /// Drives on for one [`STEP`].
    pub fn advance(&mut self, controls: Controls, surface: Surface) {
        let wanted = controls.wheel.clamp(-1.0, 1.0) * MAX_STEER;
        let turn = STEER_RATE * STEP;
        self.steer += (wanted - self.steer).clamp(-turn, turn);

        let (front, rear) = self.tyre_forces(controls.pedal.clamp(-1.0, 1.0), surface);
        self.accelerate(front, rear, surface);
        self.heading += self.yaw_rate * STEP;
        self.at += Vec2::from_angle(self.heading).rotate(self.velocity) * STEP;
    }

    /// The forces on the car at the front and the rear axle, in its own frame.
    fn tyre_forces(&mut self, pedal: f32, surface: Surface) -> (Vec2, Vec2) {
        let Vec2 { x: speed, y: drift } = self.velocity;
        let shift = HEIGHT * self.acceleration;
        let per_metre = MASS / (FRONT + REAR);
        let front_grip = surface.grip * (per_metre * (GRAVITY * REAR - shift)).max(0.0);
        let rear_grip = surface.grip * (per_metre * (GRAVITY * FRONT + shift)).max(0.0);

        let engine = ENGINE_FORCE.min(ENGINE_POWER / speed.max(1.0)) * pedal.max(0.0);
        // Fades out at a standstill, so that the brakes don't push the car backwards.
        let brakes = BRAKE_FORCE * pedal.min(0.0) * speed / (speed.abs() + 0.5);

        let forward = speed.abs().max(SLOW);
        let front_slip = (drift + FRONT * self.yaw_rate).atan2(forward) - self.steer;
        let rear_slip = (drift - REAR * self.yaw_rate).atan2(forward);
        let front = tyre(front_grip, brakes * BRAKE_BALANCE, front_slip);
        let rear = tyre(
            rear_grip,
            engine + brakes * (1.0 - BRAKE_BALANCE),
            rear_slip,
        );
        self.skid = if self.velocity.length() > SLOW {
            ((rear_slip.abs() - PEAK_SLIP) / PEAK_SLIP).clamp(0.0, 1.0)
        } else {
            0.0
        };

        (Vec2::from_angle(self.steer).rotate(front), rear)
    }

    /// Applies the forces of the tyres, and the resistance of air and ground.
    fn accelerate(&mut self, front: Vec2, rear: Vec2, surface: Surface) {
        let Vec2 { x: speed, y: drift } = self.velocity;
        let resistance =
            DRAG * speed * speed.abs() + surface.resistance * speed / (speed.abs() + 1.0);
        let force = front + rear - Vec2::new(resistance, 0.0);
        self.acceleration = force.x / MASS;

        // The frame turns with the car.
        let turning = Vec2::new(drift, -speed) * self.yaw_rate;
        self.velocity += (force / MASS + turning) * STEP;
        self.yaw_rate += (FRONT * front.y - REAR * rear.y) / INERTIA * STEP;
    }
}

/// The force of a tyre along and across its direction: `push` as far as `grip` (both in
/// newtons) allows, and with the rest, whatever `slip` (in radians) asks for.
fn tyre(grip: f32, push: f32, slip: f32) -> Vec2 {
    /// Share of the grip for the push, at most, so that a little control remains.
    const MOST: f32 = 0.95;

    let push = push.clamp(-grip * MOST, grip * MOST);
    let side = (grip * grip - push * push).sqrt();

    Vec2::new(push, -side * (SHAPE * (STIFFNESS * slip).atan()).sin())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Drives a car for some seconds.
    fn drive(car: &mut Car, seconds: f32, wheel: f32, pedal: f32) {
        let mut time = 0.0;
        while time < seconds {
            car.advance(Controls { wheel, pedal }, ASPHALT);
            time += STEP;
        }
    }

    /// The figures are those of a sports car, and it stops where it is told to.
    #[test]
    fn it_accelerates_and_brakes() {
        let mut car = Car::new(Vec2::ZERO, 0.0);
        drive(&mut car, 5.0, 0.0, 1.0);
        assert!((20.0..32.0).contains(&car.velocity.x), "{car:?}");
        drive(&mut car, 60.0, 0.0, 1.0);
        assert!((50.0..60.0).contains(&car.velocity.x), "{car:?}");

        drive(&mut car, 10.0, 0.0, -1.0);
        assert!(car.velocity.length() < 0.5, "{car:?}");
        assert!(car.at.y.abs() < 0.01);
    }

    /// Slow cars go where the wheels point. Fast ones cannot corner harder than the tyres allow.
    #[test]
    fn grip_limits_corners() {
        let mut slow = Car::new(Vec2::ZERO, 0.0);
        slow.velocity.x = 5.0;
        drive(&mut slow, 1.0, 0.3, 0.1);
        let expected = slow.velocity.x * (0.3 * MAX_STEER).tan() / (FRONT + REAR);
        assert!((slow.yaw_rate / expected - 1.0).abs() < 0.2, "{slow:?}");

        let mut fast = Car::new(Vec2::ZERO, 0.0);
        fast.velocity.x = 30.0;
        let over_ground = |car: &Car| Vec2::from_angle(car.heading).rotate(car.velocity);
        for _ in 0..240 {
            let before = over_ground(&fast);
            drive(&mut fast, STEP * 0.5, 1.0, 0.0);
            let pull = (over_ground(&fast) - before).length() / STEP;

            // Air and ground add a little to what the tyres can do.
            assert!(pull < ASPHALT.grip * GRAVITY + 1.0, "{pull} {fast:?}");
        }
    }

    /// Full power in a corner makes the tail slide, a light foot does not.
    #[test]
    fn power_makes_the_tail_slide() {
        let skid = |pedal| {
            let mut car = Car::new(Vec2::ZERO, 0.0);
            car.velocity.x = 11.0;
            (0..10)
                .map(|_| {
                    drive(&mut car, 0.2, 0.4, pedal);
                    car.skid
                })
                .fold(0.0, f32::max)
        };

        assert!(skid(1.0) > 0.5, "{}", skid(1.0));
        assert!(skid(0.1) < 0.1, "{}", skid(0.1));
    }

    /// Nothing a driver does makes the numbers explode.
    #[test]
    fn it_survives_wild_driving() {
        let mut car = Car::new(Vec2::ZERO, 0.0);
        for i in 0..60_000_u16 {
            let controls = Controls {
                wheel: if i % 77 < 40 { 1.0 } else { -1.0 },
                pedal: if i % 310 < 220 { 1.0 } else { -1.0 },
            };
            car.advance(controls, if i % 500 < 100 { GRASS } else { ASPHALT });

            assert!(
                car.velocity.length() < 65.0 && car.yaw_rate.abs() < 12.0,
                "{car:?}"
            );
        }
    }
}
