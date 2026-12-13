mod night;
use bevy::{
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
fn folder() -> PathBuf {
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
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")
        })
        .join("night4-bevy/night")
}
fn setup(
    mut cmd: Commands,
    server: Res<AssetServer>,
    mut bank: ResMut<Bank>,
    mut g: ResMut<Night>,
) {
    bank.unlocked = std::fs::read_to_string(savefile())
        .ok()
        .and_then(|v| v.parse::<u8>().ok())
        .unwrap_or(1)
        .clamp(1, 5);
    g.number = bank.unlocked;
    for f in std::fs::read_dir(folder()).unwrap().flatten() {
        let name = f.file_name().into_string().unwrap();
        let Ok(id) = name.split('.').next().unwrap_or_default().parse::<u16>() else {
            continue;
        };
        if name.ends_with(".png") {
            bank.images.insert(id, server.load(name));
        } else if name.ends_with(".ogg") {
            bank.sounds.insert(id, server.load(name));
        }
    }
    cmd.spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::AutoMin {
                min_width: 1024.,
                min_height: 768.,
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
            2 | 6 => Color::srgb(1., 0.62, 0.37),
            0 | 9 => Color::srgb(0.66, 0.8, 0.95),
            _ => Color::WHITE,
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
    if press(Escape) {
        match g.phase {
            Phase::Title => {
                exit.write(AppExit::Success);
            }
            Phase::Active => g.phase = Phase::Paused,
            Phase::Paused => g.phase = Phase::Active,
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
        .map(|p| (p - win.size() / 2.) / (win.width() / 1024.).min(win.height() / 768.));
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
    mut g: ResMut<Night>,
    mut bank: ResMut<Bank>,
    mut scene: Single<&mut Sprite, With<Scene>>,
    mut labels: Query<(&Line, &mut Text2d)>,
    time: Res<Time>,
    mut cmd: Commands,
    effects: Query<(Entity, &Effect)>,
) {
    let mut lines: [String; 10] = default();
    let mut frame = g.picture();
    let mut brightness = 1.;
    let n = g.number;
    let mut tips = false;
    if !g.ready {
        lines[3] = "Загрузка…".into();
        brightness = 0.3
    } else {
        match g.phase {
            Phase::Title => {
                frame = 517;
                brightness = 0.34 + 0.035 * (time.elapsed_secs() * 3.).sin();
                lines[0] = "ВСПЫШКИ СВЕТА   /   РЕЗКИЕ ЗВУКИ".into();
                lines[1] = "FIVE NIGHTS AT FREDDY’S  4".into();
                lines[2] = format!("‹   НОЧЬ  {n}   ›");
                lines[3] = "ENTER   /   Начать смену".into();
                lines[4] = format!(
                    "Влево / вправо    Выбор ночи      •      Открыто  {} из 5",
                    bank.unlocked
                );
                lines[5] = "P   Испытание Плюштрапа   /   Бонус на один час".into();
                tips = true;
            }
            Phase::Bonus => {
                frame = g.bonus_frame();
                brightness = if g.bonus_lit() { 1. } else { 0.025 };
                lines[0] = format!(
                    "ПЛЮШТРАП     /     {:.0} с",
                    g.bonus.remaining.ceil().max(0.)
                );
                if let Some(success) = g.bonus.result {
                    lines[1] = if success {
                        "ПОЙМАН!"
                    } else {
                        "УПУЩЕН"
                    }
                    .into();
                    lines[2] = if success {
                        "Ночь начнётся в 01:00"
                    } else {
                        "Ночь начнётся в 00:00"
                    }
                    .into();
                    lines[3] = format!("Enter   Начать ночь {n}");
                } else {
                    if g.hints && g.bonus.pos == 5 {
                        lines[3] = "БЕГ!   СВЕТИ!".into()
                    }
                    lines[7] = "Поймай Плюштрапа на кресте. Он движется только в темноте.".into();
                    lines[8] = "Слушай шаги. При звуке бега нажми Ctrl.".into();
                }
            }
            Phase::Active => {
                let t = g.elapsed as u32;
                lines[0] = format!(
                    "НОЧЬ {n}                     {:02}:{:02}                     {}",
                    t / 30,
                    t % 30 * 2,
                    ["Левая дверь", "Правая дверь", "Шкаф", "Кровать", "Спальня"][g.room]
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
                            "A   Левая дверь           W   Шкаф           D   Правая дверь".into();
                        lines[7] = "S   Обернуться к кровати".into();
                    } else {
                        let d = g.danger[r];
                        lines[6] = match r {
                            0 | 1 if d >= 0.55 => "Дыхание!   Держи Shift. Не свети.",
                            0 | 1 if d > 0. => "Шаги вдали   /   Удерживай свет",
                            2 if d > 0. => "Шорох в шкафу   /   Держи Shift",
                            3 if d > 0. => "Шорох на кровати   /   Удерживай свет",
                            _ => "Тихо",
                        }
                        .into();
                        if g.holding > 0. {
                            let seconds = match r {
                                2 => 1.6,
                                3 => 1.1,
                                _ if d >= 0.55 => 1.35,
                                _ => 0.48,
                            };
                            lines[6] = format!("Удерживай ещё {:.1} с", seconds - g.holding);
                        }
                        lines[7] = "Ctrl   Свет       Shift   Закрыть       X   В спальню".into();
                    }
                    let mut noises = vec![];
                    for (i, d) in g.danger.iter().enumerate() {
                        if *d > 0. && i != r {
                            noises.push(["слева", "справа", "в шкафу", "за спиной"][i])
                        }
                    }
                    if !noises.is_empty() {
                        lines[8] = format!("Шум  •  {}", noises.join("   /   "))
                    }
                }
            }
            Phase::Paused => {
                brightness = 0.24;
                lines[1] = "ПАУЗА".into();
                lines[3] = "Esc   Продолжить       Q   В меню".into();
                tips = true;
            }
            Phase::Attack => {}
            Phase::Lost => {
                frame = 15;
                brightness = 0.15;
                lines[1] = "ИГРА ОКОНЧЕНА".into();
                lines[2] = if n == 5 {
                    "Фредбер"
                } else {
                    ["Бонни", "Чика", "Фокси", "Фредди"][g.killer]
                }
                .into();
                lines[3] = "Enter   Повторить       Esc   В меню".into();
                tips = true;
            }
            Phase::Won => {
                frame = 15;
                lines[1] = "06:00".into();
                lines[2] = format!("Ночь {n} пройдена");
                lines[3] = if n == 5 {
                    "Все пять ночей пройдены!   Enter   В меню"
                } else {
                    "Enter   Следующая ночь       P   Плюштрап"
                }
                .into();
            }
        }
    }
    if tips {
        lines[6] = "A / D   Двери         W   Шкаф         S   Кровать         X   Назад".into();
        lines[7] = "Слышишь дыхание? Зажми Shift. Только шаги? Свети Ctrl.".into();
        lines[8] = "Шкаф удерживай закрытым. На кровать направь фонарь.".into();
    }
    if g.phase != Phase::Attack {
        lines[9] = format!(
            "H   Подсказки {}       M   Звук {}       F11   Полный экран       Esc   {}",
            if g.hints { "вкл" } else { "выкл" },
            if g.mute { "выкл" } else { "вкл" },
            if g.phase == Phase::Title {
                "Выход"
            } else if g.phase == Phase::Active {
                "Пауза"
            } else if g.phase == Phase::Paused {
                "Продолжить"
            } else {
                "Меню"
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
                        0.85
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
                        resolution: (1024, 768).into(),
                        ..default()
                    }),
                    ..default()
                }),
        )
        .init_resource::<Night>()
        .init_resource::<Bank>()
        .add_systems(Startup, setup)
        .add_systems(Update, (update, show).chain())
        .run();
}
