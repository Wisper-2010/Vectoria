<img src="assets/icon.png" width="128" align="right" alt="Vectoria icon">

# Vectoria

**A 3D classical mechanics sandbox** — for teachers, students and anyone who wants
to *see* physics. Black starry space, a glowing floor, labelled force vectors
in the spirit of "Animation vs. Physics".

Type a problem in plain words — Vectoria solves it with formulas, builds a scene
with a recognisable object (scooter, car, ball…) and checks the answer with an honest
physics simulation.

## Features

- **Text problems → notebook-style solutions**: Given | SI, Find, Solution,
  Answer, graph — and a comparison with the simulation (difference in percent).
  Models: acceleration under a force, force → acceleration, free fall,
  throws (horizontal and at an angle), braking by friction,
  sliding down an inclined plane, elastic and inelastic collisions of two bodies.
- **Instant answer**: the result appears under the text while you type, before any scene is built.
- **Formula calculator** (K): 10 topics — uniform acceleration, throws, friction, inclined plane,
  energy, work and power, collisions, circular motion, springs. Fill in what you know, the rest
  is computed at once with the steps shown; any quantity can be the unknown. Units: km/h, g, t, cm, kJ…
  Contradicting values are reported. Throws, friction, slopes and collisions can be shown in 3D.
- **Launch anything**: hold R to aim (trajectory and landing point are drawn, the wheel sets the speed),
  release to throw; or select a body and launch it at an exact speed, angle and direction.
- **F3 debug screen**: FPS, camera, the point under the crosshair, every vector, force and energy
  of the selected body, total momentum and energy, predicted landing.
- **AI of your choice** for reading problems: DeepSeek, Gemini, Grok,
  OpenRouter, local Ollama or any OpenAI-compatible endpoint.
  The AI only reads the text — formulas compute the answer and the simulation checks it.
  Without a key a rule-based parser is used.
- **Forces and graphs**: mg, N, friction, thrust and ΣF as arrows; h, v, a, E graphs;
  problem mode shows only what matters.
- **Time rewind**: hold LMB on a graph and drag — the whole world moves through time
  (up to a minute back); release to continue from that moment.
  Settings → "Graph rewind" sets how fast it glides or turns the smoothing off.
- **Breaking bodies**: overloaded bodies shatter; the properties and graphs before the break
  stay available, and one button makes the body whole again.
- **The hand**: hold LMB on a body and drag — a real force with a limit, visible on the graphs.
- **Fracture**: bodies break under overload (σ = F/S), momentum is conserved.
- **Inclined plane** with a formula prediction.
- **Infinite world** with generated objects and **preset planets**:
  Earth, Moon, Mars, Jupiter, Ice, Trampoline, Zero g.
- **Learn** tab (L): 12 lessons — theory, a formula and a "Try it" scene;
  lesson videos as files or links in [lessons](lessons/README.md).
- **Video lessons** tab (Y): new videos from the
  [Vectoria YouTube channel](https://www.youtube.com/channel/UC5ls1I4IozIQKrnDg8M5qYA) appear by themselves.
- 🇬🇧 🇫🇷 🇷🇺 🇯🇵 🇰🇷 🇨🇳 🇦🇲 — seven interface languages, picked by flag in the main menu or settings.
  The built-in problem parser reads English and Russian; other languages need an AI provider.
- Fullscreen (F11 / Alt+Enter), graphics settings.

## Download

Windows 10/11 (64-bit): take the zip from [Releases](https://github.com/Wisper-2010/Vectoria/releases),
unpack it anywhere and run `vectoria.exe`. No installation; settings are stored next to the program.

## Building from source

You need [Rust](https://rustup.rs) (stable).

```sh
cargo run
```

On Windows you can use `run.bat` — it starts the app without a console
and rebuilds it only when the code has changed.
The first build takes a few minutes (Bevy is big), later ones take seconds.
`package.bat` makes the optimised release zip in `dist/`.

## Controls

| Key | Action |
|---|---|
| LMB on the world | capture the mouse (fly) |
| WASD, Space / Ctrl, wheel | fly, up/down, speed |
| LMB / E | select the body under the crosshair |
| hold LMB | drag a body (wheel — nearer/farther) |
| RMB | place a cube |
| hold R, wheel, release | aim, set the speed, launch a body (shape and mass from "+ Body") |
| Delete / Backspace | remove selected / everything |
| Tab, K, M, N, L, Y | "Problem", "Calc", "World", "+ Body", "Learn", "Video lessons" panels |
| F3 | debug screen |
| P, 1–5 | pause, time speed 0.25×…4× |
| F11 / Alt+Enter | fullscreen |
| H | help, Esc — menu |

## AI

Main menu → Settings → "AI for problems": pick a provider and paste your
API key (Ollama needs no key). The key is stored only in `settings.cfg`
next to the app — that file is in `.gitignore` and never goes into the repository.

## Architecture

Rust + [Bevy](https://bevyengine.org) 0.20, physics — [Rapier](https://rapier.rs)
(bevy_rapier3d 0.37), UI — egui (bevy_egui 0.43). Fixed 60 Hz physics step,
smooth rendering via interpolation.

```
src/
  sim/        physics: bodies, forces, rewind, fracture
  problem/    problems: parsing (rules / AI), solving, models, panel
  inspector/  selection, forces, labels, graphs
  scene/      planet, infinite world, stars
  menu/       main menu and settings
  ui/         panels, HUD, lessons, videos, formula calculator, F3 screen
  lang/       translation tables (English string, tab, translation)
  launch.rs   aiming and launching bodies
```

Scene self-tests run via environment variables, e.g.
`PHYS_PROBLEMS=1` (all example problems with checks), `PHYS_BREAK=1`, `PHYS_RAMP=1`,
`PHYS_LEARN=1`, `PHYS_LAUNCH=1`, `PHYS_FPS=1`, `PHYS_TOUR=1` (a screenshot of every screen). `PHYS_LANG=ru` (en, fr, ja, ko, zh, hy) switches the language for a run.
Unit tests: `cargo test`.

Plans are in [ROADMAP.md](ROADMAP.md).

## License

[MIT](LICENSE).
