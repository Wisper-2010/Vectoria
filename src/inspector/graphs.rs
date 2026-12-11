//! Graphs of the selected body: h(t), |v|(t), |a|(t), energy(t).
//!
//! The style follows the diagrams in "Animation vs. Physics": thin white axes
//! with arrowheads, letter-spaced serif captions, a softly glowing curve and an
//! orange current point. Nothing extra.
//!
//! Data flow:
//!   Update:      sync   - a body was selected: its past is taken from Timeline
//!   FixedUpdate: record - every physics step adds a sample to History
//!   egui:        graphs_panel - draws a window of WINDOW seconds
//!
//! Smoothness: physics steps 60 times per second while frames have their own
//! rhythm, so "now" on the graph is not the last step but the same in-between
//! moment at which the body is drawn in the scene. The window scale and shift do
//! not jump either: they catch up with the target.
//!
//! Hovering shows the values at that moment. Holding LMB and dragging rewinds:
//! the scene shows bodies at that moment, and at the left edge the window moves
//! further into the past. On release the simulation rolls back there (see
//! sim::rewind). The panel is dragged by its frame and headings.

use std::collections::{HashMap, VecDeque};

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};
use bevy_rapier3d::prelude::Velocity;

use super::{Selected, Smoothed};
use crate::i18n::tr;
use crate::problem::solve::Theory;
use crate::scene::Planet;
use crate::sim::body::{Kinematics, PhysicsBody};
use crate::sim::fracture::Wrecks;
use crate::sim::rewind::{HISTORY, Scrub, Timeline};
use crate::sim::time_control::SimClock;
use crate::ui::theme::{ACCENT, ANIM, panel_frame, spaced_title};
use crate::viz::VizSettings;

/// Width of the graph window, s (simulation time).
const WINDOW: f64 = 8.0;
/// Gap to the right of the current point, s, so that its halo does not touch the edge.
const AHEAD: f64 = 0.25;
/// Smoothing of |a| while recording (weight of the new sample): contact "jitters"
/// from step to step, which would look like a comb on the graph.
const ACCEL_EMA: f32 = 0.35;

/// Seconds in which the rewind covers ~2/3 of the way to the mouse at 100 % speed.
const SCRUB_TAU: f32 = 0.08;

/// Size of one graph, px.
const PLOT_W: f32 = 280.0;
const PLOT_H: f32 = 108.0;
/// Space on the left for scale numbers, at the bottom for time marks.
const PAD_L: f32 = 40.0;
const PAD_B: f32 = 16.0;

/// Colours: curve, formula dashes, axes, grid, scale numbers.
const BLUE: egui::Color32 = egui::Color32::from_rgb(77, 157, 255);
const THEORY: egui::Color32 = egui::Color32::from_rgb(120, 200, 255);
const AXIS: egui::Color32 = egui::Color32::from_gray(170);
const FAINT: egui::Color32 = egui::Color32::from_rgba_premultiplied(16, 16, 16, 16);
const TICK_TEXT: egui::Color32 = egui::Color32::from_gray(125);

/// One graph sample: the state of the body after a physics step.
#[derive(Clone, Copy)]
struct Sample {
    t: f64,
    /// Position of the centre, for the trajectory trail.
    pos: Vec3,
    /// Height of the centre, m; speed, m/s; acceleration, m/s²; energies, J.
    h: f32,
    v: f32,
    a: f32,
    ek: f32,
    ep: f32,
}

impl Sample {
    /// Values between two samples (k = 0 - this one, 1 - the next).
    fn mix(&self, b: &Self, k: f32) -> Self {
        let l = |x: f32, y: f32| x + (y - x) * k;
        Self {
            t: self.t + (b.t - self.t) * k as f64,
            pos: self.pos.lerp(b.pos, k),
            h: l(self.h, b.h),
            v: l(self.v, b.v),
            a: l(self.a, b.a),
            ek: l(self.ek, b.ek),
            ep: l(self.ep, b.ep),
        }
    }
}

/// Recorded quantities of the selected body; graphs and the trail are built from them.
#[derive(Resource, Default)]
pub struct History {
    entity: Option<Entity>,
    samples: VecDeque<Sample>,
    /// Smoothed acceleration: contact jitters from step to step (see ACCEL_EMA).
    a_ema: f32,
    /// Grows when the body changes, so the graph starts from scratch.
    epoch: u32,
}

impl History {
    /// Rewinding brought a broken body back as a new entity; the history stays with it.
    pub fn remap(&mut self, old: Entity, new: Entity) {
        if self.entity == Some(old) {
            self.entity = Some(new);
        }
    }

