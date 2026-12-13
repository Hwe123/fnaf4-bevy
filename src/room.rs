use super::*;
use bevy::{audio::Volume, sprite_render::AlphaMode2d};
const ROOM_SHADER: Handle<Shader> = uuid_handle!("224af7ef-ba15-4adb-8f29-45be9ca96b11");
#[derive(Asset, TypePath, AsBindGroup, Clone, Default)]
struct RoomMaterial {
    #[uniform(0)]
    state: Vec4,
    #[uniform(0)]
    lens: Vec4,
    #[uniform(0)]
    crop: Vec4,
    #[uniform(0)]
    eyes: Vec4,
    #[texture(1)]
    #[sampler(2)]
    image: Handle<Image>,
}
impl Material2d for RoomMaterial {
    fn fragment_shader() -> ShaderRef {
        ROOM_SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}
#[derive(Default)]
pub struct Lens {
    pub image: Handle<Image>,
    pub menu: bool,
    pub portrait: Option<Vec4>,
    pub crop: Option<Rect>,
    pub aim: Vec2,
    pub brightness: f32,
    pub transit: bool,
    drift: Vec2,
    pub(super) run: f32,
    clock: f32,
    last_eyes: Option<Vec4>,
    reveal: f32,
}
impl Lens {
    fn advance(&mut self, dt: f32, moving: bool) {
        if self.portrait != self.last_eyes {
            self.reveal = 0.;
            self.last_eyes = self.portrait;
        }
        self.reveal = (self.reveal + dt * 2.15).min(1.);
        self.clock = (self.clock + dt) % 3600.;
        self.drift +=
            (self.aim.clamp(Vec2::splat(-1.), Vec2::ONE) - self.drift) * (1. - (-dt * 8.).exp());
        self.run += ((moving as u8 as f32) - self.run) * (1. - (-dt * 11.).exp());
    }
}
#[derive(Default)]
pub struct Mood {
    pub active: bool,
    pub frozen: bool,
    pub muted: bool,
    pub light: bool,
    pub listening: bool,
    pub pressure: f32,
    pub impact: f32,
    pub(super) time: f32,
    lamp: f32,
    stress: f32,
    duck: f32,
    shadow: f32,
}
impl Mood {
    fn advance(&mut self, dt: f32) {
        if !self.active {
            *self = Self::default();
            return;
        }
        if self.frozen {
            return;
        }
        self.impact = (self.impact - dt).max(0.);
        self.time = (self.time + dt) % 48.;
        self.lamp += ((self.light as u8 as f32) - self.lamp)
            * (1. - (-dt * if self.light { 25. } else { 7. }).exp());
        self.shadow = 0.;
        for (start, len) in [(8.4, 2.8), (20.8, 1.8), (33.15, 3.4), (43.1, 1.6)] {
            let phase = ((self.time - start) / len).clamp(0., 1.);
            self.shadow += (phase * std::f32::consts::PI).sin().powi(2);
        }
        self.pressure = (self.pressure - dt * 0.13).clamp(0., 1.);
        self.stress +=
            (self.pressure.max(self.shadow * 0.56) - self.stress) * (1. - (-dt * 4.).exp());
        let target = if self.impact > 0. {
            0.
        } else if self.listening {
            0.08
        } else {
            1.
        };
        self.duck += (target - self.duck)
            * (1.
                - (-dt
                    * if self.listening || self.impact > 0. {
                        24.
                    } else {
                        1.8
                    })
                .exp());
    }
}
#[derive(Component)]
pub struct Ambience(bool);
#[derive(Resource)]
struct Stems([Handle<AudioSource>; 2]);
pub fn install(app: &mut App) {
    app.add_plugins(Material2dPlugin::<RoomMaterial>::default())
        .add_systems(Startup, setup)
        .add_systems(
            PostUpdate,
            update.before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
        );
}
fn setup(
    mut cmd: Commands,
    mut shaders: ResMut<Assets<Shader>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<RoomMaterial>>,
    mut sounds: ResMut<Assets<AudioSource>>,
) {
    shaders
        .insert(
            ROOM_SHADER.id(),
            Shader::from_wgsl(include_str!("room.wgsl"), "room.wgsl"),
        )
        .unwrap();
    cmd.spawn((
        Mesh2d(meshes.add(Rectangle::new(1024., 768.))),
        MeshMaterial2d(mats.add(RoomMaterial::default())),
        Transform::from_xyz(0., 0., 0.75),
        Visibility::Hidden,
    ));
    let mut source = |bytes: &'static [u8]| {
        sounds.add(AudioSource {
            bytes: bytes.into(),
        })
    };
    cmd.insert_resource(Stems([
        source(include_bytes!("room.ogg")),
        source(include_bytes!("pulse.ogg")),
    ]));
}
fn update(
    mut cmd: Commands,
    time: Res<Time>,
    mut motion: ResMut<Playback>,
    mut mats: ResMut<Assets<RoomMaterial>>,
    mut layer: Single<(&MeshMaterial2d<RoomMaterial>, &mut Visibility)>,
    stems: Res<Stems>,
    mut tracks: Query<(Entity, &Ambience, Option<&mut AudioSink>)>,
) {
    let dt = time.delta_secs().min(0.1);
    let moving =
        motion.lens.transit || (motion.request.is_some_and(|(a, b, _, _)| a != b) && motion.behind);
    let Playback { mood: m, lens, .. } = &mut *motion;
    m.advance(dt);
    let (mat, vis) = &mut *layer;
    let mode = if lens.menu {
        2.
    } else if lens.portrait.is_some() {
        3.
    } else if m.active && m.impact <= 0. {
        1.
    } else {
        0.
    };
    **vis = if mode != 0. {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    if mode != 0. && !m.frozen {
        lens.advance(dt, moving);
        let mut material = mats.get_mut(&mat.0).unwrap();
        material.state = Vec4::new(
            if mode == 1. { m.time } else { lens.clock },
            m.lamp,
            m.stress,
            m.shadow,
        );
        material.lens = Vec4::new(
            lens.drift.x,
            lens.drift.y,
            if mode == 3. { lens.reveal } else { lens.run },
            mode,
        );
        material.crop = lens
            .crop
            .map(|r| Vec4::new(r.min.x / 1300., r.width() / 1300., 0., lens.brightness))
            .unwrap_or(Vec4::new(0., 1., 0., lens.brightness));
        material.image = lens.image.clone();
        material.eyes = lens.portrait.unwrap_or_default();
    }
    if m.active && !m.frozen {
        if tracks.is_empty() {
            for (i, src) in stems.0.iter().enumerate() {
                cmd.spawn((
                    Ambience(i == 1),
                    AudioPlayer::new(src.clone()),
                    PlaybackSettings::LOOP.with_volume(Volume::Linear(0.)),
                ));
            }
        }
    }
    for (entity, stem, sink) in &mut tracks {
        if !m.active {
            cmd.entity(entity).try_despawn();
            continue;
        }
        if let Some(mut s) = sink {
            if s.is_paused() != m.frozen {
                if m.frozen { s.pause() } else { s.play() }
            }
            let gain = if stem.0 {
                s.set_speed(1. + m.stress * 0.65);
                0.21 * m.stress.powi(2)
            } else {
                0.14
            };
            s.set_volume(Volume::Linear(if m.muted { 0. } else { gain * m.duck }));
        }
    }
}
#[test]
fn quiet_and_pause() {
    let mut m = Mood {
        active: true,
        pressure: 1.,
        ..default()
    };
    for _ in 0..120 {
        m.advance(1. / 120.)
    }
    assert!(m.duck > 0.8 && m.stress > 0.7);
    m.listening = true;
    for _ in 0..20 {
        m.advance(1. / 120.)
    }
    assert!(m.duck < 0.11);
    m.frozen = true;
    let t = m.time;
    m.advance(1.);
    assert_eq!(m.time, t);
    m.active = false;
    m.advance(0.);
    assert_eq!(m.time, 0.);
}

#[test]
fn lens_eases_and_restarts_on_selection() {
    let mut lens = Lens {
        aim: Vec2::new(4., -3.),
        portrait: Some(Vec4::ONE),
        ..default()
    };
    for _ in 0..100 {
        lens.advance(1. / 120., true);
    }
    assert_eq!(lens.reveal, 1.);
    assert!(lens.run > 0.99 && lens.drift.x <= 1. && lens.drift.y >= -1.);
    lens.portrait = Some(Vec4::ZERO);
    lens.advance(1. / 120., false);
    assert!(lens.reveal < 0.05 && lens.run < 0.99);
}
