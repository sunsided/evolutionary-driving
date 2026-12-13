//! The neural network of a driver at work.

use evolutionary_driving::count;
use evolutionary_driving::driver::{Brain, CONTROLS, HIDDEN, SENSE_NAMES, SENSES, Senses, Thought};
use evolutionary_driving::lap::Lap;
use game_toolkit::prelude::egui;

use super::ink::{CORAL, INK, MUTED, PAPER, TEAL};
use super::panel::to_egui;

/// Height of the drawing in points.
const HEIGHT: f32 = 232.0;

/// Draws the brain of the driver of `lap`, from its senses on the left to its controls on the
/// right.
pub fn show(ui: &mut egui::Ui, lap: &Lap) {
    let size = egui::vec2(ui.available_width(), HEIGHT);
    let (response, painter) = ui.allocate_painter(size, egui::Sense::hover());
    let diagram = Diagram {
        painter,
        area: response.rect,
    };

    diagram.draw_links(&lap.brain, &lap.senses, &lap.thought);
    diagram.draw_senses(&lap.senses);
    for (n, activity) in lap.thought.hidden.iter().enumerate() {
        diagram.dot(neuron(n), *activity);
    }
    diagram.draw_controls(&lap.thought);
}

/// A place in the diagram, as shares of its width and height.
type Node = (f32, f32);

/// The middle of slot `i` of `amount` from top to bottom.
fn slot(i: usize, amount: usize) -> f32 {
    (count(i) + 0.5) / count(amount)
}

/// Where a sense is.
fn sense(i: usize) -> Node {
    (0.46, slot(i, SENSES))
}

/// Where a hidden neuron is.
fn neuron(i: usize) -> Node {
    (0.66, slot(i, HIDDEN))
}

/// Where a control is.
fn control(i: usize) -> Node {
    (0.82, slot(i, CONTROLS))
}

/// Something to draw the brain on.
struct Diagram {
    /// egui's painter.
    painter: egui::Painter,
    /// The space for the diagram.
    area: egui::Rect,
}

impl Diagram {
    /// The position of a node in points.
    fn place(&self, (x, y): Node) -> egui::Pos2 {
        self.area.min + self.area.size() * egui::vec2(x, y)
    }

    /// All connections. They are as strong as the signals that pass through them.
    fn draw_links(&self, brain: &Brain, senses: &Senses, thought: &Thought) {
        for (n, activity) in thought.hidden.iter().enumerate() {
            for (i, signal) in senses.signals.iter().enumerate() {
                self.link(sense(i), neuron(n), signal * brain.input_weight(i, n));
            }
            for c in 0..CONTROLS {
                let signal = activity * brain.output_weight(n, c);
                self.link(neuron(n), control(c), signal);
            }
        }
    }

    /// The senses with their names.
    fn draw_senses(&self, senses: &Senses) {
        for (i, (signal, name)) in senses.signals.iter().zip(SENSE_NAMES).enumerate() {
            self.dot(sense(i), *signal);
            let at = self.place(sense(i)) - egui::vec2(8.0, 0.0);
            self.label(at, egui::Align2::RIGHT_CENTER, name);
        }
    }

    /// The controls with the names of what they do right now.
    fn draw_controls(&self, thought: &Thought) {
        let controls = thought.controls;
        let wheel = ["left", "right"][usize::from(controls.wheel < 0.0)];
        let pedal = ["throttle", "brake"][usize::from(controls.pedal < 0.0)];
        for (c, (activity, name)) in [(controls.wheel, wheel), (controls.pedal, pedal)]
            .into_iter()
            .enumerate()
        {
            self.dot(control(c), activity);
            let at = self.place(control(c)) + egui::vec2(8.0, 0.0);
            self.label(at, egui::Align2::LEFT_CENTER, name);
        }
    }

    /// A connection that carries `signal`.
    fn link(&self, from: Node, to: Node, signal: f32) {
        let color = if signal > 0.0 { TEAL } else { CORAL };
        let strength = signal.abs().min(1.0);
        let stroke = egui::Stroke::new(0.5 + strength, to_egui(color.with_alpha(strength)));
        self.painter
            .line_segment([self.place(from), self.place(to)], stroke);
    }

    /// A neuron.
    fn dot(&self, at: Node, activity: f32) {
        let color = if activity > 0.0 { TEAL } else { CORAL };
        let fill = to_egui(PAPER.lerp(color, activity.abs().min(1.0)));
        let rim = egui::Stroke::new(1.0, to_egui(MUTED));
        self.painter.circle(self.place(at), 4.0, fill, rim);
    }

    /// A name.
    fn label(&self, at: egui::Pos2, align: egui::Align2, text: &str) {
        let font = egui::FontId::proportional(11.0);
        self.painter.text(at, align, text, font, to_egui(INK));
    }
}
