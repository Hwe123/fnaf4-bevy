#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]
mod motion;
mod night;
use bevy::{
    asset::{AssetApp, io::AssetSourceBuilder},
    audio::Volume,
    camera::ScalingMode,
    prelude::*,
    sprite::Text2dShadow,
    window::{MonitorSelection, WindowMode},
};
use night::*;
use std::{collections::HashMap, path::PathBuf};
#[derive(Resource, Default)]
struct Bank {
    images: HashMap<u16, Handle<Image>>,
    sounds: HashMap<u16, Handle<AudioSource>>,
    music: Option<(Entity, u16)>,
    unlocked: u8,
}
#[derive(Component)]
struct Scene;
#[derive(Component)]
struct Line(usize);
#[derive(Component)]
struct LoadClock;
#[derive(Component)]
struct ClockHand(f32);
fn folder() -> PathBuf {
    if let Some(appdir) = std::env::var_os("APPDIR") {
        let d = PathBuf::from(appdir).join("usr/share/fnaf4/assets");
        if d.is_dir() {
            return d;
        }
    }
    let base = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("assets");
    if base.is_dir() {
        base
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets")
    }
}
fn savefile() -> PathBuf {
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
        .join("night4-bevy/night")
}
fn setup(
    mut cmd: Commands,
    server: Res<AssetServer>,
    mut bank: ResMut<Bank>,
    mut g: ResMut<Night>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    bank.unlocked = std::fs::read_to_string(savefile())
        .ok()
        .and_then(|v| v.parse::<u8>().ok())
        .unwrap_or(1)
        .clamp(1, 5);
    g.number = bank.unlocked;
    let graded = folder().with_file_name("enhanced");
    for f in std::fs::read_dir(folder()).unwrap().flatten() {
        let name = f.file_name().into_string().unwrap();
        let Ok(id) = name.split('.').next().unwrap_or_default().parse::<u16>() else {
            continue;
        };
        if name.ends_with(".png") {
            let path = if graded.join(&name).is_file() {
                format!("graded://{name}")
            } else {
                name
            };
            bank.images.insert(id, server.load(path));
        } else if name.ends_with(".ogg") {
            bank.sounds.insert(id, server.load(name));
        }
    }
    cmd.spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::Fixed {
                width: 1024.,
                height: 768.,
            },
            ..OrthographicProjection::default_2d()
        }),
    ));
    cmd.spawn((
        Scene,
        Sprite {
            image: bank.images[&15].clone(),
            custom_size: Some(Vec2::new(1024., 768.)),
            ..default()
        },
    ));
    let font = server.load("font.ttf");
    for (i, (y, size)) in [
        (337., 21.),
        (180., 61.),
        (110., 27.),
        (15., 27.),
        (-50., 21.),
        (-110., 19.),
        (-219., 20.),
        (-260., 19.),
        (-302., 18.),
        (-350., 17.),
    ]
    .into_iter()
    .enumerate()
    {
        let col = match i {
            2 | 6 => Color::srgb(0.86, 0.07, 0.04),
            0 | 9 => Color::srgb(0.58, 0.04, 0.03),
            _ => Color::srgb(0.76, 0.05, 0.03),
        };
        cmd.spawn((
            Line(i),
            Text2d::new(""),
            TextFont {
                font: Handle::<Font>::clone(&font).into(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(col),
            TextLayout::justify(Justify::Center),
            Text2dShadow::default(),
            Transform::from_xyz(0., y, 3.),
        ));
    }
    let clock_pos = Vec3::new(454., -326., 5.);
    cmd.spawn((
        LoadClock,
        Mesh2d(meshes.add(Circle::new(19.5))),
        MeshMaterial2d(materials.add(ColorMaterial::from_color(Color::srgba(
            0.05, 0.0, 0.0, 0.92,
        )))),
        Transform::from_translation(clock_pos),
    ));
    cmd.spawn((
        LoadClock,
        Mesh2d(meshes.add(Annulus::new(19.5, 22.0))),
        MeshMaterial2d(materials.add(ColorMaterial::from_color(Color::srgb(0.80, 0.08, 0.05)))),
        Transform::from_translation(clock_pos + Vec3::Z * 0.05),
    ));
    cmd.spawn((
        LoadClock,
        Mesh2d(meshes.add(Circle::new(2.4))),
        MeshMaterial2d(materials.add(ColorMaterial::from_color(Color::srgb(0.95, 0.14, 0.08)))),
        Transform::from_translation(clock_pos + Vec3::Z * 0.25),
    ));
    for (speed, width, len, z, color) in [
        (0.55, 2.6, 10.5, 5.15, Color::srgb(0.86, 0.09, 0.05)),
        (4.2, 1.8, 15.5, 5.20, Color::srgb(0.95, 0.14, 0.08)),
    ] {
        cmd.spawn((
            LoadClock,
            ClockHand(speed),
            Visibility::Visible,
            Transform::from_xyz(clock_pos.x, clock_pos.y, z),
        ))
        .with_children(|p| {
            p.spawn((
                Sprite::from_color(color, Vec2::new(width, len)),
                Transform::from_xyz(0., len * 0.5, 0.),
            ));
        });
    }
}
fn update(
    mut g: ResMut<Night>,
    mut bank: ResMut<Bank>,
    server: Res<AssetServer>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut win: Single<&mut Window>,
    time: Res<Time>,
    mut exit: MessageWriter<AppExit>,
) {
    use KeyCode::*;
    let press = |k| keys.just_pressed(k);
    if press(F11) {
        win.mode = if win.mode == WindowMode::Windowed {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        } else {
            WindowMode::Windowed
        }
    }
    if press(KeyM) {
        g.mute = !g.mute
    }
    if press(KeyH) {
        g.hints = !g.hints
    }
    if (press(KeyP) || press(Pause)) && matches!(g.phase, Phase::Active | Phase::Paused) {
        g.phase = if g.phase == Phase::Active {
            Phase::Paused
        } else {
            Phase::Active
        };
        return;
    }
    if press(Escape) && !matches!(g.phase, Phase::Active | Phase::Paused | Phase::Attack) {
        match g.phase {
            Phase::Title => {
                exit.write(AppExit::Success);
            }
            _ => g.phase = Phase::Title,
        }
        return;
    }
    if !g.ready {
        g.ready = bank
            .images
            .values()
            .all(|h| server.is_loaded_with_dependencies(h.id()));
        return;
    }
    let pos = win
        .cursor_position()
        .map(|p| (p - win.size() / 2.) / (win.size() / Vec2::new(1024., 768.)));
    let click = mouse.just_pressed(MouseButton::Left);
    let enter = press(Enter) || press(Space) || click;
    if press(KeyP) && matches!(g.phase, Phase::Title | Phase::Won) {
        if g.phase == Phase::Won && g.number < 5 {
            g.number += 1
        }
        g.bonus_start(time.elapsed().as_nanos() as u32);
        return;
    }
    match g.phase {
        Phase::Bonus => {
            if let Some(success) = g.bonus.result {
                if enter {
                    g.start(time.elapsed().as_nanos() as u32);
                    if success {
                        g.elapsed = 30.;
                    }
                }
            } else if win.focused {
                g.bonus_tick(
                    time.delta_secs().min(0.1),
                    keys.pressed(ControlLeft)
                        || keys.pressed(ControlRight)
                        || keys.pressed(Space)
                        || mouse.pressed(MouseButton::Left),
                );
            }
        }
        Phase::Title | Phase::Won | Phase::Lost => {
            if g.phase == Phase::Title {
                if press(ArrowLeft) {
                    g.number = (g.number - 1).max(1)
                }
                if press(ArrowRight) {
                    g.number = (g.number + 1).min(bank.unlocked)
                }
            }
            if enter {
                if g.phase == Phase::Won {
                    if g.number == 5 {
                        g.phase = Phase::Title;
                        return;
                    }
                    g.number += 1
                }
                g.start(time.elapsed().as_nanos() as u32)
            }
        }
        Phase::Paused => {
            if press(KeyQ) {
                g.phase = Phase::Title
            } else if enter {
                g.phase = Phase::Active
            }
        }
        Phase::Active | Phase::Attack => {
            if !win.focused && g.phase == Phase::Active {
                g.phase = Phase::Paused;
                return;
            }
            let mut to = None;
            for (i, k) in [KeyA, KeyD, KeyW, KeyS, KeyX].into_iter().enumerate() {
                if press(k) {
                    to = Some(i)
                }
            }
            if g.room == HOME && click {
                if let Some(p) = pos {
                    to = Some(if p.y > 190. {
                        3
                    } else if p.x < -180. {
                        0
                    } else if p.x > 180. {
                        1
                    } else {
                        2
                    })
                }
            }
            if press(Backspace) || mouse.just_pressed(MouseButton::Middle) {
                to = Some(HOME)
            }
            if let Some(dest) = to {
                g.go(dest)
            }
            let light = keys.pressed(ControlLeft)
                || keys.pressed(ControlRight)
                || keys.pressed(Space)
                || mouse.pressed(MouseButton::Left);
            let shut = keys.pressed(ShiftLeft)
                || keys.pressed(ShiftRight)
                || mouse.pressed(MouseButton::Right);
            g.step(time.delta_secs().min(0.1), light, shut);
            if g.phase == Phase::Won {
                bank.unlocked = bank.unlocked.max((g.number + 1).min(5));
                let path = savefile();
                if let Err(e) = std::fs::create_dir_all(path.parent().unwrap())
                    .and_then(|_| std::fs::write(path, bank.unlocked.to_string()))
                {
                    warn!("{e}")
                }
            }
        }
    }
}
#[derive(Component)]
struct Effect(u16);
fn show(
    mut motion: ResMut<motion::Playback>,
    mut g: ResMut<Night>,
    mut bank: ResMut<Bank>,
    mut scene: Single<&mut Sprite, With<Scene>>,
    mut labels: Query<(&Line, &mut Text2d)>,
    time: Res<Time>,
    mut cmd: Commands,
    effects: Query<(Entity, &Effect)>,
    mut clock_vis: Query<&mut Visibility, With<LoadClock>>,
    mut hands: Query<(&ClockHand, &mut Transform)>,
) {
    let mut lines: [String; 10] = default();
    let mut frame = g.picture();
    let mut brightness = 1.;
    let n = g.number;
    let mut tips = false;
    let clock_visible = if g.ready {
        Visibility::Hidden
    } else {
        Visibility::Visible
    };
    for mut v in &mut clock_vis {
        if *v != clock_visible {
            *v = clock_visible;
        }
    }
    if !g.ready {
        brightness = 0.0;
        let t = time.elapsed_secs();
        for (hand, mut transform) in &mut hands {
            transform.rotation = Quat::from_rotation_z(-t * hand.0);
        }
    } else {
        match g.phase {
            Phase::Title => {
                frame = 517;
                brightness = 0.34 + 0.035 * (time.elapsed_secs() * 3.).sin();
                lines[0] = "FLASHING LIGHTS   /   LOUD AUDIO".into();
                lines[1] = "FIVE NIGHTS AT FREDDY’S  4".into();
                lines[2] = format!("‹   NIGHT  {n}   ›");
                lines[3] = "ENTER   /   Start Night".into();
                lines[4] = format!(
                    "Left / Right    Select Night      •      Unlocked  {} of 5",
                    bank.unlocked
                );
                lines[5] = "P   Fun with Plushtrap   /   1-Hour Bonus".into();
                tips = true;
            }
            Phase::Bonus => {
                frame = g.bonus_frame();
                brightness = if g.bonus_lit() { 1. } else { 0.025 };
                lines[0] = format!(
                    "PLUSHTRAP     /     {:.0} s",
                    g.bonus.remaining.ceil().max(0.)
                );
                if let Some(success) = g.bonus.result {
                    lines[1] = if success { "CAUGHT!" } else { "MISSED" }.into();
                    lines[2] = if success {
                        "Night will start at 01:00"
                    } else {
                        "Night will start at 00:00"
                    }
                    .into();
                    lines[3] = format!("Enter   Start Night {n}");
                } else {
                    if g.hints && g.bonus.pos == 5 {
                        lines[3] = "RUNNING!   FLASHLIGHT!".into()
                    }
                    lines[7] = "Catch Plushtrap on the X. He only moves in the dark.".into();
                    lines[8] = "Listen for footsteps. Press Ctrl when you hear him run.".into();
                }
            }
            Phase::Active => {
                let t = g.elapsed as u32;
                lines[0] = format!(
                    "NIGHT {n}                     {:02}:{:02}                     {}",
                    t / 30,
                    t % 30 * 2,
                    ["Left Door", "Right Door", "Closet", "Bed", "Bedroom"][g.room]
                );
                if g.transit > 0. {
                    brightness = if frame == 320 || frame == 323 || frame == 297 {
                        2.
                    } else {
                        0.72
                    }
                } else if g.hints {
                    let r = g.room;
                    if r == HOME {
                        lines[6] =
                            "A   Left Door           W   Closet           D   Right Door".into();
                        lines[7] = "S   Check Bed".into();
                    } else {
                        let d = g.danger[r];
                        lines[6] = match r {
                            0 | 1 if d >= 0.55 => "Breathing!   Hold Shift. Do not shine light.",
                            0 | 1 if d > 0. => "Distant footsteps   /   Hold Flashlight",
                            2 if d > 0. => "Rustling in closet   /   Hold Shift",
                            3 if d > 0. => "Noise on the bed   /   Hold Flashlight",
                            _ => "Quiet",
                        }
                        .into();
                        if g.holding > 0. {
                            let seconds = match r {
                                2 => 1.6,
                                3 => 1.1,
                                _ if d >= 0.55 => 1.35,
                                _ => 0.48,
                            };
                            lines[6] = format!("Hold {:.1} s longer", seconds - g.holding);
                        }
                        lines[7] = "Ctrl   Light       Shift   Shut       X   Bedroom".into();
                    }
                    let mut noises = vec![];
                    for (i, d) in g.danger.iter().enumerate() {
                        if *d > 0. && i != r {
                            noises.push(["left", "right", "closet", "behind"][i])
                        }
                    }
                    if !noises.is_empty() {
                        lines[8] = format!("Noise  •  {}", noises.join("   /   "))
                    }
                }
            }
            Phase::Paused => {
                brightness = 0.24;
                lines[1] = "PAUSED".into();
                lines[3] = "P   Resume       Q   Menu".into();
                tips = true;
            }
            Phase::Attack => {}
            Phase::Lost => {
                frame = 15;
                brightness = 0.15;
                lines[1] = "GAME OVER".into();
                lines[2] = if n == 5 {
                    "Fredbear"
                } else {
                    ["Bonnie", "Chica", "Foxy", "Freddy"][g.killer]
                }
                .into();
                lines[3] = "Enter   Retry       Esc   Menu".into();
                tips = true;
            }
            Phase::Won => {
                frame = 15;
                lines[1] = "06:00".into();
                lines[2] = format!("Night {n} Complete");
                lines[3] = if n == 5 {
                    "All five nights complete!   Enter   Menu"
                } else {
                    "Enter   Next Night       P   Plushtrap"
                }
                .into();
            }
        }
    }
    if tips {
        lines[6] = "A / D   Doors         W   Closet         S   Bed         X   Back".into();
        lines[7] = "Hear breathing? Hold Shift. Only footsteps? Shine Ctrl.".into();
        lines[8] = "Hold the closet shut. Shine the flashlight on the bed.".into();
    }
    if g.phase != Phase::Attack {
        lines[9] = format!(
            "H   Hints {}       M   Audio {}       F11   Fullscreen       {}",
            if g.hints { "on" } else { "off" },
            if g.mute { "off" } else { "on" },
            if g.phase == Phase::Title {
                "Esc   Quit"
            } else if g.phase == Phase::Active {
                "P   Pause"
            } else if g.phase == Phase::Paused {
                "P   Resume"
            } else {
                "Esc   Menu"
            }
        )
    }
    for (id, mut label) in &mut labels {
        if label.0 != lines[id.0] {
            label.0 = std::mem::take(&mut lines[id.0])
        }
    }
    if matches!(frame, 109 | 233 | 508) && g.phase == Phase::Active {
        brightness = 2.8;
    }
    motion.mood.active = matches!(g.phase, Phase::Active | Phase::Paused | Phase::Bonus);
    motion.mood.frozen = g.phase == Phase::Paused;
    motion.mood.light = if g.phase == Phase::Bonus {
        g.bonus_lit()
    } else {
        g.lamp
    };
    motion.mood.muted = g.mute;
    motion.mood.listening = g.room < 2 && g.transit <= 0. && !g.lamp;
    if g.phase == Phase::Active {
        motion.mood.pressure = g.danger.iter().copied().fold(0., f32::max);
    }
    motion.request = None;
    if g.phase == Phase::Attack {
        let id = motion.clip(
            if g.number == 5 {
                4
            } else {
                [1, 2, 3, 0][g.killer]
            },
            g.scare,
            22.,
        );
        if !motion.ready(id) {
            motion.request = None;
        }
    }
    scene.image = bank.images[&frame].clone();
    scene.rect = if matches!(frame, 15..=17 | 45 | 48 | 50 | 52 | 54 | 56 | 544) {
        let x = 138.
            + if g.phase == Phase::Active {
                (g.elapsed * 0.75).sin() * 28.
            } else {
                0.
            };
        Some(Rect::new(x, 0., x + 1024., 768.))
    } else {
        None
    };
    scene.color = Color::srgb(brightness, brightness, brightness);
    motion.lens.transit = g.transit > 0. && g.phase == Phase::Active;
    motion.lens.image = scene.image.clone();
    motion.lens.crop = scene.rect;
    motion.lens.brightness = scene.color.to_linear().red;
    motion.lens.aim = Vec2::new(
        match g.room {
            0 => -0.35,
            1 => 0.35,
            _ => 0.,
        },
        0.,
    );
    let music = g.sound_loop();
    if bank.music.map_or(0, |m| m.1) != music {
        if let Some((e, _)) = bank.music.take() {
            cmd.entity(e).despawn();
        }
        if music > 0 {
            let e = cmd
                .spawn((
                    AudioPlayer::new(bank.sounds[&music].clone()),
                    PlaybackSettings::LOOP.with_volume(Volume::Linear(if music == 23 {
                        0.98
                    } else {
                        0.23
                    })),
                ))
                .id();
            bank.music = Some((e, music))
        }
    }
    for (entity, fx) in &effects {
        if g.mute
            || matches!(g.phase, Phase::Paused | Phase::Title | Phase::Lost)
            || fx.0 == 7 && (g.danger[3] == 0. || g.phase != Phase::Active)
            || fx.0 == 46 && g.phase != Phase::Won
            || fx.0 == 22 && !matches!(g.phase, Phase::Attack | Phase::Bonus)
        {
            cmd.entity(entity).try_despawn();
        }
    }
    let mute = g.mute;
    for id in g.audio.drain(..) {
        if !mute {
            cmd.spawn((
                Effect(id),
                AudioPlayer::new(bank.sounds[&id].clone()),
                PlaybackSettings::DESPAWN.with_volume(Volume::Linear(
                    if id == 22 || id == 7 || id == 46 {
                        0.20
                    } else {
                        0.48
                    },
                )),
            ));
        }
    }
}
fn main() {
    App::new()
        .register_asset_source(
            "graded",
            AssetSourceBuilder::platform_default(
                &folder().with_file_name("enhanced").to_string_lossy(),
                None,
            ),
        )
        .insert_resource(ClearColor(Color::BLACK))
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: folder().to_string_lossy().into(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "FNaF 4  •  Rust + Bevy".into(),
                        resolution: (1920, 1080).into(),
                        mode: WindowMode::BorderlessFullscreen(MonitorSelection::Current),
                        present_mode: bevy::window::PresentMode::AutoNoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .init_resource::<Night>()
        .init_resource::<Bank>()
        .add_plugins(motion::Motion)
        .add_systems(Startup, setup)
        .add_systems(Update, (update, show).chain())
        .run();
}
