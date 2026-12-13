//! The window: what it shows, what it remembers, and how it reacts.
//!
//! ```mermaid
//! graph LR
//!     evolution[Evolution: a slice per frame] -- Generation --> state[State]
//!     panel[panel: egui] -- settings, buttons --> state
//!     state -- drivers, track --> race[Race: live laps]
//!     race --> scene[scene: track, cars, what the star sees]
//! ```

mod brain;
mod ink;
mod panel;
mod race;
mod scene;
mod state;

use std::path::PathBuf;
use std::sync::OnceLock;

use game_toolkit::prelude::*;
use glam::Vec2;

use self::ink::{Area, Ink, LAND};
use self::state::State;

/// Seconds between reaching the requested generation and taking the screenshot.
const SCREENSHOT_DELAY: f32 = 8.0;

/// What the command line can ask for.
#[derive(Debug, Clone)]
pub struct Options {
    /// Seed of the first experiment.
    pub seed: u64,
    /// Skip ahead to this generation before showing any races.
    pub generations: usize,
    /// Start with the camera close to a car.
    pub follow: bool,
    /// Save the window to this file once that is done, then quit.
    pub screenshot: Option<PathBuf>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            seed: 1,
            generations: 0,
            follow: false,
            screenshot: None,
        }
    }
}

/// The command line, on its way from `main` to [`App::init`], which takes no arguments.
static OPTIONS: OnceLock<Options> = OnceLock::new();

/// Sets the options for the [`App`] that is about to run; only the first call counts.
pub fn set_options(options: Options) {
    let _ = OPTIONS.set(options);
}

/// The running app.
pub struct App {
    /// egui, for the panels.
    ui: Ui,
    /// Everything there is to show.
    state: State,
    /// The part of the window that the panels leave to the race, in pixels.
    canvas: Area,
    /// Where the cars were in the last frame, in pixels, as indices into the laps of the race.
    hits: Vec<(Area, usize)>,
    /// The generation to run ahead to, until it is reached.
    run_ahead: Option<usize>,
    /// Where the screenshot goes, and the seconds left until then.
    screenshot: Option<(PathBuf, f32)>,
}

impl Game for App {
    fn init(ctx: &mut Context) -> Result<Self> {
        let options = OPTIONS.get().cloned().unwrap_or_default();
        let ui = Ui::new(&ctx.gfx)?;
        panel::apply_style(&ui.ctx);
        let mut state = State::new(options.seed);
        state.follow = options.follow;
        let run_ahead = (options.generations > 0).then_some(options.generations);
        state.turbo = run_ahead.is_some();

        Ok(Self {
            ui,
            state,
            canvas: Area::default(),
            hits: Vec::new(),
            run_ahead,
            screenshot: options.screenshot.map(|path| (path, SCREENSHOT_DELAY)),
        })
    }

    fn raw_window_event(&mut self, ctx: &mut Context, event: &winit::event::WindowEvent) -> bool {
        use winit::event::WindowEvent;

        let consumed = self.ui.on_window_event(event);
        // The canvas belongs to the race, whatever egui thinks of the empty space between its
        // panels. A finger has no position before it touches down.
        let pointer = match event {
            WindowEvent::Touch(touch) => {
                let at = touch.location.cast::<f32>();

                Vec2::new(at.x, at.y)
            }
            _ => mouse(ctx),
        };
        let on_canvas = matches!(
            event,
            WindowEvent::MouseInput { .. }
                | WindowEvent::CursorMoved { .. }
                | WindowEvent::Touch(_)
        ) && self.canvas.contains(pointer);

        consumed && !on_canvas
    }

    fn update(&mut self, ctx: &mut Context, dt: f32) {
        self.handle_keys(ctx);
        if ctx.input.mouse_pressed(MouseButton::Left) && self.canvas.contains(mouse(ctx)) {
            let hit = self.hits.iter().find(|(area, _)| area.contains(mouse(ctx)));
            self.state.race.pin(hit.map(|&(_, lap)| lap));
        }

        self.state.update(dt);
        self.finish_run_ahead();
        self.take_screenshot(ctx, dt);
    }

    fn render(&mut self, ctx: &mut Context, frame: &mut Frame) {
        let k = self.ui.ctx.pixels_per_point();
        {
            let mut painter = frame.painter(&mut ctx.gfx);
            painter.clear(LAND);
            let mut ink = Ink::new(&mut painter, k);
            self.hits = scene::draw(&mut ink, &self.state, self.canvas);
        }

        let (state, canvas) = (&mut self.state, &mut self.canvas);
        self.ui.run(&mut ctx.gfx, frame, |egui| {
            *canvas = panel::show(egui, state);
        });
    }
}

impl App {
    /// Keyboard shortcuts; the panel names them.
    fn handle_keys(&mut self, ctx: &mut Context) {
        let pressed = |key| ctx.input.key_pressed(key);
        if pressed(Key::Space) {
            self.state.race.paused ^= true;
        }
        if pressed(Key::KeyF) {
            self.state.follow ^= true;
        }
        if pressed(Key::KeyT) {
            self.state.turbo ^= true;
        }
        if pressed(Key::KeyN) {
            self.state.hurry();
        }
        // A page cannot close itself.
        if pressed(Key::Escape) && !cfg!(target_arch = "wasm32") {
            ctx.quit();
        }
    }

    /// Leaves turbo mode once the requested generation is there.
    fn finish_run_ahead(&mut self) {
        let reached = self.state.progress.len();
        if self.run_ahead.is_some_and(|target| reached > target) {
            self.run_ahead = None;
            self.state.turbo = false;
            self.state.hurry();
        }
    }

    /// Counts down to the screenshot, takes it, and quits when it is on disk.
    fn take_screenshot(&mut self, ctx: &mut Context, dt: f32) {
        let Some((path, countdown)) = &mut self.screenshot else {
            return;
        };
        if self.run_ahead.is_some() {
            return;
        }

        let before = *countdown;
        *countdown -= dt;
        if before > 0.0 && *countdown <= 0.0 {
            ctx.gfx.request_screenshot(path.clone());
        }

        if *countdown < -1.0 {
            ctx.quit();
        }
    }
}

/// The mouse position in window pixels.
fn mouse(ctx: &Context) -> Vec2 {
    ctx.input.mouse_pos().into()
}
