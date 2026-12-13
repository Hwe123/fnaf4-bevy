use super::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use serde_json::json;
use std::time::Instant;

#[derive(Default)]
pub struct FrameSample {
    pub frame: u64,
    pub elapsed_ms: f64,
    pub dt_ms: f64,
    pub update_us: u64,
    pub update_end: Option<Instant>,
    pub js_us: u64,
    pub mask_us: u64,
    pub mask_count: u32,
    pub png_us: u64,
    pub png_count: u32,
    pub smooth_us: u64,
    pub cairo_us: u64,
    pub present_copy_us: u64,
    pub display_uploaded: bool,
    pub ops: usize,
    pub warm_done: bool,
    pub phase: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Boot,
    ColdLeft,
    ColdRight,
    ColdCloset,
    ColdBed,
    WarmupWait,
    WarmLeft,
    WarmRight,
    WarmCloset,
    WarmBed,
    Done,
}

impl Stage {
    fn as_str(self) -> &'static str {
        match self {
            Stage::Boot => "boot",
            Stage::ColdLeft => "cold_left",
            Stage::ColdRight => "cold_right",
            Stage::ColdCloset => "cold_closet",
            Stage::ColdBed => "cold_bed",
            Stage::WarmupWait => "warmup_wait",
            Stage::WarmLeft => "warm_left",
            Stage::WarmRight => "warm_right",
            Stage::WarmCloset => "warm_closet",
            Stage::WarmBed => "warm_bed",
            Stage::Done => "done",
        }
    }

    fn next(self) -> Self {
        match self {
            Stage::Boot => Stage::ColdLeft,
            Stage::ColdLeft => Stage::ColdRight,
            Stage::ColdRight => Stage::ColdCloset,
            Stage::ColdCloset => Stage::ColdBed,
            Stage::ColdBed => Stage::WarmupWait,
            Stage::WarmupWait => Stage::WarmLeft,
            Stage::WarmLeft => Stage::WarmRight,
            Stage::WarmRight => Stage::WarmCloset,
            Stage::WarmCloset => Stage::WarmBed,
            Stage::WarmBed | Stage::Done => Stage::Done,
        }
    }
}

#[derive(Default)]
pub struct PassMarks {
    pub left_door: bool,
    pub right_door: bool,
    pub closet: bool,
    pub bed: bool,
    pub flashlight: bool,
}

impl PassMarks {
    fn ok(&self) -> bool {
        self.left_door && self.right_door && self.closet && self.bed && self.flashlight
    }
}

struct RouteState {
    stage: Stage,
    stage_t: f32,
    step_idx: usize,
    boot_active_t: f32,
    warmup_ready_t: f32,
    ctrl_held: bool,
    aim: Vec2,
    cold_marks: PassMarks,
    warm_marks: PassMarks,
}

impl Default for RouteState {
    fn default() -> Self {
        Self {
            stage: Stage::Boot,
            stage_t: 0.,
            step_idx: 0,
            boot_active_t: 0.,
            warmup_ready_t: 0.,
            ctrl_held: false,
            aim: Vec2::ZERO,
            cold_marks: PassMarks::default(),
            warm_marks: PassMarks::default(),
        }
    }
}

#[derive(Clone, Copy)]
enum Action {
    Move(i32, i32),
    Down(i32, i32),
    UpClick(i32, i32),
    CtrlDown,
    CtrlUp,
}

