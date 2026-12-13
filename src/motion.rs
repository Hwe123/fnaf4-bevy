#[path = "room.rs"]
pub mod room;
use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
    sprite_render::{Material2d, Material2dPlugin},
};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, mpsc},
    time::{Duration, Instant},
};
pub static CLIPS: LazyLock<Vec<Vec<u16>>> =
    LazyLock::new(|| serde_json::from_str(include_str!("clips.json")).unwrap());
const SHADER: Handle<Shader> = uuid_handle!("96af6c86-d6ae-43bb-90c4-613762316005");
#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct MotionMaterial {
    #[uniform(0)]
    params: Vec4,
    #[uniform(0)]
    travel: Vec4,
    #[texture(1)]
    #[sampler(4)]
    a: Handle<Image>,
    #[texture(2)]
    b: Handle<Image>,
    #[texture(3)]
    flow: Handle<Image>,
}
impl Material2d for MotionMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}
#[derive(Resource, Default)]
pub struct Playback {
    pub mood: room::Mood,
    pub lens: room::Lens,
    pub behind: bool,
    pub request: Option<(u16, u16, f32, f32)>,
    frames: HashMap<u16, Handle<Image>>,
    maps: HashMap<(u16, u16), Handle<Image>>,
}
impl Playback {
    pub fn ready(&self, id: u16) -> bool {
        self.frames.contains_key(&id)
    }
    pub fn clip(&mut self, index: usize, seconds: f32, rate: f32) -> u16 {
        let ids = &CLIPS[index];
        let pos = (seconds * rate).min((ids.len() - 1) as f32);
        let i = pos as usize;
        let a = ids[i];
        let b = ids[(i + 1).min(ids.len() - 1)];
        let zoom = if a == 1186 {
            1. + 0.055 * (1. - (-seconds * 3.).exp())
        } else {
            1.
        };
        self.request = Some((a, b, pos.fract(), zoom));
        a
    }
}
#[derive(Resource, Default)]
pub struct FrameStats {
    pub frame_gap_us: u64,
    pub pace_sleep_us: u64,
    pub motion_upload_us: u64,
    pub motion_uploads: u32,
    pub motion_done: bool,
    pub last_frame_end: Option<Instant>,
}
#[derive(Resource)]
struct Queue(Mutex<mpsc::Receiver<(u16, u16, Image)>>);
pub struct Motion;
impl Plugin for Motion {
    fn build(&self, app: &mut App) {
        room::install(app);
        app.add_plugins(Material2dPlugin::<MotionMaterial>::default())
            .init_resource::<Playback>()
            .init_resource::<FrameStats>()
            .add_systems(Startup, init)
            .add_systems(
                PostUpdate,
                render
                    .before(bevy::transform::TransformSystems::Propagate)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            )
            .add_systems(First, mark_frame_start.before(bevy::time::TimeSystems))
            .add_systems(Last, (pace, mark_frame_end).chain());
    }
}
fn mark_frame_start(mut stats: ResMut<FrameStats>) {
    let enter = Instant::now();
    stats.frame_gap_us = stats
        .last_frame_end
        .map_or(0, |t| enter.saturating_duration_since(t).as_micros() as u64);
    stats.motion_upload_us = 0;
    stats.motion_uploads = 0;
}
pub fn mark_frame_end(mut stats: ResMut<FrameStats>) {
    stats.last_frame_end = Some(Instant::now());
}
pub fn pace(mut next: Local<Option<Instant>>, mut stats: ResMut<FrameStats>) {
    let step = Duration::from_secs_f64(1. / 120.);
    let spin_margin = Duration::from_micros(1200);
    let enter = Instant::now();
    let deadline = next.unwrap_or(enter);
    if deadline > enter {
        let mut now = enter;
        while deadline > now {
            let rem = deadline - now;
            if rem > spin_margin {
                std::thread::sleep(rem - spin_margin);
            } else {
                std::hint::spin_loop();
            }
            now = Instant::now();
        }
        stats.pace_sleep_us = now.saturating_duration_since(enter).as_micros() as u64;
        *next = Some(deadline + step);
    } else {
        stats.pace_sleep_us = 0;
        *next = Some(
            if enter.saturating_duration_since(deadline) > Duration::from_micros(1500) {
                enter + step
            } else {
                deadline + step
            },
        );
    }
}
fn init(
    mut cmd: Commands,
    mut shaders: ResMut<Assets<Shader>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<MotionMaterial>>,
) {
    shaders
        .insert(
            SHADER.id(),
            Shader::from_wgsl(include_str!("motion.wgsl"), "motion.wgsl"),
        )
        .unwrap();
    cmd.spawn((
        Mesh2d(meshes.add(Rectangle::new(1024., 768.))),
        MeshMaterial2d(mats.add(MotionMaterial {
            params: Vec4::Y,
            travel: Vec4::ZERO,
            a: default(),
            b: default(),
            flow: default(),
        })),
        Transform::from_xyz(0., 0., 0.5),
        Visibility::Hidden,
    ));
    let (tx, rx) = mpsc::sync_channel(8);
    cmd.insert_resource(Queue(Mutex::new(rx)));
    let base = std::env::var_os("APPDIR")
        .map(|d| std::path::PathBuf::from(d).join("usr/share/fnaf4"))
        .filter(|d| d.join("game").is_dir() || d.join("assets").is_dir())
        .unwrap_or_else(|| {
            let exe = std::env::current_exe()
                .unwrap()
                .parent()
                .unwrap()
                .to_owned();
            if exe.join("game").is_dir() || exe.join("assets").is_dir() {
                exe
            } else {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            }
        });
    std::thread::spawn(move || {
        let mut loaded = std::collections::HashSet::new();
        for clip in CLIPS[11..].iter().chain(CLIPS[..11].iter()) {
            for (i, &id) in clip.iter().enumerate() {
                if loaded.insert(id) {
                    let Some(s) = source_image(&base.join("game"), &format!("{id:04}.png"), true)
                    else {
                        continue;
                    };
                    if (s.width(), s.height()) != (1024, 768) {
                        continue;
                    }
                    let Ok(bytes) = s.take_data() else { continue };
                    let data = bytes.to_vec();
                    let image = texture(data, 1024, 768, TextureFormat::Bgra8UnormSrgb);
                    if tx.send((id, id, image)).is_err() {
                        return;
                    }
                }
                if i > 0 {
                    let prev = clip[i - 1];
                    if let Ok(bytes) = std::fs::read(base.join(format!("motion/{prev}-{id}.flow")))
                    {
                        if bytes.len() == 512 * 384 * 4
                            && tx
                                .send((
                                    prev,
                                    id,
                                    texture(bytes, 512, 384, TextureFormat::Rgba8Unorm),
                                ))
                                .is_err()
                        {
                            return;
                        }
                    }
                }
            }
        }
    });
}
fn texture(bytes: Vec<u8>, width: u32, height: u32, format: TextureFormat) -> Image {
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bytes,
        format,
        RenderAssetUsages::RENDER_WORLD,
    )
}
fn render(
    mut player: ResMut<Playback>,
    q: Res<Queue>,
    mut imgs: ResMut<Assets<Image>>,
    mut mats: ResMut<Assets<MotionMaterial>>,
    mut stats: ResMut<FrameStats>,
    mut screen: Single<(
        &MeshMaterial2d<MotionMaterial>,
        &mut Visibility,
        &mut Transform,
    )>,
) {
    let t_upload = Instant::now();
    let mut uploads = 0u32;
    {
        let rx = q.0.lock().unwrap();
        for _ in 0..2 {
            match rx.try_recv() {
                Ok((a, b, img)) => {
                    let h = imgs.add(img);
                    if a == b {
                        player.frames.insert(a, h);
                    } else {
                        player.maps.insert((a, b), h);
                    }
                    uploads += 1;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    stats.motion_done = true;
                    break;
                }
            }
        }
    }
    stats.motion_upload_us = t_upload.elapsed().as_micros() as u64;
    stats.motion_uploads = uploads;
    let (mat, vis, transform) = &mut *screen;
    **vis = Visibility::Hidden;
    let Some((a, b, t, z)) = player.request else {
        return;
    };
    let Some(first) = player.frames.get(&a) else {
        return;
    };
    let flow = player.maps.get(&(a, b));
    let second = player.frames.get(&b);
    let mut m = mats.get_mut(&mat.0).unwrap();
    // One brief push-in at contact. Avoid changing the shared room stills.
    let mut impact = 0.;
    let mut phase_angle = 0.;
    if let Some((clip, i)) = CLIPS[..11]
        .iter()
        .enumerate()
        .find_map(|(k, c)| c.iter().position(|&id| id == a).map(|i| (k, i)))
    {
        let contact = [10., 7., 6., 15., 11., 13., 0., 7., 8., 9., 7.][clip];
        if i >= 3 {
            let phase = (i as f32 + t - contact).max(0.);
            phase_angle = phase * 1.88 + clip as f32;
            impact = (1. - (-phase * 2.7).exp()) * (-phase * 0.36).exp();
        }
    }
    m.params = Vec4::new(
        if flow.is_some() && second.is_some() {
            t.clamp(0., 1.)
        } else {
            0.
        },
        z + impact * 0.107,
        impact,
        phase_angle,
    );
    m.travel = if player.behind && player.mood.active && player.mood.impact <= 0. {
        Vec4::new(player.mood.time, player.lens.run, 0., 0.)
    } else {
        Vec4::ZERO
    };
    m.a = first.clone();
    m.b = second.unwrap_or(first).clone();
    m.flow = flow.unwrap_or(first).clone();
    transform.translation.z = if player.behind { -0.5 } else { 0.5 };
    **vis = Visibility::Visible;
}

pub fn source_image(
    game: &std::path::Path,
    name: &str,
    graded: bool,
) -> Option<cairo::ImageSurface> {
    let read = |path| {
        let file = std::fs::File::open(path).ok()?;
        cairo::ImageSurface::create_from_png(&mut std::io::BufReader::new(file)).ok()
    };
    if graded
        && let Some(parent) = game.parent()
        && let Some(s) = read(parent.join("enhanced").join(name))
    {
        return Some(s);
    }
    read(game.join(name))
}
