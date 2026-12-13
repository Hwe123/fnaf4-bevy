mod raster;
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
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")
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
        if test_frame.is_none() || test_frame == Some(0) {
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
                "new Runtime('MMFCanvas','resources/fnaf 4.cch');".into(),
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
            let input = serde_json::to_string(events).unwrap();
            let result = ctx
                .eval::<String, _>(format!("frame({dt},{input})"))
                .catch(&ctx)
                .unwrap();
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
            scaling_mode: ScalingMode::AutoMin {
                min_width: 1024.,
                min_height: 768.,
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
        Sprite::from_color(Color::srgba(0.01, 0.01, 0.02, 0.9), Vec2::new(1024., 154.)),
        Transform::from_xyz(0., 0., 1.),
    ));
    for (text, y, px) in [
        ("P A U S E", 24., 32.),
        ("ESC   Resume         M   Audio         Q   Quit", -28., 19.),
    ] {
        commands.spawn((
            PauseCard,
            Visibility::Hidden,
            Text2d::new(text),
            TextFont {
                font_size: FontSize::Px(px),
                ..default()
            },
            Transform::from_xyz(0., y, 2.),
        ));
    }
}
fn main() {
    let e = Engine::new();
    App::new()
        .insert_non_send(e)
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
                        resolution: (1024, 768).into(),
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_systems(Startup, setup)
        .add_systems(Update, update)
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
        Escape => 27,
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
        F1 => 112,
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
#[derive(Default)]
struct Controls {
    last: Option<(i32, i32)>,
    events: Vec<V>,
    focused: bool,
    held: Vec<u32>,
}
fn update(
    mut engine: NonSendMut<Engine>,
    mut window: Single<&mut Window>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    time: Res<Time>,
    mut state: Local<Controls>,
    mut images: ResMut<Assets<Image>>,
    display: Res<Display>,
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut overlay: Query<&mut Visibility, With<PauseCard>>,
    mut sinks: Query<&mut AudioSink>,
    mut exit: MessageWriter<AppExit>,
) {
    use KeyCode::*;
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
    if keys.just_pressed(KeyQ) && engine.paused {
        exit.write(AppExit::Success);
        return;
    }
    if keys.just_pressed(Escape) || keys.just_pressed(Pause) {
        engine.paused = !engine.paused
    }
    if state.focused && !window.focused {
        engine.paused = true;
    }
    state.focused = window.focused;
    let paused = engine.paused || !window.focused;
    let visible = if paused {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut v in &mut overlay {
        if *v != visible {
            *v = visible;
        }
    }
    let title = if paused {
        "FNaF 4 • Пауза   |   Esc — продолжить   Q — выход"
    } else if engine.mute {
        "FNaF 4 • Campaign   |   M — включить звук"
    } else {
        "FNaF 4 • Campaign   |   F11 — полный экран   Esc — пауза"
    };
    if window.title != title {
        window.title = title.into()
    }
    for mut s in &mut sinks {
        if s.is_paused() != paused {
            if paused { s.pause() } else { s.play() }
        }
        if s.is_muted() != engine.mute {
            s.toggle_mute()
        }
    }
    if paused {
        if !state.held.is_empty() {
            for id in std::mem::take(&mut state.held) {
                state.events.push(json!(["keyup", id, 0, 0]));
            }
        }
        if let Some((x, y)) = state.last.take() {
            state.events.push(json!(["mouseup", x, y, 0]));
        }
        return;
    }
    for &k in keys.get_just_pressed() {
        if let Some(id) = key_id(k) {
            if k == Escape {
                continue;
            }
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
        let pos = (p - window.size() / 2.) / (window.width() / 1024.).min(window.height() / 768.)
            + Vec2::new(512., 384.);
        let x = (pos.x as i32).clamp(1, 1023);
        let y = (pos.y as i32).clamp(1, 767);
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
    let v = engine.tick((time.delta_secs_f64() * 1000.).min(100.), &state.events);
    state.events.clear();
    RASTER.with_borrow_mut(|r| {
        if r.commands(&v[0]) {
            if let Some(mut im) = images.get_mut(&display.0) {
                if let Some(d) = &mut im.data {
                    r.present(d)
                }
            }
        }
    });
    if v[3] == true {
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
        let vol = |n: f32| Volume::Linear(n.clamp(0., 1.) * 0.65);
        if gain == -2. {
            if let Some(entity) = engine.voices.get(id) {
                if let Ok(mut s) = sinks.get_mut(*entity) {
                    s.set_volume(vol(a[2].as_f64().unwrap_or(0.) as f32));
                }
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
    if v[2].is_object() {
        let p = storage();
        let tmp = p.with_extension("tmp");
        if let Err(err) = fs::create_dir_all(p.parent().unwrap())
            .and_then(|_| fs::write(&tmp, v[2].to_string()))
            .and_then(|_| fs::rename(tmp, p))
        {
            warn!("Save: {err}")
        }
    }
}

#[cfg(test)]
mod tests {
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
    fn capture(r: &raster::Raster, name: String) {
        if let Ok(dest) = std::env::var("NIGHT4_TEST_FRAMES") {
            fs::write(
                PathBuf::from(dest).join(format!("{name}.bgra")),
                r.snapshot(0, 0, 0, 1024, 768),
            )
            .unwrap();
        }
    }
}
