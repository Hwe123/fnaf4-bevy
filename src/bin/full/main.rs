#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]
mod bench;
mod gallery;
mod menu;
#[path = "../../motion.rs"]
mod motion;
mod raster;
mod smooth;
use bevy::{
    asset::RenderAssetUsages,
    audio::Volume,
    camera::ScalingMode,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    window::{MonitorSelection, WindowMode},
};
use rquickjs::{ArrayBuffer, CatchResultExt, Context, Ctx, Function, Runtime};
use serde_json::{Value as V, json};
use std::{cell::RefCell, collections::HashMap, fs, path::PathBuf};
thread_local! {static RASTER:RefCell<raster::Raster>=RefCell::default()}
fn root() -> PathBuf {
    if let Some(appdir) = std::env::var_os("APPDIR") {
        let d = PathBuf::from(appdir).join("usr/share/fnaf4/game");
        if d.is_dir() {
            return d;
        }
    }
    let dir = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("game");
    if dir.is_dir() {
        dir
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("game")
    }
}
fn storage() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .or_else(|| std::env::var_os("LOCALAPPDATA"))
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(
                std::env::var_os("HOME")
                    .or_else(|| std::env::var_os("USERPROFILE"))
                    .unwrap_or_default(),
            )
            .join(".local/share")
        })
        .join("night4-bevy/campaign.json")
}
fn pixels<'a>(
    ctx: Ctx<'a>,
    list: String,
    id: u32,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
) -> rquickjs::Result<ArrayBuffer<'a>> {
    RASTER.with_borrow_mut(|r| {
        r.commands(&serde_json::from_str(&list).unwrap());
        ArrayBuffer::new(ctx, r.snapshot(id, x, y, w.min(8192), h.min(8192)))
    })
}
// Replace the interpreter's per-pixel collision loop, preserving the 16-bit
// MSB-first layout, padding word and special six-pixel platform mode.
fn mask<'a>(
    ctx: Ctx<'a>,
    name: String,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    platform: bool,
) -> rquickjs::Result<ArrayBuffer<'a>> {
    RASTER.with_borrow_mut(|r| ArrayBuffer::new(ctx, r.mask(&name, x, y, w, h, platform)))
}
fn with_native_masks(source: &str) -> String {
    let start = source.find("D.prototype={hu:function(").unwrap();
    let end = start + source[start..].find(",HJ:function(").unwrap();
    let mut script = source.to_owned();
    script.replace_range(start..end,r#"D.prototype={hu:function(a,b,c){
      this.width=b.width;this.height=b.height;this.Ga=b.Ga;this.Ea=b.Ea;
      this.lineWidth=(b.width+15)>>4;
      var img=b.ub?a.ba.Hb[b.ub]:b.tb;
      this.R=new Uint16Array(nativeMask(img.id,b.ub?b.pd:0,b.ub?b.qd:0,b.width,b.height,!!(c&D.kl)));
    }"#);
    script
}
struct Engine {
    context: Context,
    voices: HashMap<String, Entity>,
    mute: bool,
    paused: bool,
}
impl Engine {
    fn new() -> Self {
        Self::open(None)
    }
    fn open(test_frame: Option<usize>) -> Self {
        Self::open_with_warm(test_frame, test_frame.is_none() || test_frame == Some(0))
    }
    fn open_with_warm(test_frame: Option<usize>, warm: bool) -> Self {
        if warm {
            RASTER.with_borrow_mut(|r| r.warm_up());
        }
        let runtime = Runtime::new().unwrap();
        runtime.set_max_stack_size(4 * 1024 * 1024);
        let context = Context::full(&runtime).unwrap();
        context.with(|ctx| {
            let g = ctx.globals();
            g.set("nativeMask", Function::new(ctx.clone(), mask).unwrap())
                .unwrap();
            g.set("readPixels", Function::new(ctx.clone(), pixels).unwrap())
                .unwrap();
            g.set(
                "measure",
                Function::new(ctx.clone(), raster::measure).unwrap(),
            )
            .unwrap();
            g.set(
                "fileData",
                Function::new(ctx.clone(), |n: String| -> String {
                    if !matches!(n.as_str(), "fnaf 4.cc1" | "fnaf 4.cch" | "Application.ccj") {
                        return String::new();
                    }
                    fs::read(root().join(n))
                        .unwrap()
                        .into_iter()
                        .map(char::from)
                        .collect()
                })
                .unwrap(),
            )
            .unwrap();
            let meta = fs::read_to_string(root().join("index.json")).unwrap();
            let data = test_frame
                .is_none()
                .then(|| fs::read(storage()).ok())
                .flatten()
                .and_then(|b| serde_json::from_slice::<V>(&b).ok())
                .unwrap_or(json!({}));
            // Preserve the original event interpreter. Load its extracted CCJ data directly.
            let script = with_native_masks(include_str!("../../../game/Runtime.js"));
            let script = if let Some(i) = test_frame {
                script.replace(
                    "this.Db=this.Uw,this.Za=1",
                    &format!("this.Db={i},this.Za=1"),
                )
            } else {
                script.to_owned()
            };
            for code in [
                format!("globalThis.meta={meta};globalThis.saved={data};"),
                include_str!("../../bridge.js").into(),
                script.replace(
                    r#"(new w(this.Wq.kd,"content")).file("Application.ccj").uy()"#,
                    r#"fileData("Application.ccj")"#,
                ),
                "window.gameRuntime=new Runtime('MMFCanvas','resources/fnaf 4.cch');".into(),
            ] {
                let mut opts = rquickjs::context::EvalOptions::default();
                opts.strict = false;
                ctx.eval_with_options::<(), _>(code, opts)
                    .catch(&ctx)
                    .unwrap();
            }
        });
        Self {
            context,
            voices: default(),
            mute: false,
            paused: false,
        }
    }
    fn tick(&self, dt: f64, events: &[V]) -> V {
        self.context.with(|ctx| {
            let func: Function = ctx.globals().get("frameJson").unwrap();
            let input = if events.is_empty() {
                String::new()
            } else {
                serde_json::to_string(events).unwrap()
            };
            let result: String = func.call((dt, input)).catch(&ctx).unwrap();
            serde_json::from_str(&result).unwrap()
        })
    }
}
#[derive(Resource)]
struct Display(Handle<Image>);
#[derive(Component)]
struct PauseCard;
fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::Fixed {
                width: 1024.,
                height: 768.,
            },
            ..OrthographicProjection::default_2d()
        }),
    ));
    let img = images.add(Image::new_fill(
        Extent3d {
            width: 1024,
            height: 768,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 255],
        TextureFormat::Bgra8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    ));
    commands.spawn(Sprite::from_image(img.clone()));
    commands.insert_resource(Display(img));
    commands.spawn((
        PauseCard,
        Visibility::Hidden,
        Sprite::from_color(Color::srgba(0.04, 0.0, 0.0, 0.92), Vec2::new(1024., 154.)),
        Transform::from_xyz(0., 0., 1.),
    ));
    for (text, y, px, color) in [
        ("P A U S E", 24., 32., Color::srgb(0.84, 0.06, 0.04)),
        (
            "P   Resume         M   Audio         Q   Quit",
            -28.,
            19.,
            Color::srgb(0.62, 0.04, 0.03),
        ),
    ] {
        commands.spawn((
            PauseCard,
            Visibility::Hidden,
            Text2d::new(text),
            TextFont {
                font_size: FontSize::Px(px),
                ..default()
            },
            TextColor(color),
            Transform::from_xyz(0., y, 2.),
        ));
    }
}
fn main() {
    let profiler = bench::Profiler::from_env();
    let e = if let Some(scene) = profiler.initial_scene() {
        let mut e = Engine::open_with_warm(Some(scene), true);
        e.mute = true;
        e
    } else {
        Engine::new()
    };
    let mode = if std::env::var("NIGHT4_WINDOW").as_deref() == Ok("windowed") {
        WindowMode::Windowed
    } else {
        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
    };
    App::new()
        .insert_non_send(e)
        .insert_resource(profiler)
        .insert_resource(ClearColor(Color::BLACK))
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: root().to_string_lossy().into(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "FNaF 4 • Campaign".into(),
                        resolution: (1920, 1080).into(),
                        mode,
                        resizable: mode != WindowMode::Windowed,
                        present_mode: bevy::window::PresentMode::AutoNoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins(motion::Motion)
        .add_systems(Startup, setup)
        .add_systems(Update, update)
        .add_systems(
            Last,
            bench::record_frame
                .after(motion::pace)
                .before(motion::mark_frame_end),
        )
        .run();
}
fn key_id(k: KeyCode) -> Option<u32> {
    use KeyCode::*;
    Some(match k {
        Backspace => 8,
        Tab => 9,
        Enter | NumpadEnter => 13,
        ShiftLeft | ShiftRight => 16,
        ControlLeft | ControlRight => 17,
        AltLeft | AltRight => 18,
        Escape | KeyP | F1 => return None,
        Space => 32,
        ArrowLeft => 37,
        ArrowUp => 38,
        ArrowRight => 39,
        ArrowDown => 40,
        Delete => 46,
        Digit0 => 48,
        Digit1 => 49,
        Digit2 => 50,
        Digit3 => 51,
        Digit4 => 52,
        Digit5 => 53,
        Digit6 => 54,
        Digit7 => 55,
        Digit8 => 56,
        Digit9 => 57,
        Numpad0 => 96,
        Numpad1 => 97,
        Numpad2 => 98,
        Numpad3 => 99,
        Numpad4 => 100,
        Numpad5 => 101,
        Numpad6 => 102,
        Numpad7 => 103,
        Numpad8 => 104,
        Numpad9 => 105,
        F2 => 113,
        F3 => 114,
        F4 => 115,
        F5 => 116,
        F6 => 117,
        F7 => 118,
        F8 => 119,
        F9 => 120,
        F10 => 121,
        _ => {
            let name = format!("{k:?}");
            if name.len() != 4 || !name.starts_with("Key") {
                return None;
            }
            name.as_bytes()[3] as u32
        }
    })
}
fn strip_preloader(list: &mut V, angle: f64) -> bool {
    let Some(ops) = list.as_array_mut() else {
        return false;
    };
    if ops.len() >= 3
        && ops[0][0] == 0
        && ops[0][1] == "fill"
        && ops[0][2] == 462
        && ops[0][3] == 378
        && ops[0][4] == 100
        && ops[0][5] == 12
        && ops[1][0] == 0
        && ops[1][1] == "strokeRect"
        && ops[1][2] == 462
        && ops[1][3] == 378
    {
        ops.drain(0..3);
        if !ops.iter().any(|a| a[0] == 0) {
            ops.push(json!([0, "fill", 0, 0, 1024, 768, "#000000", 1]));
            ops.push(json!([0, "clock", angle]));
        }
        true
    } else {
        false
    }
}
#[derive(Default)]
struct Controls {
    smooth: smooth::Smooth,
    gallery: gallery::Gallery,
    last: Option<(i32, i32)>,
    events: Vec<V>,
    focused: bool,
    held: Vec<u32>,
    loading: bool,
    clock_angle: f64,
}
fn update(
    mut engine: NonSendMut<Engine>,
    mut window: Single<&mut Window>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    time: Res<Time>,
    mut state: Local<Controls>,
    mut motion: ResMut<motion::Playback>,
    mut images: ResMut<Assets<Image>>,
    display: Res<Display>,
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut overlay: Query<&mut Visibility, With<PauseCard>>,
    mut sinks: Query<(Entity, &mut AudioSink), Without<motion::room::Ambience>>,
    mut exit: MessageWriter<AppExit>,
    mut profiler: ResMut<bench::Profiler>,
) {
    use KeyCode::*;
    let update_start = std::time::Instant::now();
    let raw_dt = time.delta_secs();
    let route_active = profiler.scripted();
    if profiler.active() {
        profiler.begin_frame(raw_dt);
    }
    if keys.just_pressed(F11) {
        window.mode = if window.mode == WindowMode::Windowed {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        } else {
            WindowMode::Windowed
        }
    }
    if keys.just_pressed(KeyM) {
        engine.mute = !engine.mute;
    }
    let was_paused = engine.paused;
    let closed = if route_active {
        false
    } else {
        state.gallery.input(
            &mut window,
            &keys,
            &buttons,
            was_paused,
            &mut engine.mute,
            raw_dt.min(0.1),
            &mut commands,
            &assets,
        )
    };
    let gallery_open = state.gallery.open;
    if !gallery_open && keys.just_pressed(KeyQ) && engine.paused {
        exit.write(AppExit::Success);
        return;
    }
    if !route_active
        && !closed
        && !gallery_open
        && (keys.just_pressed(KeyP) || keys.just_pressed(Pause))
    {
        engine.paused = !engine.paused
    }
    if !route_active && state.focused && !window.focused {
        engine.paused = true;
    }
    state.focused = window.focused;
    let paused = if route_active {
        false
    } else {
        engine.paused || !window.focused
    };
    let visible = if paused && !gallery_open {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut v in &mut overlay {
        if *v != visible {
            *v = visible;
        }
    }
    let title = if gallery_open {
        "FNaF 4 • Settings"
    } else if paused {
        "FNaF 4 • Paused   |   P — Resume   Q — Quit"
    } else if engine.mute {
        "FNaF 4 • Campaign   |   M — Unmute"
    } else {
        "FNaF 4 • Campaign   |   F11 — Fullscreen   P — Pause"
    };
    if window.title != title {
        window.title = title.into()
    }
    for (entity, mut s) in &mut sinks {
        let paused = if Some(entity) == state.gallery.sound {
            !window.focused
        } else {
            paused || gallery_open
        };
        if s.is_paused() != paused {
            if paused { s.pause() } else { s.play() }
        }
        if s.is_muted() != engine.mute {
            s.toggle_mute()
        }
    }
    if closed || (was_paused != engine.paused && !gallery_open) {
        if let Some(mut image) = images.get_mut(&display.0) {
            let out = image.data.as_mut().unwrap();
            RASTER.with_borrow(|r| r.present(out));
        }
    }
    motion.lens.image = display.0.clone();
    motion.lens.brightness = 1.;
    motion.lens.aim = if route_active {
        profiler.aim()
    } else {
        window
            .cursor_position()
            .map(|p| p / window.size() * 2. - Vec2::ONE)
            .unwrap_or_default()
    };
    motion.lens.menu = state.gallery.menu && !gallery_open;
    motion.lens.portrait = None;
    motion.mood.frozen = paused;
    motion.mood.muted = engine.mute;
    motion.request = None;
    motion.behind = false;
    if !gallery_open && (closed || paused) {
        state.smooth.resume(&mut motion);
    }
    if gallery_open {
        state.gallery.render(
            &mut motion,
            &mut images,
            &display,
            engine.mute,
            window.mode != WindowMode::Windowed,
        );
    }
    if closed {
        if profiler.active() {
            profiler.current.update_us = update_start.elapsed().as_micros() as u64;
            profiler.current.update_end = Some(std::time::Instant::now());
        }
        if route_active && gallery_open {
            let mut g_open = state.gallery.open;
            profiler.step_script(
                raw_dt.min(0.1),
                motion.mood.active,
                &mut state.events,
                &mut g_open,
                &mut commands,
            );
            if profiler.done() {
                exit.write(AppExit::Success);
            }
        }
        return;
    }
    if paused || gallery_open {
        if !state.held.is_empty() {
            for id in std::mem::take(&mut state.held) {
                state.events.push(json!(["keyup", id, 0, 0]));
            }
        }
        if let Some((x, y)) = state.last.take() {
            state.events.push(json!(["mouseup", x, y, 0]));
        }
        if profiler.active() {
            profiler.current.update_us = update_start.elapsed().as_micros() as u64;
            profiler.current.update_end = Some(std::time::Instant::now());
        }
        if route_active && gallery_open {
            let mut g_open = state.gallery.open;
            profiler.step_script(
                raw_dt.min(0.1),
                motion.mood.active,
                &mut state.events,
                &mut g_open,
                &mut commands,
            );
            if profiler.done() {
                exit.write(AppExit::Success);
            }
        }
        return;
    }
    if route_active {
        let mut g_open = state.gallery.open;
        profiler.step_script(
            raw_dt.min(0.1),
            motion.mood.active,
            &mut state.events,
            &mut g_open,
            &mut commands,
        );
        if g_open && !state.gallery.open {
            state.gallery.open = true;
        }
    } else {
        for &k in keys.get_just_pressed() {
            if let Some(id) = key_id(k) {
                state.events.push(json!(["keydown", id, 0, 0]));
                state.held.push(id);
                if id >= 32 {
                    state.events.push(json!(["keypress", id, 0, 0]))
                }
            }
        }
        for &k in keys.get_just_released() {
            if let Some(id) = key_id(k) {
                state.events.push(json!(["keyup", id, 0, 0]));
                state.held.retain(|n| *n != id);
            }
        }
        if let Some(p) = window.cursor_position() {
            let pos = (p - window.size() / 2.) / (window.size() / Vec2::new(1024., 768.))
                + Vec2::new(512., 384.);
            let x = (pos.x as i32).clamp(1, 1023);
            let y = (pos.y as i32).clamp(1, 767);
            let (x, y) = if state.gallery.menu {
                menu::runtime_pos(x, y)
            } else {
                (x, y)
            };
            if state.last != Some((x, y)) {
                state.events.push(json!(["mousemove", x, y, 0]));
                state.last = Some((x, y));
            }
        }
        let (x, y) = state.last.unwrap_or((512, 384));
        for (i, b) in [MouseButton::Left, MouseButton::Middle, MouseButton::Right]
            .into_iter()
            .enumerate()
        {
            if buttons.just_pressed(b) {
                state.events.push(json!(["mousedown", x, y, i]))
            }
            if buttons.just_released(b) {
                state.events.push(json!(["mouseup", x, y, i]));
                state.events.push(json!(["click", x, y, i]))
            }
        }
    }
    let t_js = std::time::Instant::now();
    let mut v = engine.tick((time.delta_secs_f64() * 1000.).min(100.), &state.events);
    let js_us = t_js.elapsed().as_micros() as u64;
    state.events.clear();
    state.clock_angle += time.delta_secs_f64().min(0.1);
    if strip_preloader(&mut v[0], state.clock_angle) {
        state.loading = true;
    } else if v[0]
        .as_array()
        .is_some_and(|ops| ops.iter().any(|a| a[0] == 0))
    {
        state.loading = false;
    } else if state.loading {
        v[0] = json!([
            [0, "fill", 0, 0, 1024, 768, "#000000", 1],
            [0, "clock", state.clock_angle]
        ]);
    }
    if route_active {
        profiler.observe_tick(&v[0], &v[1]);
    }
    let ops_len = v[0].as_array().map_or(0, |a| a.len());
    let mood = &mut motion.mood;
    if !matches!(v[4].as_i64(), Some(3 | 7)) {
        mood.active = false;
    } else if !mood.active
        && v[0].as_array().is_some_and(|ops| {
            ops.iter().any(|a| {
                a[1] == "img"
                    && a[2]
                        .as_str()
                        .is_some_and(|n| n.as_bytes().first().is_some_and(u8::is_ascii_digit))
                    && a[9].as_f64().unwrap_or(0.) >= 1024.
                    && a[10] == 768
            })
        })
    {
        mood.active = true;
    }
    mood.light = if route_active {
        profiler.ctrl_held()
    } else {
        keys.pressed(ControlLeft) || keys.pressed(ControlRight)
    };
    if let Some(ops) = v[0].as_array().filter(|ops| !ops.is_empty()) {
        mood.listening = ops
            .iter()
            .any(|a| matches!(a[2].as_str(), Some("0109.png" | "0233.png")));
    }
    if engine
        .voices
        .get("0023.ogg")
        .and_then(|e| sinks.get(*e).ok())
        .is_some_and(|(_, s)| s.volume().to_linear() > 0.001)
    {
        mood.listening = true;
    }
    if v[4] != 1 {
        state.gallery.menu = false;
    } else if v[0].as_array().is_some_and(|a| !a.is_empty()) {
        state.gallery.menu = menu::layout(&mut v[0], state.gallery.menu_hover);
    }
    motion.lens.menu = state.gallery.menu;
    let t_smooth = std::time::Instant::now();
    let list = state
        .smooth
        .draw(v[0].take(), time.delta_secs().min(0.1), &mut motion);
    let smooth_us = t_smooth.elapsed().as_micros() as u64;
    let (
        cairo_us,
        present_copy_us,
        display_uploaded,
        png_us,
        png_count,
        mask_us,
        mask_count,
        warm_done,
    ) = RASTER.with_borrow_mut(|r| {
        let t_cairo = std::time::Instant::now();
        let dirty = r.commands(&list);
        let cairo_us = t_cairo.elapsed().as_micros() as u64;
        let mut present_copy_us = 0u64;
        let mut uploaded = false;
        if dirty {
            let t_copy = std::time::Instant::now();
            if let Some(mut im) = images.get_mut(&display.0) {
                if let Some(d) = &mut im.data {
                    r.present(d);
                    uploaded = true;
                }
            }
            present_copy_us = t_copy.elapsed().as_micros() as u64;
        }
        let (png_us, png_count, mask_us, mask_count, warm_done) = r.take_stats();
        (
            cairo_us,
            present_copy_us,
            uploaded,
            png_us,
            png_count,
            mask_us,
            mask_count,
            warm_done,
        )
    });
    if v[3] == true {
        if profiler.active() {
            profiler.current.js_us = js_us;
            profiler.current.mask_us = mask_us;
            profiler.current.mask_count = mask_count;
            profiler.current.png_us = png_us;
            profiler.current.png_count = png_count;
            profiler.current.smooth_us = smooth_us;
            profiler.current.cairo_us = cairo_us;
            profiler.current.present_copy_us = present_copy_us;
            profiler.current.display_uploaded = display_uploaded;
            profiler.current.ops = ops_len;
            profiler.set_warm_done(warm_done);
            profiler.current.update_us = update_start.elapsed().as_micros() as u64;
            profiler.current.update_end = Some(std::time::Instant::now());
        }
        exit.write(AppExit::Success);
        return;
    }
    for a in v[1].as_array().unwrap() {
        let id = a[0].as_str().unwrap_or("");
        if !id.ends_with(".ogg")
            || id.len() != 8
            || !id.as_bytes()[..4].iter().all(u8::is_ascii_digit)
        {
            continue;
        }
        let gain = a[1].as_f64().unwrap_or(0.) as f32;
        let level = if gain == -2. {
            a[2].as_f64().unwrap_or(0.) as f32
        } else {
            gain
        };
        if level > 0. {
            match id {
                "0023.ogg" => motion.mood.listening = true,
                "0007.ogg" | "0017.ogg" | "0018.ogg" | "0019.ogg" => motion.mood.pressure = 0.95,
                "0013.ogg" | "0014.ogg" | "0015.ogg" | "0016.ogg" => {
                    motion.mood.pressure = motion.mood.pressure.max(0.58)
                }
                "0022.ogg" | "0024.ogg" | "0065.ogg" => motion.mood.impact = 1.6,
                _ => {}
            }
        }
        let vol =
            |n: f32| Volume::Linear(n.clamp(0., 1.) * if id == "0023.ogg" { 0.75 } else { 0.65 });
        if gain == -2. {
            if let Some(&entity) = engine.voices.get(id) {
                let level = vol(a[2].as_f64().unwrap_or(0.) as f32);
                // Run after deferred spawn, including when the OGG is still loading.
                commands.queue(move |world: &mut World| set_voice_volume(world, entity, level));
            }
            continue;
        }
        if let Some(entity) = engine.voices.remove(id) {
            commands.entity(entity).try_despawn()
        }
        if gain < 0. {
            continue;
        }
        let mut settings = PlaybackSettings::DESPAWN
            .with_volume(vol(gain))
            .with_speed((a[2].as_f64().unwrap_or(1.) as f32).clamp(0.1, 4.));
        settings.muted = engine.mute;
        if let Some(offset) = a[3].as_f64().filter(|v| *v > 0.0 && *v < 1000.) {
            settings = settings.with_start_position(std::time::Duration::from_secs_f64(offset))
        }
        let e = commands
            .spawn((AudioPlayer::new(assets.load(id.to_owned())), settings))
            .id();
        engine.voices.insert(id.into(), e);
    }
    if !route_active && v[2].is_object() {
        let p = storage();
        let tmp = p.with_extension("tmp");
        if let Err(err) = fs::create_dir_all(p.parent().unwrap())
            .and_then(|_| fs::write(&tmp, v[2].to_string()))
            .and_then(|_| fs::rename(tmp, p))
        {
            warn!("Save: {err}")
        }
    }
    if profiler.active() {
        profiler.current.js_us = js_us;
        profiler.current.mask_us = mask_us;
        profiler.current.mask_count = mask_count;
        profiler.current.png_us = png_us;
        profiler.current.png_count = png_count;
        profiler.current.smooth_us = smooth_us;
        profiler.current.cairo_us = cairo_us;
        profiler.current.present_copy_us = present_copy_us;
        profiler.current.display_uploaded = display_uploaded;
        profiler.current.ops = ops_len;
        profiler.set_warm_done(warm_done);
        profiler.current.update_us = update_start.elapsed().as_micros() as u64;
        profiler.current.update_end = Some(std::time::Instant::now());
        if profiler.done() {
            exit.write(AppExit::Success);
        }
    }
}

fn set_voice_volume(world: &mut World, entity: Entity, level: Volume) {
    if let Some(mut sink) = world.get_mut::<AudioSink>(entity) {
        sink.set_volume(level);
    } else if let Some(mut settings) = world.get_mut::<PlaybackSettings>(entity) {
        settings.volume = level;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn silent_bed_while_loading() {
        let mut world = World::new();
        let mut commands = world.commands();
        let id = commands
            .spawn(PlaybackSettings::DESPAWN.with_volume(Volume::Linear(0.2)))
            .id();
        commands.queue(move |world: &mut World| set_voice_volume(world, id, Volume::Linear(0.)));
        world.flush();
        assert_eq!(
            world
                .get::<PlaybackSettings>(id)
                .unwrap()
                .volume
                .to_linear(),
            0.
        );
        set_voice_volume(&mut world, id, Volume::Linear(0.3));
        assert_eq!(
            world
                .get::<PlaybackSettings>(id)
                .unwrap()
                .volume
                .to_linear(),
            0.3
        );
    }

    use super::*;
    #[test]
    fn campaign_route() {
        let e = Engine::open(Some(0));
        let mut writes = 0;
        let mut story = false;
        let mut bedroom = false;
        let mut light = false;

        let mut timings = String::new();
        for i in 0..3450 {
            let begin = std::time::Instant::now();
            let events = match i {
                200 => vec![json!(["mousemove", 200, 210, 0])],
                204 => vec![json!(["mousedown", 200, 210, 0])],
                208 => vec![json!(["mouseup", 200, 210, 0])],
                300 => vec![json!(["keydown", 13, 0, 0])],
                303 => vec![json!(["keyup", 13, 0, 0])],
                2860 => vec![json!(["mousemove", 144, 355, 0])],
                2880 => vec![json!(["mousedown", 144, 355, 0])],
                2885 => vec![json!(["mouseup", 144, 355, 0])],
                3070 => vec![json!(["keydown", 17, 0, 0])],
                3210 => vec![json!(["keyup", 17, 0, 0])],
                1300 => vec![json!(["keydown", 83, 0, 0])],
                1310 => vec![json!(["keyup", 83, 0, 0]), json!(["keydown", 68, 0, 0])],
                1390 => vec![json!(["keyup", 68, 0, 0]), json!(["keydown", 87, 0, 0])],
                1490 => vec![json!(["keyup", 87, 0, 0])],
                1510 | 1610 | 1710 => vec![json!(["keydown", 83, 0, 0])],
                1530 | 1630 | 1730 => {
                    vec![json!(["keyup", 83, 0, 0]), json!(["keydown", 87, 0, 0])]
                }
                1590 | 1690 | 1790 => vec![json!(["keyup", 87, 0, 0])],
                _ if i >= 900 && i < 2400 && i % 80 == 0 => vec![
                    json!(["keydown", 13, 0, 0]),
                    json!(["keydown", 32, 0, 0]),
                    json!(["mousedown", 505, 355, 0]),
                ],
                _ if i >= 900 && i < 2400 && i % 80 == 4 => vec![
                    json!(["keyup", 13, 0, 0]),
                    json!(["keyup", 32, 0, 0]),
                    json!(["mouseup", 505, 355, 0]),
                ],
                _ => vec![],
            };
            let v = e.tick(20., &events);
            let js = begin.elapsed().as_micros();
            if !v[2].is_null() {
                writes += 1;
            }
            if i == 1200 {
                story = v[0].as_array().unwrap().len() > 20
            }
            if i == 2800 {
                bedroom = v[0].to_string().contains("0023.png")
                    || v[0].to_string().contains("0015.png")
                    || v[0].to_string().contains("12 AM")
            }
            if (3070..3210).contains(&i) && v[1].to_string().contains("0003.ogg") {
                light = true
            }
            RASTER.with_borrow_mut(|r| {
                r.commands(&v[0]);
                timings.push_str(&format!(
                    "{i} {js} {} {}\n",
                    begin.elapsed().as_micros(),
                    v[0].as_array().unwrap().len()
                ));
                if [180, 260, 1200, 2250, 2800, 3050, 3170, 3400].contains(&i) {
                    capture(r, format!("route{i}"))
                }
            });
        }
        if let Ok(path) = std::env::var("NIGHT4_TIMINGS") {
            fs::write(path, timings).unwrap();
        }
        assert!(
            story && bedroom && writes > 0,
            "story={story}, bedroom={bedroom}, writes={writes}"
        );
        assert!(light);
    }
    #[test]
    fn storage_roundtrip() {
        let engine = Engine::open(Some(0));
        engine.context.with(|ctx| {
            ctx.eval::<(), _>("localStorage.setItem('check','night 6')")
                .unwrap();
        });
        let v = engine.tick(20., &[]);
        assert_eq!(v[2]["check"], "night 6");
        assert!(engine.tick(20., &[])[2].is_null());
    }
    #[test]
    fn load_scenes() {
        for stage in 0..17 {
            RASTER.with_borrow_mut(|r| *r = Default::default());
            let e = Engine::open(Some(stage));
            let mut seen = false;
            for i in 0..350 {
                let v = e.tick(20., &[]);
                RASTER.with_borrow_mut(|r| {
                    seen |= r.commands(&v[0]);
                    if i == 330 {
                        capture(r, format!("scene{stage:02}"))
                    }
                });
            }
            eprintln!("scene {stage}: rendered {seen}");
            assert!(seen);
        }
    }
    #[test]
    fn night1_full_route_cpu() {
        let e = Engine::open(Some(3));
        let mut left = false;
        let mut right = false;
        let mut closet = false;
        let mut bed = false;
        let mut light = false;
        let mut csv = String::from("tick,js_us,cairo_us,png_us,mask_us,ops\n");
        let phases: &[(&str, usize, &[(usize, &[&str])])] = &[
            ("boot", 320, &[]),
            (
                "left",
                260,
                &[
                    (0, &["mousemove,120,355"]),
                    (40, &["mousedown,120,355"]),
                    (44, &["mouseup,120,355", "click,120,355"]),
                    (120, &["keydown,17,0"]),
                    (155, &["keyup,17,0"]),
                    (165, &["mousemove,512,740"]),
                    (180, &["mousemove,512,384"]),
                ],
            ),
            (
                "right",
                280,
                &[
                    (0, &["mousemove,920,355"]),
                    (50, &["mousedown,920,355"]),
                    (54, &["mouseup,920,355", "click,920,355"]),
                    (130, &["keydown,17,0"]),
                    (165, &["keyup,17,0"]),
                    (175, &["mousemove,512,740"]),
                    (190, &["mousemove,512,384"]),
                ],
            ),
            (
                "closet",
                260,
                &[
                    (0, &["mousemove,512,355"]),
                    (40, &["mousedown,512,355"]),
                    (44, &["mouseup,512,355", "click,512,355"]),
                    (120, &["keydown,17,0"]),
                    (155, &["keyup,17,0"]),
                    (165, &["mousemove,512,740"]),
                    (180, &["mousemove,512,384"]),
                ],
            ),
            (
                "bed",
                260,
                &[
                    (0, &["mousemove,512,740"]),
                    (15, &["mousemove,512,384"]),
                    (80, &["keydown,17,0"]),
                    (120, &["keyup,17,0"]),
                    (130, &["mousemove,512,650"]),
                    (140, &["mousemove,512,710"]),
                    (155, &["mousemove,512,384"]),
                ],
            ),
        ];
        let mut tick = 0usize;
        for &(_, len, script) in phases {
            for i in 0..len {
                let mut events = Vec::new();
                for &(at, cmds) in script {
                    if at == i {
                        for cmd in cmds {
                            let mut parts = cmd.split(',');
                            let kind = parts.next().unwrap();
                            let a: i32 = parts.next().unwrap().parse().unwrap();
                            let b: i32 = parts.next().unwrap().parse().unwrap();
                            events.push(json!([kind, a, b, 0]));
                        }
                    }
                }
                let t0 = std::time::Instant::now();
                let v = e.tick(20., &events);
                let js_us = t0.elapsed().as_micros();
                if let Some(ops) = v[0].as_array() {
                    for a in ops {
                        match a[2].as_str() {
                            Some("0109.png") => left = true,
                            Some("0233.png") => right = true,
                            Some("0325.png" | "0360.png") => closet = true,
                            Some("0497.png" | "0492.png") => bed = true,
                            _ => {}
                        }
                    }
                }
                if v[1].to_string().contains("0003.ogg") {
                    light = true;
                }
                RASTER.with_borrow_mut(|r| {
                    let tc = std::time::Instant::now();
                    r.commands(&v[0]);
                    let cairo_us = tc.elapsed().as_micros();
                    let (png_us, _, mask_us, _, _) = r.take_stats();
                    csv.push_str(&format!(
                        "{tick},{js_us},{cairo_us},{png_us},{mask_us},{}\n",
                        v[0].as_array().map_or(0, |a| a.len())
                    ));
                });
                tick += 1;
            }
        }
        if let Ok(path) = std::env::var("NIGHT4_CPU_ROUTE_CSV") {
            fs::write(path, csv).unwrap();
        }
        assert!(
            left && right && closet && bed && light,
            "left={left}, right={right}, closet={closet}, bed={bed}, light={light}"
        );
    }

    #[test]
    fn preloader_replaced_with_clock() {
        let mut v = json!([
            [0, "fill", 462, 378, 100, 12, "#a0a0a0", 0.2],
            [0, "strokeRect", 462, 378, 100, 12],
            [0, "fill", 463, 379, 30, 10, "#000000", 0.2],
            [1, "clearRect", 0, 0, 560, 169],
            [1, "text", "WARNING!", 0, 0, "21px Castellar", "#ff0000", 1]
        ]);
        assert!(strip_preloader(&mut v, 1.25));
        let ops = v.as_array().unwrap();
        assert!(ops.iter().any(|a| a[0] == 1 && a[1] == "text"));
        assert!(!ops.iter().any(|a| a[1] == "strokeRect"));
        assert!(
            ops.iter()
                .any(|a| a[0] == 0 && a[1] == "clock" && a[2] == 1.25)
        );
    }

    pub(super) fn capture(r: &raster::Raster, name: String) {
        if let Ok(dest) = std::env::var("NIGHT4_TEST_FRAMES") {
            fs::write(
                PathBuf::from(dest).join(format!("{name}.bgra")),
                r.snapshot(0, 0, 0, 1024, 768),
            )
            .unwrap();
        }
    }
}
