//! The controls, the chart and the brain, in egui.

use evolutionary_driving::count;
use evolutionary_driving::evolution::{Courses, EXAM};
use evolutionary_driving::lap::Status;
use game_toolkit::prelude::{Color, egui};
use glam::Vec2;

use super::brain;
use super::ink::{Area, CORAL, GRID, INK, MUTED, PAPER, TEAL};
use super::state::{Progress, State};

/// Width of the side panel in points.
const WIDTH: f32 = 310.0;
/// In windows narrower or lower than this many points, the controls are at the bottom, and
/// closed until somebody wants them.
const SMALL_WINDOW: (f32, f32) = (800.0, 500.0);

/// Makes egui look like the rest.
pub fn apply_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = to_egui(PAPER);
    visuals.override_text_color = Some(to_egui(INK));
    visuals.selection.bg_fill = to_egui(CORAL.lerp(PAPER, 0.6));
    visuals.selection.stroke.color = to_egui(INK);
    visuals.widgets.noninteractive.bg_stroke.color = to_egui(GRID);
    ctx.set_theme(egui::Theme::Light);
    ctx.set_visuals(visuals);
}

/// The toolkit's colour as egui's.
pub fn to_egui(color: Color) -> egui::Color32 {
    let [r, g, b, a] = color.to_array().map(|channel| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a channel in 0..=1 gives 0..=255"
        )]
        let byte = (channel * 255.0).round() as u8;

        byte
    });

    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Shows the panels and returns the space they leave, in window pixels.
pub fn show(ctx: &egui::Context, state: &mut State) -> Area {
    let window = ctx.content_rect();
    let builder = egui::UiBuilder::new()
        .layer_id(egui::LayerId::background())
        .max_rect(window);
    let mut root = egui::Ui::new(ctx.clone(), egui::Id::unique("root"), builder);
    let small = window.width() < SMALL_WINDOW.0 || window.height() < SMALL_WINDOW.1;
    egui::Panel::top("bar").show(&mut root, |ui| show_bar(ui, state, small));
    let open = state.controls_open;
    let controls = |ui: &mut egui::Ui| {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| show_controls(ui, state));
    };
    if !small {
        egui::Panel::right("controls")
            .exact_size(WIDTH)
            .show(&mut root, controls);
    } else if open {
        egui::Panel::bottom("controls below")
            .exact_size(window.height() * 0.45)
            .show(&mut root, controls);
    }

    let rest = root.available_rect_before_wrap();
    let k = ctx.pixels_per_point();

    Area {
        min: Vec2::new(rest.min.x, rest.min.y) * k,
        max: Vec2::new(rest.max.x, rest.max.y) * k,
    }
}

/// What one needs all the time. Where there is room, also the keys; in `small` windows, which
/// are likely to be on a phone, a button for the controls instead.
fn show_bar(ui: &mut egui::Ui, state: &mut State, small: bool) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.selectable_value(&mut state.follow, false, "Track");
        ui.selectable_value(&mut state.follow, true, "Follow");
        ui.separator();
        ui.toggle_value(&mut state.race.paused, "Pause");
        ui.toggle_value(&mut state.turbo, "Turbo")
            .on_hover_text("Keep evolving during the race, and skip generations");
        if ui.button("Next").clicked() {
            state.hurry();
        }

        let right = egui::Layout::right_to_left(egui::Align::Center);
        ui.with_layout(right, |ui| {
            if small {
                ui.toggle_value(&mut state.controls_open, "Controls");
            } else {
                let keys = "F follow   Space pause   T turbo   N next generation";
                ui.label(quiet(keys));
            }
        });
    });
    ui.add_space(4.0);
}

/// The side panel from top to bottom.
fn show_controls(ui: &mut egui::Ui, state: &mut State) {
    show_progress(ui, &state.progress);
    show_driver(ui, state);
    show_replay(ui, state);
    show_breeding(ui, state);
    show_tracks(ui, state);
}

/// A section heading.
fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(8.0);
    ui.separator();
    ui.label(egui::RichText::new(text).size(15.0).strong());
}

/// Text in the colour for secondary things.
fn quiet(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).color(to_egui(MUTED))
}