    /// Drop samples starting from moment t.
    pub fn cut_from(&mut self, t: f64) {
        let mut cut = false;
        while self.samples.back().is_some_and(|s| s.t >= t - 1e-6) {
            self.samples.pop_back();
            cut = true;
        }
        if cut {
            self.a_ema = self.samples.back().map_or(0.0, |s| s.a);
        }
    }

    /// Add a sample: smooth the acceleration, compute KE = mv²/2 and PE = mgh.
    fn push(&mut self, t: f64, pos: Vec3, v: f32, a: f32, m: f32, g: f32) {
        if self.samples.is_empty() {
            self.a_ema = a;
        }
        self.a_ema += (a - self.a_ema) * ACCEL_EMA;
        let a = self.a_ema;
        self.samples.push_back(Sample { t, pos, h: pos.y, v, a, ek: 0.5 * m * v * v, ep: m * g * pos.y });
    }

    /// Bounds of the recording.
    fn span(&self) -> Option<(f64, f64)> {
        Some((self.samples.front()?.t, self.samples.back()?.t))
    }

    /// Values at moment t, between two neighbouring samples.
    fn at(&self, t: f64) -> Option<Sample> {
        let i = self.samples.partition_point(|s| s.t < t);
        let b = self.samples.get(i).or(self.samples.back())?;
        let a = self.samples.get(i.saturating_sub(1)).unwrap_or(b);
        let span = b.t - a.t;
        Some(if span > 1e-9 { a.mix(b, ((t - a.t) / span).clamp(0.0, 1.0) as f32) } else { *b })
    }
}

/// Another body was selected: its recorded past appears on the graph at once,
/// even if it was not selected before or is already broken.
pub fn sync(
    selected: Res<Selected>,
    timeline: Res<Timeline>,
    planet: Res<Planet>,
    bodies: Query<&PhysicsBody>,
    wrecks: Res<Wrecks>,
    mut hist: ResMut<History>,
) {
    if hist.entity == selected.0 {
        return;
    }
    hist.entity = selected.0;
    hist.epoch += 1;
    hist.samples.clear();
    let Some(e) = selected.0 else { return };
    let mass = bodies.get(e).map(|b| b.mass).ok().or(wrecks.find(e).map(|w| w.mass));
    let Some(m) = mass else { return };
    for (t, s) in timeline.track(e) {
        hist.push(t, s.pos, s.linvel.length(), s.accel.length(), m, planet.gravity);
    }
}

/// After every physics step: a new sample of the selected body.
pub fn record(
    selected: Res<Selected>,
    clock: Res<SimClock>,
    planet: Res<Planet>,
    bodies: Query<(&PhysicsBody, &Transform, &Velocity, &Kinematics)>,
    mut hist: ResMut<History>,
) {
    if hist.entity != selected.0 {
        return; // sync will pick up the new body
    }
    let Some((body, transform, velocity, kin)) = selected.0.and_then(|e| bodies.get(e).ok()) else { return };
    hist.cut_from(clock.t);
    hist.push(
        clock.t,
        transform.translation,
        velocity.linear.length(),
        kin.accel.length(),
        body.mass,
        planet.gravity,
    );
    while hist.samples.front().is_some_and(|s| s.t < clock.t - HISTORY) {
        hist.samples.pop_front();
    }
}

/// A separate gizmo group for the trail, with its own line width and depth.
#[derive(Default, Reflect, GizmoConfigGroup)]
pub struct TrailGizmos;

/// The trail is thicker than ordinary lines and slightly closer to the camera, so it is visible near the floor.
pub fn configure_trail(mut store: ResMut<GizmoConfigStore>) {
    let (config, _) = store.config_mut::<TrailGizmos>();
    config.line.width = 2.5;
    config.depth_bias = -0.5;
}

