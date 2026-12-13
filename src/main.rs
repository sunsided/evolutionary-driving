//! Watch drivers evolve: the window around [`evolutionary_driving`].

mod app;

use anyhow::{Context as _, Result, bail};
use game_toolkit::prelude::{AppConfig, run, wgpu::PowerPreference};

use crate::app::{App, Options};

/// Opens the window.
fn main() -> Result<()> {
    #[cfg(not(target_arch = "wasm32"))]
    env_logger::init();
    app::set_options(parse_options(std::env::args().skip(1))?);

    run::<App>(AppConfig {
        title: "Evolutionary driving".into(),
        width: 1440,
        height: 900,
        msaa_samples: 4,
        // In the browser: the canvas of index.html, which fills the page, and a finger as mouse.
        canvas_id: Some("game".into()),
        web_css_size: true,
        // There are no assets to look for.
        web_preload: Some(Vec::new()),
        touch_emulates_mouse: true,
        // On laptops with two GPUs, Chrome can fail to show what the fast one draws, and the
        // device is lost. Flat shapes don't need it anyway.
        power_preference: if cfg!(target_arch = "wasm32") {
            PowerPreference::LowPower
        } else {
            PowerPreference::HighPerformance
        },
        ..Default::default()
    })
}

/// Reads the command line; see the usage message for what there is.
///
/// # Errors
///
/// Fails on unknown options, and on missing or malformed values.
fn parse_options(mut args: impl Iterator<Item = String>) -> Result<Options> {
    let mut options = Options::default();
    while let Some(option) = args.next() {
        let mut value = || {
            args.next()
                .with_context(|| format!("{option} needs a value"))
        };
        match option.as_str() {
            "--seed" => options.seed = value()?.parse().context("--seed takes a number")?,
            "--generations" => {
                options.generations = value()?.parse().context("--generations takes a number")?;
            }
            "--follow" => options.follow = true,
            "--screenshot" => options.screenshot = Some(value()?.into()),
            _ => bail!(
                "unknown option {option}\n\
                 usage: evolutionary-driving [--seed N] [--follow: start close to a car]\n\
                 \x20      [--generations N: run ahead to this one]\n\
                 \x20      [--screenshot FILE: save the window 8 s after that, then quit]"
            ),
        }
    }

    Ok(options)
}