const LEFT_STEPS: &[(f32, Action)] = &[
    (0.00, Action::Move(120, 355)),
    (1.20, Action::Down(120, 355)),
    (1.28, Action::UpClick(120, 355)),
    (3.00, Action::CtrlDown),
    (3.80, Action::CtrlUp),
    (4.10, Action::Move(512, 650)),
    (4.25, Action::Move(512, 710)),
    (4.45, Action::Move(512, 384)),
];
const RIGHT_STEPS: &[(f32, Action)] = &[
    (0.00, Action::Move(920, 355)),
    (1.20, Action::Down(920, 355)),
    (1.28, Action::UpClick(920, 355)),
    (3.00, Action::CtrlDown),
    (3.80, Action::CtrlUp),
    (4.10, Action::Move(512, 650)),
    (4.25, Action::Move(512, 710)),
    (4.45, Action::Move(512, 384)),
];
const CLOSET_STEPS: &[(f32, Action)] = &[
    (0.00, Action::Move(512, 355)),
    (1.00, Action::Down(512, 355)),
    (1.08, Action::UpClick(512, 355)),
    (2.80, Action::CtrlDown),
    (3.60, Action::CtrlUp),
    (3.90, Action::Move(512, 650)),
    (4.05, Action::Move(512, 710)),
    (4.25, Action::Move(512, 384)),
];
const BED_STEPS: &[(f32, Action)] = &[
    (0.00, Action::Move(512, 650)),
    (0.10, Action::Move(512, 710)),
    (0.25, Action::Move(512, 384)),
    (1.20, Action::CtrlDown),
    (2.00, Action::CtrlUp),
    (2.20, Action::Move(512, 650)),
    (2.40, Action::Move(512, 710)),
    (2.65, Action::Move(512, 384)),
];

impl RouteState {
    fn step(
        &mut self,
        dt: f32,
        mood_active: bool,
        warm_done: bool,
        motion_done: bool,
        events: &mut Vec<V>,
    ) {
        self.stage_t += dt;
        match self.stage {
            Stage::Boot => {
                if mood_active {
                    self.boot_active_t += dt;
                }
                if self.boot_active_t >= 0.4 || self.stage_t >= 8.0 {
                    self.advance();
                }
            }
            Stage::WarmupWait => {
                if (warm_done && motion_done) || self.stage_t >= 25.0 {
                    self.warmup_ready_t += dt;
                    if self.warmup_ready_t >= 0.5 {
                        self.advance();
                    }
                }
            }
            Stage::Done => {}
            _ => {
                let (steps, duration): (&[(f32, Action)], f32) = match self.stage {
                    Stage::ColdLeft | Stage::WarmLeft => (LEFT_STEPS, 6.0),
                    Stage::ColdRight | Stage::WarmRight => (RIGHT_STEPS, 6.0),
                    Stage::ColdCloset | Stage::WarmCloset => (CLOSET_STEPS, 5.8),
                    Stage::ColdBed | Stage::WarmBed => (BED_STEPS, 5.2),
                    _ => (&[], 0.),
                };
                while self.step_idx < steps.len() && self.stage_t >= steps[self.step_idx].0 {
                    match steps[self.step_idx].1 {
                        Action::Move(x, y) => {
                            events.push(json!(["mousemove", x, y, 0]));
                            self.aim = Vec2::new(x as f32 / 512. - 1., y as f32 / 384. - 1.);
                        }
                        Action::Down(x, y) => {
                            events.push(json!(["mousedown", x, y, 0]));
                        }
                        Action::UpClick(x, y) => {
                            events.push(json!(["mouseup", x, y, 0]));
                            events.push(json!(["click", x, y, 0]));
                        }
                        Action::CtrlDown => {
                            events.push(json!(["keydown", 17, 0, 0]));
                            self.ctrl_held = true;
                        }
                        Action::CtrlUp => {
                            events.push(json!(["keyup", 17, 0, 0]));
                            self.ctrl_held = false;
                        }
                    }
                    self.step_idx += 1;
                }
                if self.stage_t >= duration {
                    if self.ctrl_held {
                        events.push(json!(["keyup", 17, 0, 0]));
                        self.ctrl_held = false;
                    }
                    self.advance();
                }
            }
        }
    }

    fn advance(&mut self) {
        self.stage = self.stage.next();
        self.stage_t = 0.;
        self.step_idx = 0;
        self.warmup_ready_t = 0.;
    }