/// How the champions did in the exam, over all generations.
fn show_progress(ui: &mut egui::Ui, progress: &[Progress]) {
    /// The speed at the top of the chart in m/s.
    const FASTEST: f32 = 25.0;

    ui.add_space(6.0);
    ui.label(
        egui::RichText::new("Exam of the champions")
            .size(15.0)
            .strong(),
    )
    .on_hover_text("Always the same tracks, and nobody is bred on them");
    let Some(latest) = progress.last() else {
        ui.label(quiet("nobody has taken it yet"));
        return;
    };
    ui.horizontal(|ui| {
        let finished = format!("{} of {EXAM} unseen tracks", latest.finished);
        ui.colored_label(to_egui(CORAL), finished);
        ui.colored_label(to_egui(TEAL), format!("{:.1} m/s", latest.speed));
    });

    let size = egui::vec2(ui.available_width(), 80.0);
    let (response, painter) = ui.allocate_painter(size, egui::Sense::hover());
    let area = response.rect.shrink(3.0);
    painter.rect_filled(response.rect, 2.0, to_egui(GRID));
    let plot = |value: fn(&Progress) -> f32, top: f32, color: Color| {
        let width = count(progress.len().max(2) - 1);
        let points: Vec<egui::Pos2> = (progress.iter().enumerate())
            .map(|(i, p)| {
                let share = egui::vec2(count(i) / width, 1.0 - (value(p) / top).min(1.0));

                area.min + area.size() * share
            })
            .collect();
        painter.add(egui::Shape::line(
            points,
            egui::Stroke::new(1.5, to_egui(color)),
        ));
    };
    plot(|p| p.speed, FASTEST, TEAL);
    plot(|p| count(p.finished), count(EXAM), CORAL);
}

/// The driver in focus: who it is, how it does, and what goes on in its head.
fn show_driver(ui: &mut egui::Ui, state: &mut State) {
    let star = state.race.star();
    let Some(generation) = state.race.generation() else {
        return;
    };
    let (contender, lap) = (&generation.contenders[star], &state.race.laps[star]);
    let driver = &contender.driver;
    heading(ui, &format!("Driver {}", driver.id));
    let doing = match lap.status {
        Status::Driving => "driving",
        Status::Finished => "finished",
        Status::Crashed => "hit the barrier",
        Status::GaveUp => "gave up",
    };
    let share = (lap.progress / lap.track.length * 100.0).clamp(0.0, 100.0);
    ui.label(quiet(format!(
        "place {}, bred for generation {}",
        star + 1,
        driver.born
    )));
    ui.label(format!(
        "{doing}: {share:.0} % in {:.1} s, {:.0} km/h",
        lap.time(),
        lap.car.velocity.length() * 3.6
    ));
    brain::show(ui, lap);

    if state.race.is_pinned() {
        if ui.button("Back to the best").clicked() {
            state.race.pin(None);
        }
    } else {
        ui.label(quiet("Click any car to select it."));
    }
}

/// Which track to watch, and how fast time goes by.
fn show_replay(ui: &mut egui::Ui, state: &mut State) {
    heading(ui, "Race");
    let tracks = state.race.generation().map_or(0, |g| g.tracks.len());
    if tracks > 1 {
        ui.horizontal(|ui| {
            for course in 0..tracks {
                let shown = course == state.race.course();
                let name = format!("Track {}", course + 1);
                if ui.selectable_label(shown, name).clicked() {
                    state.race.watch_course(course);
                }
            }
        });
    }
    ui.add(
        egui::Slider::new(&mut state.speed, 0.1..=8.0)
            .logarithmic(true)
            .text("speed"),
    );
}

/// The knobs of the evolution.
fn show_breeding(ui: &mut egui::Ui, state: &mut State) {
    heading(ui, "Breeding");
    let settings = &mut state.evolution.settings;
    ui.add(egui::Slider::new(&mut settings.population, 10..=150).text("drivers"));
    ui.add(egui::Slider::new(&mut settings.mutation_rate, 0.0..=0.5).text("mutations"))
        .on_hover_text("Share of the weights that change in a child");
    ui.add(egui::Slider::new(&mut settings.mutation_size, 0.0..=1.5).text("their size"));
}

/// Where the evolution takes place, and the seed.
fn show_tracks(ui: &mut egui::Ui, state: &mut State) {
    heading(ui, "Tracks");
    let courses = &mut state.evolution.settings.courses;
    ui.horizontal(|ui| {
        ui.radio_value(courses, Courses::Any, "New ones every time")
            .on_hover_text("A few per generation, and the average counts");
        ui.radio_value(courses, Courses::This, "Only one")
            .on_hover_text("The drivers learn it by heart");
    });
    ui.horizontal(|ui| {
        ui.label("seed");
        ui.add(egui::DragValue::new(&mut state.seed));
        if ui.button("Other").clicked() {
            state.seed = state.seed.wrapping_add(1);
        }
        if ui.button("Start over").clicked() {
            state.restart();
        }
    });
}