/// Trajectory trail of the selected body over the last WINDOW seconds: bright near
/// the body, fading towards the tail. The last point is the smoothed (interpolated)
/// pose, so that the trail does not detach from the body.
pub fn draw_trail(
    selected: Res<Selected>,
    viz: Res<VizSettings>,
    hist: Res<History>,
    scrub: Res<Scrub>,
    smoothed: Res<Smoothed>,
    clock: Res<SimClock>,
    visuals: Query<&Transform, With<crate::sim::body::BodyVisual>>,
    mut gizmos: Gizmos<TrailGizmos>,
) {
    if !viz.trail || hist.samples.len() < 2 {
        return;
    }
    // The history is still from the previous body (a new one is selected, no physics
    // step yet); otherwise a line would flash from the old trail to the new body.
    if hist.entity != selected.0 {
        return;
    }
    // The trail ends at the displayed moment, where the body is on screen now.
    let now = scrub.preview.unwrap_or(clock.t).min(hist.samples.back().unwrap().t);
    let rgb = ACCENT.to_srgba_unmultiplied();
    let color = |t: f64| {
        let k = (1.0 - ((now - t) / WINDOW) as f32).clamp(0.0, 1.0);
        let c = |u: u8| u as f32 / 255.0;
        Color::srgba(c(rgb[0]), c(rgb[1]), c(rgb[2]), k * 0.95)
    };
    let tip = smoothed
        .in_scene(&selected, &scrub)
        .and_then(|b| visuals.get(b.visual).ok())
        .map(|t| t.translation);
    // The last physics step is slightly ahead of the visible body; the trail stops before it.
    let until = if tip.is_some() { now - 1.0 / crate::sim::PHYSICS_HZ } else { now };
    let points = hist
        .samples
        .iter()
        .filter(|s| s.t >= now - WINDOW && s.t <= until + 1e-6)
        .map(|s| (s.pos, color(s.t)))
        .chain(tip.map(|p| (p, color(now))));
    gizmos.linestrip_gradient(points);
}
/// One curve: name, colour, how to get the value from a sample.
struct Curve {
    /// [Russian, English]
    name: [&'static str; 2],
    color: egui::Color32,
    get: fn(&Sample) -> f32,
}

/// Description of one graph: what is on the axis, which curves, whether there is a formula.
struct Plot {
    /// Name used in problem mode, where only relevant graphs are visible (see Show).
    id: &'static str,
    title: [&'static str; 2],
    /// Axis label: "h, m".
    axis: [&'static str; 2],
    unit: [&'static str; 2],
    /// Minimum span of the scale, so that zero is not stretched over the whole graph.
    min_span: f32,
    curves: &'static [Curve],
    /// The same quantity by the problem's formulas (dashed), if there is one.
    theory: Option<fn(&Theory, f32) -> f32>,
}

/// Solution of the problem for the selected body: formulas and start time.
type TheoryRef = (Theory, f64);

/// A string from a [Russian, English] pair in the current language.
fn t2(pair: [&'static str; 2]) -> &'static str {
    tr(pair[0], pair[1])
}

/// Four graphs: height, speed, acceleration, energy.
const PLOTS: [Plot; 4] = [
    Plot {
        id: "g_h",
        title: ["высота", "height"],
        axis: ["h, м", "h, m"],
        unit: ["м", "m"],
        min_span: 1.0,
        curves: &[Curve { name: ["h", "h"], color: egui::Color32::WHITE, get: |s| s.h }],
        theory: Some(|th, t| th.at(t).0.y),
    },
    Plot {
        id: "g_v",
        title: ["скорость", "speed"],
        axis: ["|v|, м/с", "|v|, m/s"],
        unit: ["м/с", "m/s"],
        min_span: 1.0,
        curves: &[Curve { name: ["|v|", "|v|"], color: egui::Color32::WHITE, get: |s| s.v }],
        theory: Some(|th, t| th.at(t).1.length()),
    },
    Plot {
        id: "g_a",
        title: ["ускорение", "acceleration"],
        axis: ["|a|, м/с²", "|a|, m/s²"],
        unit: ["м/с²", "m/s²"],
        min_span: 1.0,
        curves: &[Curve { name: ["|a|", "|a|"], color: egui::Color32::WHITE, get: |s| s.a }],
        theory: Some(|th, _| th.a.length()),
    },
    Plot {
        id: "g_e",
        title: ["энергия", "energy"],
        axis: ["E, Дж", "E, J"],
        unit: ["Дж", "J"],
        min_span: 1.0,
        curves: &[
            Curve { name: ["Eк", "KE"], color: ACCENT, get: |s| s.ek },
            Curve { name: ["Eп", "PE"], color: BLUE, get: |s| s.ep },
            Curve { name: ["E", "E"], color: egui::Color32::WHITE, get: |s| s.ek + s.ep },
        ],
        theory: None,
    },
];

/// Id of the graphs panel; the problem panel uses it to find where the graphs are.
pub const GRAPHS_AREA: &str = "graphs";

/// What the graphs show now: window, scales, rewind.
#[derive(Default)]
pub struct View {
    epoch: u32,
    /// Where the window should arrive and how much is left.
    target: f64,
    offset: f64,
    /// Displayed moment while rewinding: catches up with `want` at the speed from the settings.
    scrub_t: Option<f64>,
    /// The moment under the mouse, where the rewind is heading.
    want: f64,
    /// The button was released before time arrived: finish the way on our own.
    gliding: bool,
    hover_t: Option<f64>,
    /// Numbers in the headings change 12 times per second, so they can be read.
    text_t: f64,
    text_at: f32,
    /// Current bounds of the Y scales.
    scales: HashMap<&'static str, (f32, f32)>,
}

/// Everything one graph needs in this frame.
struct Frame<'a> {
    hist: &'a History,
    /// Time window.
    from: f64,
    to: f64,
    /// Displayed moment: the curve is bright before it and pale after it.
    head: f64,
    text_t: f64,
    dragging: bool,
    hover: Option<f64>,
    theory: Option<TheoryRef>,
    dt: f32,
}

/// Mouse over the graph: fraction of the window width (may leave 0…1 while dragging).
enum Pointer {
    Hover(f32),
    Drag(f32),
    Release,
}

/// Graphs panel. Solid line - simulation, dashes - the problem's formulas.
/// Hold LMB and drag to rewind; on release the simulation returns to that moment and pauses.
pub fn graphs_panel(
    mut contexts: EguiContexts,
    selected: Res<Selected>,
    viz: Res<VizSettings>,
    hist: Res<History>,
    (tools, problem, focus): (
        Res<crate::ui::tools::ToolPanel>,
        Res<crate::problem::ActiveProblem>,
        Res<crate::problem::Focus>,
    ),
    (real, fixed, virt, clock): (Res<Time<Real>>, Res<Time<Fixed>>, Res<Time<Virtual>>, Res<SimClock>),
    (bodies, timeline, settings): (Query<(), With<PhysicsBody>>, Res<Timeline>, Res<crate::menu::Settings>),
    mut scrub: ResMut<Scrub>,
    mut view: Local<View>,
) -> Result {
    // The preview lasts only while the graph is held with the mouse.
    let was = scrub.preview.take();

    let theory: Option<TheoryRef> = problem
        .0
        .as_ref()
        .filter(|p| Some(p.body) == selected.0)
        .map(|p| (p.scenario.theory, p.born_at));
    let Some(entity) = selected.0 else { return Ok(()) };
    let ctx = contexts.ctx_mut()?;
    // While the World/Body panel is open (the same left edge) the graphs are hidden.
    // The Problem panel does not conflict: the graphs are compared with its solution.
    use crate::ui::tools::ToolPanel;
    let visible = viz.graphs && matches!(*tools, ToolPanel::None | ToolPanel::Problem);
    if !visible {
        (view.gliding, view.scrub_t) = (false, None); // hidden in the middle of a rewind: cancel
    }
    let shown = ctx.animate_bool_with_time(egui::Id::new(GRAPHS_AREA), visible, ANIM);
    let Some((first, last)) = hist.span().filter(|_| hist.entity == selected.0) else { return Ok(()) };
    if shown <= 0.0 {
        return Ok(());
    }
    let dt = real.delta_secs().min(0.1);
    let ease = |tau: f32| 1.0 - (-dt / tau).exp();
    // "Smooth rewind" setting: when off, everything snaps into place at once.
    let speed = settings.rewind();
    let follow = |tau: f32| speed.map_or(1.0, |k| ease(tau / k)) as f64;

    // "Now": the same moment between physics steps at which bodies are drawn.
    let step = fixed.timestep().as_secs_f64();
    let now = if bodies.contains(entity) {
        (clock.t - step * (1.0 - fixed.overstep_fraction_f64())).clamp(first, last)
    } else {
        last // broken body: the recording has ended
    };

    // The window starts at the beginning of the recording, then moves along with "now".
    let view = &mut *view;
    let target = (now + AHEAD).max(first + WINDOW);
    if view.epoch != hist.epoch {
        view.epoch = hist.epoch;
        (view.offset, view.scrub_t, view.gliding, view.text_at) = (0.0, None, false, -1.0);
        view.scales.clear();
    } else if was.is_some() || (target - view.target).abs() > 0.3 {
        // Time jump (rollback, rewind): the window stays in place…
        view.offset += view.target - target;
    }
    view.target = target;
    let end = target + view.offset;
    let rewound = virt.is_paused() && last - now > 2.0 * step;
    let in_view = now <= end && now >= end - WINDOW;
    // …and smoothly catches up once time runs again.
    if was.is_none() && !(rewound && in_view) {
        view.offset *= 1.0 - follow(0.16);
    }
    let end = target + view.offset;

    let head = view.scrub_t.unwrap_or(now);
    let clock_s = real.elapsed_secs();
    if view.scrub_t.is_some() || virt.is_paused() || clock_s - view.text_at > 0.08 || view.text_at < 0.0 {
        (view.text_t, view.text_at) = (head, clock_s);
    }
    let frame = Frame {
        hist: &hist,
        from: end - WINDOW,
        to: end,
        head,
        text_t: view.text_t,
        dragging: view.scrub_t.is_some(),
        hover: view.hover_t,
        theory,
        dt,
    };

    let screen = ctx.content_rect();
    let mut pointer: Option<Pointer> = None;
    // A free panel: bottom left corner by default, can be dragged with the mouse.
    egui::Area::new(egui::Id::new(GRAPHS_AREA))
        .pivot(egui::Align2::LEFT_BOTTOM)
        .default_pos(egui::pos2(screen.left() + 16.0, screen.bottom() - 16.0))
        .movable(true)
        .constrain(true)
        .show(ctx, |ui| {
            ui.set_opacity(shown);
            panel_frame().inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
                egui::Grid::new("graphs_grid").spacing([22.0, 12.0]).show(ui, |ui| {
                    // In a problem only the relevant graphs (one per row if there are fewer than three).
                    let plots: Vec<&Plot> = PLOTS.iter().filter(|p| focus.plot(p.id)).collect();
                    for (i, plot) in plots.into_iter().enumerate() {
                        if let Some(p) = plot_widget(ui, plot, &frame, &mut view.scales) {
                            pointer = Some(p);
                        }
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
            });
        });

    // You cannot scroll further back than the rewind remembers.
    let lo = first.max(timeline.start().unwrap_or(first));
    let time_at = |fx: f32| end - WINDOW + fx.clamp(0.0, 1.0) as f64 * WINDOW;
    view.hover_t = None;
    let step_to = |from: Option<f64>, want: f64| from.map_or(want, |t| t + (want - t) * follow(SCRUB_TAU));
    let pressed = matches!(pointer, Some(Pointer::Drag(_)));
    if view.gliding && !pressed {
        // Reach the release point first, and only there roll time back.
        let t = step_to(view.scrub_t, view.want);
        if (view.want - t).abs() < 0.02 {
            view.gliding = false;
            view.scrub_t = None;
            scrub.commit = Some(view.want);
        } else {
            view.scrub_t = Some(t);
            scrub.preview = Some(t);
        }
        return Ok(());
    }
    view.gliding = false;
    match pointer {
        Some(Pointer::Drag(fx)) if lo < last => {
            // At the edge the window moves by itself: the farther the mouse, the faster.
            let push = if fx < 0.04 {
                (fx - 0.04).max(-0.5)
            } else if fx > 0.97 {
                (fx - 0.97).min(0.5)
            } else {
                0.0
            };
            let shift = (push * 30.0 * dt * speed.unwrap_or(1.0)) as f64;
            let max_end = (last + AHEAD).max(first + WINDOW);
            let min_end = (lo + WINDOW).min(max_end);
            view.offset = (end + shift).clamp(min_end.min(end), max_end.max(end)) - target;
            let want = time_at(fx).clamp(lo, last);
            // The first press is smooth too: start from what is on screen.
            let t = step_to(Some(view.scrub_t.unwrap_or(now)), want);
            view.want = want;
            view.scrub_t = Some(t);
            scrub.preview = Some(t);
        }
        Some(Pointer::Release) => {
            // Release frame: the rest of the way is covered in the next frames.
            view.gliding = view.scrub_t.is_some();
            scrub.preview = view.scrub_t;
        }
        Some(Pointer::Hover(fx)) => {
            view.scrub_t = None;
            view.hover_t = Some(time_at(fx).clamp(first, last));
        }
        _ => view.scrub_t = None,
    }
    Ok(())
}

/// Scale bound: the nearest "round" number not less than x.
fn nice_ceil(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let p = 10f32.powf(x.log10().floor());
    [1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0].into_iter().map(|k| k * p).find(|v| *v >= x * 0.999).unwrap_or(10.0 * p)
}

/// Scale step: 1, 2, 5 × 10ⁿ, to get 3-5 divisions.
fn nice_step(range: f32) -> f32 {
    let raw = range.max(1e-6) / 4.0;
    let p = 10f32.powf(raw.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|k| k * p).find(|v| *v >= raw * 0.999).unwrap_or(10.0 * p)
}

/// Number next to a curve: the larger it is, the fewer decimals.
fn fmt_num(x: f32) -> String {
    let a = x.abs();
    if a >= 1000.0 {
        format!("{:.0}", x)
    } else if a >= 10.0 {
        format!("{:.1}", x)
    } else {
        format!("{:.2}", x)
    }
}

/// Number at a division: exactly as many decimals as the step requires.
fn fmt_tick(x: f32, step: f32) -> String {
    let d = (-step.log10().floor()).max(0.0) as usize;
    if x.abs() >= 10_000.0 { format!("{:.0}k", x / 1000.0) } else { format!("{x:.d$}") }
}

/// Draws one graph and reports what the mouse is doing over it.
fn plot_widget(
    ui: &mut egui::Ui,
    plot: &Plot,
    f: &Frame,
    scales: &mut HashMap<&'static str, (f32, f32)>,
) -> Option<Pointer> {
    let mut out = None;
    let samples = &f.hist.samples;
    // Samples of the window plus one beyond each edge, so the curve enters and leaves without gaps.
    let i0 = samples.partition_point(|s| s.t < f.from).saturating_sub(1);
    let i1 = (samples.partition_point(|s| s.t <= f.to) + 1).min(samples.len());
    // Formula curve: (t, y) points where the model is valid inside the window.
    let theory_pts: Vec<(f64, f32)> = match (plot.theory, f.theory) {
        (Some(get), Some((th, born))) => {
            let (from, to) = (f.from.max(born), f.to.min(born + th.duration as f64));
            (0..=80)
                .filter(|_| to > from)
                .map(|k| from + (to - from) * k as f64 / 80.0)
                .map(|t| (t, get(&th, (t - born) as f32)))
                .collect()
        }
        _ => Vec::new(),
    };
    ui.vertical(|ui| {
        // Heading: letter-spaced capitals on the left, values on the right.
        ui.horizontal(|ui| {
            ui.set_width(PLOT_W);
            ui.label(spaced_title(t2(plot.title)));
            // The axis label is next to the heading: inside the graph the curve would cover it.
            let serif = egui::FontFamily::Name("serif".into());
            ui.label(egui::RichText::new(t2(plot.axis)).family(serif).size(12.0).color(egui::Color32::from_gray(140)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let s = f.hist.at(f.text_t);
                for c in plot.curves.iter().rev() {
                    let text = match &s {
                        Some(s) => format!("{} {}", t2(c.name), fmt_num((c.get)(s))),
                        None => format!("{} —", t2(c.name)),
                    };
                    ui.label(egui::RichText::new(text).monospace().size(12.0).color(c.color));
                }
            });
        });

        let (rect, resp) = ui.allocate_exact_size(egui::vec2(PLOT_W, PLOT_H), egui::Sense::click_and_drag());
        let painter = ui.painter_at(rect.expand(2.0));
        let area = egui::Rect::from_min_max(
            egui::pos2(rect.left() + PAD_L, rect.top() + 6.0),
            egui::pos2(rect.right() - 8.0, rect.bottom() - PAD_B),
        );

        // Y scale: "round" bounds from the window's data; grows fast, shrinks slowly.
        let (mut lo, mut hi) = (0f32, 0f32);
        for s in samples.range(i0..i1) {
            for c in plot.curves {
                let y = (c.get)(s);
                lo = lo.min(y);
                hi = hi.max(y);
            }
        }
        for &(_, y) in &theory_pts {
            lo = lo.min(y);
            hi = hi.max(y);
        }
        // Noise around zero does not open the negative part of the scale.
        let lo = if lo > -0.01 * hi.max(plot.min_span) { 0.0 } else { lo };
        let (want_lo, want_hi) = (-nice_ceil(-lo), nice_ceil(hi.max(plot.min_span)));
        let (y_lo, y_hi) = scales.entry(plot.id).or_insert((want_lo, want_hi));
        let grow = |cur: &mut f32, want: f32, out: bool| {
            *cur += (want - *cur) * (1.0 - (-f.dt / if out { 0.08 } else { 0.25 }).exp());
            if (want - *cur).abs() < 1e-3 * want.abs().max(plot.min_span) {
                *cur = want;
            }
        };
        let (out_lo, out_hi) = (want_lo < *y_lo, want_hi > *y_hi);
        grow(y_lo, want_lo, out_lo);
        grow(y_hi, want_hi, out_hi);
        let (y_lo, y_hi) = (*y_lo, *y_hi);

        let to_x = |t: f64| egui::lerp(area.left()..=area.right(), ((t - f.from) / (f.to - f.from)) as f32);
        let to_y = |y: f32| egui::lerp(area.bottom()..=area.top(), (y - y_lo) / (y_hi - y_lo).max(1e-6));
        let to_screen = |t: f64, y: f32| egui::pos2(to_x(t), to_y(y));
        // The X axis is at the zero level if it is within the bounds.
        let zero_y = to_y(0.0).min(area.bottom());

        // Divisions: lines stay at round numbers and move along with the scale.
        let small = egui::FontId::monospace(10.5);
        let step = nice_step(want_hi - want_lo);
        for k in (y_lo / step).ceil() as i32..=(y_hi / step + 0.01).floor() as i32 {
            let y = to_y(k as f32 * step);
            if k != 0 {
                painter.hline(area.x_range(), y, egui::Stroke::new(1.0, FAINT));
            }
            let text = fmt_tick(k as f32 * step, step);
            painter.text(egui::pos2(area.left() - 5.0, y), egui::Align2::RIGHT_CENTER, text, small.clone(), TICK_TEXT);
        }
        for k in (f.from / 2.0).ceil() as i64..=(f.to / 2.0).floor() as i64 {
            let x = to_x(k as f64 * 2.0);
            painter.vline(x, area.y_range(), egui::Stroke::new(1.0, FAINT));
            // Near the edges a mark fades out instead of vanishing abruptly.
            let fade = ((x - area.left()).min(area.right() - x) / 14.0 + 0.2).clamp(0.0, 1.0);
            painter.text(
                egui::pos2(x, area.bottom() + 3.0),
                egui::Align2::CENTER_TOP,
                (k * 2).to_string(),
                small.clone(),
                TICK_TEXT.gamma_multiply(fade),
            );
        }

        // Everything that depends on time is drawn only inside the axes.
        let clip = painter.with_clip_rect(egui::Rect::from_min_max(
            egui::pos2(area.left(), rect.top() - 2.0),
            egui::pos2(area.right() + 8.0, area.bottom() + 4.0),
        ));

        // Formula dashes go UNDER the simulation curve: if they agree, the solid line
        // lies exactly on the dashes.
        if theory_pts.len() >= 2 {
            let pts: Vec<egui::Pos2> = theory_pts.iter().map(|&(t, y)| to_screen(t, y)).collect();
            clip.add(egui::Shape::dashed_line(&pts, egui::Stroke::new(1.5, THEORY), 5.0, 4.0));
        }

        // Curves. The window holds up to 480 samples but only ~230 pixels, so every second
        // one is used. Parity comes from time itself, not from the window edge: otherwise
        // the set of points would change every frame while moving and the line would shake.
        for c in plot.curves {
            let point = |s: &Sample| to_screen(s.t, (c.get)(s));
            let at_head = f.hist.at(f.head).map(|s| point(&s));
            let (mut past, mut future): (Vec<_>, Vec<_>) = (Vec::with_capacity(250), at_head.into_iter().collect());
            for s in samples.range(i0..i1) {
                if (s.t * crate::sim::PHYSICS_HZ).round() as i64 % 2 != 0 {
                    continue;
                }
                if s.t < f.head { past.push(point(s)) } else if s.t > f.head { future.push(point(s)) }
            }
            past.extend(at_head);
            if f.head < samples.back().map_or(0.0, |s| s.t) - 0.02 && future.len() >= 2 {
                clip.add(egui::Shape::line(future, egui::Stroke::new(1.5, c.color.gamma_multiply(0.3))));
            }
            if past.len() >= 2 {
                if plot.curves.len() == 1 {
                    fill_under(&clip, &past, zero_y, area.height(), ACCENT);
                }
                clip.add(egui::Shape::line(past.clone(), egui::Stroke::new(5.0, c.color.gamma_multiply(0.10))));
                clip.add(egui::Shape::line(past, egui::Stroke::new(1.8, c.color)));
            }
        }

        // Axes with arrowheads, on top of the fill.
        let axis = egui::Stroke::new(1.0, AXIS);
        painter.line_segment([egui::pos2(area.left(), zero_y), egui::pos2(area.right() + 4.0, zero_y)], axis);
        painter.line_segment([egui::pos2(area.left(), area.bottom()), egui::pos2(area.left(), area.top() - 4.0)], axis);
        arrow_head(&painter, egui::pos2(area.right() + 4.0, zero_y), egui::vec2(1.0, 0.0), axis);
        arrow_head(&painter, egui::pos2(area.left(), area.top() - 4.0), egui::vec2(0.0, -1.0), axis);
        let serif = egui::FontId::new(12.0, egui::FontFamily::Name("serif".into()));
        let gray = egui::Color32::from_gray(150);
        painter.text(
            egui::pos2(area.right() + 2.0, zero_y - 4.0),
            egui::Align2::RIGHT_BOTTOM,
            tr("t, с", "t, s"),
            serif,
            gray,
        );
        if !theory_pts.is_empty() {
            painter.text(
                egui::pos2(area.right() - 2.0, area.top() - 4.0),
                egui::Align2::RIGHT_TOP,
                tr("- - формулы", "- - formulas"),
                egui::FontId::monospace(10.0),
                THEORY,
            );
        }

        // Displayed moment: a line across the whole graph and a glowing point.
        if let Some(s) = f.hist.at(f.head) {
            let main = plot.curves.last().unwrap();
            let p = to_screen(s.t, (main.get)(&s));
            if f.dragging {
                clip.vline(p.x, area.y_range(), egui::Stroke::new(1.5, ACCENT.gamma_multiply(0.8)));
            } else {
                clip.add(egui::Shape::dashed_line(
                    &[p, egui::pos2(p.x, zero_y)],
                    egui::Stroke::new(1.0, egui::Color32::from_white_alpha(60)),
                    3.0,
                    3.0,
                ));
            }
            glow_dot(&clip, p, ACCENT);
        }

        // Mouse: pressed - rewind (at once, without waiting for movement), otherwise hover.
        let fraction = |p: egui::Pos2| (p.x - area.left()) / area.width();
        let primary = ui.input(|i| i.pointer.primary_down());
        if resp.is_pointer_button_down_on() && primary {
            out = resp.interact_pointer_pos().map(|p| Pointer::Drag(fraction(p)));
        } else if resp.clicked() || resp.drag_stopped() {
            out = Some(Pointer::Release);
        } else if let Some(p) = resp.hover_pos() {
            out = Some(Pointer::Hover(fraction(p)));
        }
        let here = resp.hovered() || resp.is_pointer_button_down_on();
        if here {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }

        // Hover: a thin vertical line on all graphs, values on the one under the mouse.
        let mark = if f.dragging { Some(f.head) } else { f.hover };
        if let Some(s) = mark.and_then(|t| f.hist.at(t)) {
            let x = to_x(s.t);
            if !f.dragging {
                clip.vline(x, area.y_range(), egui::Stroke::new(1.0, egui::Color32::from_white_alpha(70)));
                for c in plot.curves {
                    clip.circle_filled(to_screen(s.t, (c.get)(&s)), 3.0, c.color);
                }
            }
            if here {
                let mut text = format!("t = {:.2} {}", s.t, crate::i18n::unit::s());
                for c in plot.curves {
                    text.push_str(&format!("\n{} = {} {}", t2(c.name), fmt_num((c.get)(&s)), t2(plot.unit)));
                }
                text.push_str(if f.dragging {
                    tr("\nотпустить — сюда", "\nrelease to go here")
                } else {
                    tr("\nтянуть — мотать", "\ndrag to rewind")
                });
                let galley = painter.layout_no_wrap(text, egui::FontId::monospace(11.0), egui::Color32::from_gray(230));
                let pad = egui::vec2(7.0, 5.0);
                let w = galley.size().x + 2.0 * pad.x;
                let left = if x - w - 10.0 > area.left() { x - w - 10.0 } else { x + 10.0 };
                let r = egui::Rect::from_min_size(egui::pos2(left, area.top() + 2.0), galley.size() + 2.0 * pad);
                painter.rect_filled(r, 5.0, egui::Color32::from_rgb(28, 28, 32));
                painter.galley(r.min + pad, galley, egui::Color32::WHITE);
            }
        }
    });
    out
}

/// Soft fill under the curve: stronger near the line, fading towards the axis.
fn fill_under(painter: &egui::Painter, pts: &[egui::Pos2], zero_y: f32, height: f32, color: egui::Color32) {
    let mut mesh = egui::Mesh::default();
    for (i, p) in pts.iter().enumerate() {
        let k = ((p.y - zero_y).abs() / height).min(1.0);
        mesh.colored_vertex(*p, color.gamma_multiply(0.05 + 0.17 * k));
        mesh.colored_vertex(egui::pos2(p.x, zero_y), color.gamma_multiply(0.02));
        if i > 0 {
            let n = 2 * i as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    painter.add(mesh);
}
/// Axis arrowhead: two short segments going back from the tip.
fn arrow_head(painter: &egui::Painter, tip: egui::Pos2, dir: egui::Vec2, stroke: egui::Stroke) {
    let back = -dir * 6.0;
    let side = egui::vec2(-dir.y, dir.x) * 3.0;
    painter.line_segment([tip, tip + back + side], stroke);
    painter.line_segment([tip, tip + back - side], stroke);
}

/// A point with a soft halo, like the glowing objects in the video.
fn glow_dot(painter: &egui::Painter, p: egui::Pos2, color: egui::Color32) {
    painter.circle_filled(p, 9.0, color.gamma_multiply(0.08));
    painter.circle_filled(p, 6.0, color.gamma_multiply(0.18));
    painter.circle_filled(p, 3.2, color);
    painter.circle_filled(p, 1.4, egui::Color32::WHITE);
}
