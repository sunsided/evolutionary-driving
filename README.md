# evolutionary-driving

Drivers evolve to race skidding cars around generated tracks, and you see what they see while
they learn. **[Watch it in the browser](https://sunsided.github.io/evolutionary-driving/)**, on a
phone as well.

Built on [game-toolkit](https://github.com/sunsided/game-toolkit) for the window,
[heuristic-search](https://github.com/sunsided/heuristic-search) and
[clothoid](https://github.com/sunsided/clothoid-rs) for the tracks, and
[evolutionary-planning](https://github.com/sunsided/evolutionary-planning) for the evolution.

![A generation on the track](docs/track.png)
![The best driver, its viewing cone and the board it looks at](docs/follow.png)

```sh
task run                          # or: cargo run --release
task run -- --seed 7 --generations 30
task evolve -- 100 7              # without a window, one line per generation
task web                          # in the browser, at http://localhost:8080
task web:build                    # the same as static files, in dist/
task test
task check
```

## What you see

Everybody in a generation drives at the same time; cars are ghosts to each other. The red one is
in focus: the best that is still driving, or the one you clicked. The yellow fan is what its driver
sees of the road, the red line goes to the landmark it looks at, and the panel shows its brain at
work.

`F` follows the car, `Space` pauses, `T` toggles turbo (evolve on during the race and skip
generations), `N` shows the next generation, `Esc` quits.

## How it works

- **Tracks:** Theta* finds the way around the lakes between posts that are alternately far from
  the middle and close to it. Clothoids round the corners, so the curvature changes steadily, as on
  real roads. Tracks that are too tight, wet, close to themselves or dull are thrown away.
- **Cars:** a dynamic single-track model with rear-wheel drive. Tyres have a limited grip for
  accelerating, braking and cornering together, and the weight shifts. Brake too late and the car
  goes straight on; too much power in a corner and the tail comes out. Grass is slippery and slow,
  and the barrier behind it ends the lap.
- **Drivers:** a neural network with 16 senses, 8 hidden neurons, a steering wheel and a pedal. The
  senses are the visible road in 7 directions over a cone of 120°, speed, sliding, spinning, the
  place on the road, the direction of the road here and 25 m ahead, and the next board: how close,
  on which side, and which corner it announces. Boards are only seen within the cone and 100 m.
  Nothing tells drivers where on the track they are. In the same kind of experiment as below,
  drivers without sight of the road finished 76 % of their laps instead of 96 %. Without boards,
  they did just as well: so far the boards are there to look at.
- **Left and right:** the network also judges the mirror image of every situation and does what is
  in the middle. Before that, whole populations ended up hugging the right edge. Over 5
  experiments of 100 generations, together with a higher reward for speed, finished laps on unseen
  tracks went from 82 % to 96 %, and the speed from 14.4 to 17.9 m/s.
- **Evolution:** a genetic algorithm over the 154 weights, with 4 elites, tournaments, uniform
  crossover and Gaussian mutation. The score is the share of the track, and for finishers a bonus
  for speed.
- **Exam:** every generation gets three new tracks, or drivers learn one by heart. The champion
  also drives 10 fixed tracks that nobody is bred on; those results are comparable.

## In the browser

`task web:build` writes a static site to `dist/` that runs from any path. It needs
[trunk](https://trunkrs.dev) and `rustup target add wasm32-unknown-unknown`, and uses WebGPU, or
WebGL2 where there is none, on the low-power GPU if there are two. Browsers offer no threads to it,
so the evolution runs in slices of a few milliseconds per frame. Unless in turbo mode, it stays one
generation ahead and then rests. Every push to `main` is tested and deployed to
[GitHub Pages](https://sunsided.github.io/evolutionary-driving/).

## License

[EUPL-1.2](LICENSE).