    fn observe(&mut self, draw_ops: &V, audio_ops: &V) {
        let marks = match self.stage {
            Stage::ColdLeft | Stage::ColdRight | Stage::ColdCloset | Stage::ColdBed => {
                &mut self.cold_marks
            }
            Stage::WarmLeft | Stage::WarmRight | Stage::WarmCloset | Stage::WarmBed => {
                &mut self.warm_marks
            }
            _ => return,
        };
        if let Some(ops) = draw_ops.as_array() {
            for a in ops {
                if a[1] != "img" {
                    continue;
                }
                match a[2].as_str() {
                    Some("0109.png") => marks.left_door = true,
                    Some("0233.png") => marks.right_door = true,
                    Some("0325.png" | "0360.png") => marks.closet = true,
                    Some("0497.png" | "0492.png") => marks.bed = true,
                    _ => {}
                }
            }
        }
        if let Some(ops) = audio_ops.as_array() {
            for a in ops {
                if a[0].as_str() == Some("0003.ogg") {
                    marks.flashlight = true;
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ShotScene {
    Menu,
    Gallery,
    Night1Room,
    Night1Light,
}

struct ShotState {
    scene: ShotScene,
    out: PathBuf,
    elapsed: f32,
    active_t: f32,
    step_idx: usize,
    ctrl_held: bool,
    aim: Vec2,
    gallery_opened: bool,
    taken: bool,
    done: bool,
}

impl ShotState {
    fn new(scene: ShotScene, out: PathBuf) -> Self {
        Self {
            scene,
            out,
            elapsed: 0.,
            active_t: 0.,
            step_idx: 0,
            ctrl_held: false,
            aim: Vec2::ZERO,
            gallery_opened: false,
            taken: false,
            done: false,
        }
    }

    fn step(
        &mut self,
        dt: f32,
        mood_active: bool,
        events: &mut Vec<V>,
        gallery_open: &mut bool,
        commands: &mut Commands,
    ) {
        self.elapsed += dt;
        if mood_active {
            self.active_t += dt;
        }
        match self.scene {
            ShotScene::Menu => {
                if !self.taken && self.elapsed >= 5.2 {
                    self.capture(commands);
                } else if self.elapsed >= 5.6 {
                    self.done = true;
                }
            }
            ShotScene::Gallery => {
                if !self.gallery_opened && self.elapsed >= 4.8 {
                    *gallery_open = true;
                    self.gallery_opened = true;
                }
                if !self.taken && self.elapsed >= 5.6 {
                    self.capture(commands);
                } else if self.elapsed >= 6.0 {
                    self.done = true;
                }
            }
            ShotScene::Night1Room => {
                if self.active_t >= 0.8 && !self.ctrl_held {
                    events.push(json!(["keydown", 17, 0, 0]));
                    self.ctrl_held = true;
                    self.aim = Vec2::new(-0.25, -0.1);
                }
                if !self.taken && self.active_t >= 1.5 {
                    self.capture(commands);
                } else if self.active_t >= 1.9 || self.elapsed >= 12.0 {
                    self.done = true;
                }
            }
            ShotScene::Night1Light => {
                let steps: &[(f32, Action)] = &[
                    (0.3, Action::Move(120, 355)),
                    (1.3, Action::Down(120, 355)),
                    (1.38, Action::UpClick(120, 355)),
                    (3.1, Action::CtrlDown),
                ];
                while self.step_idx < steps.len() && self.active_t >= steps[self.step_idx].0 {
                    match steps[self.step_idx].1 {
                        Action::Move(x, y) => {
                            events.push(json!(["mousemove", x, y, 0]));
                            self.aim = Vec2::new(x as f32 / 512. - 1., y as f32 / 384. - 1.);
                        }
                        Action::Down(x, y) => events.push(json!(["mousedown", x, y, 0])),
                        Action::UpClick(x, y) => {
                            events.push(json!(["mouseup", x, y, 0]));
                            events.push(json!(["click", x, y, 0]));
                        }
                        Action::CtrlDown => {
                            events.push(json!(["keydown", 17, 0, 0]));
                            self.ctrl_held = true;
                        }
                        Action::CtrlUp => {}
                    }
                    self.step_idx += 1;
                }
                if !self.taken && self.active_t >= 3.8 {
                    self.capture(commands);
                } else if self.active_t >= 4.2 || self.elapsed >= 14.0 {
                    self.done = true;
                }
            }
        }
    }

    fn capture(&mut self, commands: &mut Commands) {
        self.taken = true;
        if let Some(parent) = self.out.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(self.out.clone()));
    }
}

#[derive(Resource)]
pub struct Profiler {
    profile_path: Option<PathBuf>,
    route: Option<RouteState>,
    shot: Option<ShotState>,
    rows: Vec<String>,
    frame_counter: u64,
    start_instant: Instant,
    last_record: Option<Instant>,
    pub current: FrameSample,
    last_size: (u32, u32),
    flushed: bool,
    warm_done: bool,
    motion_done: bool,
}

impl Profiler {
    pub fn from_env() -> Self {
        let profile_path = std::env::var_os("NIGHT4_PROFILE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let route_active = std::env::var("NIGHT4_BENCH_ROUTE").as_deref() == Ok("night1");
        let shot = std::env::var("NIGHT4_SHOT_SCENE")
            .ok()
            .and_then(|s| {
                Some(match s.as_str() {
                    "menu" => ShotScene::Menu,
                    "gallery" => ShotScene::Gallery,
                    "night1_room" => ShotScene::Night1Room,
                    "night1_light" => ShotScene::Night1Light,
                    _ => return None,
                })
            })
            .map(|scene| {
                let out = std::env::var_os("NIGHT4_SHOT_OUT")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("/tmp/fnaf4-shot.png"));
                ShotState::new(scene, out)
            });
        Self {
            profile_path,
            route: route_active.then(RouteState::default),
            shot,
            rows: Vec::with_capacity(8192),
            frame_counter: 0,
            start_instant: Instant::now(),
            last_record: None,
            current: FrameSample::default(),
            last_size: (0, 0),
            flushed: false,
            warm_done: false,
            motion_done: false,
        }
    }

    pub fn active(&self) -> bool {
        self.profile_path.is_some() || self.route.is_some() || self.shot.is_some()
    }

    pub fn scripted(&self) -> bool {
        self.route.is_some() || self.shot.is_some()
    }

    pub fn initial_scene(&self) -> Option<usize> {
        if let Some(shot) = &self.shot {
            Some(match shot.scene {
                ShotScene::Menu | ShotScene::Gallery => 1,
                ShotScene::Night1Room | ShotScene::Night1Light => 3,
            })
        } else if self.route.is_some() {
            Some(3)
        } else {
            None
        }
    }

    pub fn done(&self) -> bool {
        self.route.as_ref().is_some_and(|r| r.stage == Stage::Done)
            || self.shot.as_ref().is_some_and(|s| s.done)
    }

    pub fn ctrl_held(&self) -> bool {
        self.route.as_ref().is_some_and(|r| r.ctrl_held)
            || self.shot.as_ref().is_some_and(|s| s.ctrl_held)
    }

    pub fn aim(&self) -> Vec2 {
        if let Some(r) = &self.route {
            r.aim
        } else if let Some(s) = &self.shot {
            s.aim
        } else {
            Vec2::ZERO
        }
    }

    pub fn begin_frame(&mut self, dt_secs: f32) {
        self.frame_counter += 1;
        self.current = FrameSample {
            frame: self.frame_counter,
            elapsed_ms: self.start_instant.elapsed().as_secs_f64() * 1000.0,
            dt_ms: dt_secs as f64 * 1000.0,
            phase: self.route.as_ref().map_or("manual", |r| r.stage.as_str()),
            warm_done: self.warm_done,
            ..default()
        };
    }

    pub fn step_script(
        &mut self,
        dt: f32,
        mood_active: bool,
        events: &mut Vec<V>,
        gallery_open: &mut bool,
        commands: &mut Commands,
    ) {
        let warm_done = self.warm_done;
        let motion_done = self.motion_done;
        if let Some(route) = &mut self.route {
            route.step(dt, mood_active, warm_done, motion_done, events);
            self.current.phase = route.stage.as_str();
        } else if let Some(shot) = &mut self.shot {
            shot.step(dt, mood_active, events, gallery_open, commands);
            self.current.phase = "shot";
        }
    }

    pub fn observe_tick(&mut self, draw_ops: &V, audio_ops: &V) {
        if let Some(route) = &mut self.route {
            route.observe(draw_ops, audio_ops);
        }
    }

    pub fn set_warm_done(&mut self, warm_done: bool) {
        self.warm_done = warm_done;
        self.current.warm_done = warm_done;
    }

    pub fn flush(&mut self) {
        if self.flushed {
            return;
        }
        self.flushed = true;
        if let Some(route) = &self.route {
            let c = &route.cold_marks;
            let w = &route.warm_marks;
            eprintln!(
                "BENCH_MARKS cold(ok={})=[L={},R={},C={},B={},F={}] warm(ok={})=[L={},R={},C={},B={},F={}]",
                c.ok(),
                c.left_door,
                c.right_door,
                c.closet,
                c.bed,
                c.flashlight,
                w.ok(),
                w.left_door,
                w.right_door,
                w.closet,
                w.bed,
                w.flashlight
            );
        }
        let Some(path) = &self.profile_path else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut out = String::with_capacity(self.rows.len() * 128 + 256);
        out.push_str(
            "frame,elapsed_ms,dt_ms,wall_dt_ms,frame_gap_us,pace_sleep_us,update_us,post_us,js_us,mask_us,mask_count,png_us,png_count,smooth_us,cairo_us,present_copy_us,display_uploaded,motion_upload_us,motion_uploads,ops,warm_done,motion_done,phase\n",
        );
        for row in &self.rows {
            out.push_str(row);
            out.push('\n');
        }
        if let Err(err) = std::fs::write(path, out) {
            eprintln!("BENCH_WRITE_ERR {}: {err}", path.display());
        } else {
            eprintln!(
                "BENCH_WROTE {} ({} frames)",
                path.display(),
                self.rows.len()
            );
        }
    }
}

impl Drop for Profiler {
    fn drop(&mut self) {
        if self.active() {
            self.flush();
        }
    }
}

pub fn record_frame(
    mut profiler: ResMut<Profiler>,
    stats: Res<motion::FrameStats>,
    window: Single<&Window>,
) {
    if !profiler.active() {
        return;
    }
    let size = (window.physical_width(), window.physical_height());
    if size != profiler.last_size {
        profiler.last_size = size;
        eprintln!(
            "BENCH_WINDOW physical={}x{} logical={:.0}x{:.0} mode={:?} present={:?} focused={}",
            size.0,
            size.1,
            window.width(),
            window.height(),
            window.mode,
            window.present_mode,
            window.focused
        );
    }
    profiler.motion_done = stats.motion_done;
    let now = Instant::now();
    let wall_dt_ms = profiler.last_record.map_or(0., |prev| {
        now.saturating_duration_since(prev).as_secs_f64() * 1000.0
    });
    profiler.last_record = Some(now);
    let post_us = profiler
        .current
        .update_end
        .map_or(0, |t| now.saturating_duration_since(t).as_micros() as u64)
        .saturating_sub(stats.pace_sleep_us);
    let c = &profiler.current;
    if c.frame == 0 {
        return;
    }
    let row = format!(
        "{},{:.3},{:.3},{:.3},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
        c.frame,
        c.elapsed_ms,
        c.dt_ms,
        wall_dt_ms,
        stats.frame_gap_us,
        stats.pace_sleep_us,
        c.update_us,
        post_us,
        c.js_us,
        c.mask_us,
        c.mask_count,
        c.png_us,
        c.png_count,
        c.smooth_us,
        c.cairo_us,
        c.present_copy_us,
        c.display_uploaded as u8,
        stats.motion_upload_us,
        stats.motion_uploads,
        c.ops,
        c.warm_done as u8,
        stats.motion_done as u8,
        c.phase
    );
    profiler.rows.push(row);
    if profiler.done() {
        profiler.flush();
    }
}
