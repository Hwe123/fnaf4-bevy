// Coordinates refer to the unmodified Extras sprite sheets in the supplied game.
use super::*;
use cairo::{Context as Canvas, FontSlant, FontWeight, Format, ImageSurface, RadialGradient};
struct Entry {
    name: &'static str,
    night: &'static str,
    tip: &'static str,
    crop: [i32; 5],
    sound: u16,
}
const CAST: [Entry; 7] = [
    Entry {
        name: "Freddy",
        night: "From Night 1",
        tip: "Check the bed and drive away the Freddles with light.",
        crop: [4, 499, 2, 467, 702],
        sound: 22,
    },
    Entry {
        name: "Bonnie",
        night: "From Night 1",
        tip: "Listen carefully at the left door.",
        crop: [11, 353, 2, 318, 719],
        sound: 22,
    },
    Entry {
        name: "Chica",
        night: "From Night 1",
        tip: "Listen carefully at the right door.",
        crop: [5, 428, 2, 447, 714],
        sound: 22,
    },
    Entry {
        name: "Foxy",
        night: "From Night 2",
        tip: "Watch the closet starting from Night 2.",
        crop: [10, 506, 2, 372, 668],
        sound: 22,
    },
    Entry {
        name: "Fredbear",
        night: "From Night 5",
        tip: "Watch both doors, the closet, and the bed.",
        crop: [11, 2, 2, 347, 683],
        sound: 22,
    },
    Entry {
        name: "Plushtrap",
        night: "After Night 1",
        tip: "Minigame. Catch him on the X with your flashlight.",
        crop: [5, 879, 300, 131, 285],
        sound: 24,
    },
    Entry {
        name: "Nightmare",
        night: "From Night 7",
        tip: "Appears in Nightmare mode starting at 04:00.",
        crop: [3, 2, 2, 598, 707],
        sound: 65,
    },
];
const RED: u32 = 0xe8140e;
const WHITE: u32 = 0xc8100a;
const GREY: u32 = 0x940c08;
fn ink(c: &Canvas, n: u32) {
    c.set_source_rgb(
        (n >> 16) as f64 / 255.,
        ((n >> 8) & 255) as f64 / 255.,
        (n & 255) as f64 / 255.,
    )
}
const UI_FONT: &str = if cfg!(target_os = "windows") {
    "Times New Roman"
} else {
    "Liberation Serif"
};
fn text(c: &Canvas, x: f64, y: f64, size: f64, s: &str, col: u32, bold: bool) {
    c.select_font_face(
        UI_FONT,
        FontSlant::Normal,
        if bold {
            FontWeight::Bold
        } else {
            FontWeight::Normal
        },
    );
    c.set_font_size(size);
    ink(c, 0x0a0000);
    c.move_to(x + 1.5, y + 2.);
    let _ = c.show_text(s);
    ink(c, col);
    c.move_to(x, y);
    let _ = c.show_text(s);
}
fn surface(w: i32, h: i32) -> (ImageSurface, Canvas) {
    let s = ImageSurface::create(Format::ARgb32, w, h).unwrap();
    let c = Canvas::new(&s).unwrap();
    (s, c)
}
#[derive(Default)]
pub struct Gallery {
    pub open: bool,
    pub menu: bool,
    pub menu_hover: bool,
    idx: usize,
    hover: i32,
    elapsed: Option<f32>,
    pub sound: Option<Entity>,
    background: Vec<u8>,
    pulse: u32,
    seconds: f32,
    last: Option<(usize, i32, bool, bool, u16)>,
}
impl Gallery {
    fn action(x: i32, y: i32) -> i32 {
        if (816..1004).contains(&x) && (18..68).contains(&y) {
            return 7;
        }
        if (40..426).contains(&x) && (178..570).contains(&y) {
            return (y - 178) / 56;
        }
        if (45..221).contains(&x) && (604..655).contains(&y) {
            return 8;
        }
        if (226..426).contains(&x) && (604..655).contains(&y) {
            return 9;
        }
        if (526..949).contains(&x) && (661..727).contains(&y) {
            return 10;
        }
        -1
    }
    pub fn stop(&mut self, cmd: &mut Commands) {
        self.elapsed = None;
        if let Some(e) = self.sound.take() {
            cmd.entity(e).try_despawn()
        }
    }
    pub fn input(
        &mut self,
        win: &mut Window,
        keys: &ButtonInput<KeyCode>,
        mouse: &ButtonInput<MouseButton>,
        paused: bool,
        mute: &mut bool,
        dt: f32,
        cmd: &mut Commands,
        assets: &AssetServer,
    ) -> bool {
        use KeyCode::*;
        let p = win
            .cursor_position()
            .map(|v| {
                (v - win.size() * 0.5) / (win.size() / Vec2::new(1024., 768.))
                    + Vec2::new(512., 384.)
            })
            .unwrap_or(Vec2::splat(-1.));
        let click = mouse.just_pressed(MouseButton::Left);
        let key = |k| keys.just_pressed(k);
        self.seconds += dt;
        if !self.open {
            self.menu_hover =
                self.menu && !paused && win.focused && menu::hit(p.x as i32, p.y as i32);
            if self.menu_hover && click {
                self.open = true;
                self.last = None;
                self.hover = -1;
            }
            return false;
        }
        if !win.focused {
            return false;
        }
        if let Some(t) = self.elapsed {
            let next = t + dt;
            if key(Escape) || click || key(Space) || next >= 1.42 {
                self.stop(cmd)
            } else {
                self.elapsed = Some(next)
            }
            return false;
        }
        self.hover = Self::action(p.x as i32, p.y as i32);
        let action = if click { self.hover } else { -1 };
        if key(Escape) || action == 7 {
            self.open = false;
            return true;
        }
        if key(ArrowUp) || key(ArrowLeft) {
            self.idx = (self.idx + 6) % 7
        }
        if key(ArrowDown) || key(ArrowRight) {
            self.idx = (self.idx + 1) % 7
        }
        match action {
            0..=6 => self.idx = action as usize,
            8 => *mute = !*mute,
            9 => {
                win.mode = if win.mode == WindowMode::Windowed {
                    WindowMode::BorderlessFullscreen(MonitorSelection::Current)
                } else {
                    WindowMode::Windowed
                }
            }
            _ => {}
        }
        if action == 10 || key(Enter) || key(Space) {
            self.elapsed = Some(0.);
            let mut playback = PlaybackSettings::DESPAWN.with_volume(Volume::Linear(0.32));
            playback.muted = *mute;
            self.sound = Some(
                cmd.spawn((
                    AudioPlayer::new(assets.load(format!("{:04}.ogg", CAST[self.idx].sound))),
                    playback,
                ))
                .id(),
            );
        }
        false
    }
    pub fn render(
        &mut self,
        motion: &mut motion::Playback,
        images: &mut Assets<Image>,
        display: &Display,
        mute: bool,
        full: bool,
    ) {
        let frame = self.elapsed.map_or(0, |t| {
            motion.clip(if self.idx == 5 { 7 } else { self.idx }, t, 22.)
        });
        // Pupil centres in the fixed 1024×768 gallery canvas.
        if frame == 0 {
            motion.lens.portrait = Some(Vec4::from_array(
                [
                    [752., 148., 776., 148.],
                    [734., 159., 757., 158.],
                    [722., 140., 749., 141.],
                    [745., 145., 769., 145.],
                    [746., 140., 771., 141.],
                    [736., 198., 775., 198.],
                    [747., 157., 773., 164.],
                ][self.idx],
            ));
        }
        let key = (self.idx, self.hover, mute, full, frame);
        let pulse = (self.seconds * 10.) as u32;
        let rebuild = self.last != Some(key);
        if !rebuild && (frame != 0 || self.pulse == pulse) {
            return;
        }
        self.last = Some(key);
        self.pulse = pulse;
        if frame != 0 && motion.ready(frame) {
            return;
        }
        if let Some(mut img) = images.get_mut(&display.0) {
            let data = img.data.as_mut().unwrap();
            if frame != 0 {
                RASTER.with_borrow_mut(|r| {
                    if let Some(s) = r.image(&json!(format!("{frame:04}.png"))) {
                        let _ = s.with_data(|d| data.copy_from_slice(d));
                    }
                });
            } else {
                if rebuild {
                    let s = self.card(mute, full);
                    s.with_data(|d| self.background = d.to_vec()).unwrap();
                }
                data.copy_from_slice(&self.background);
                // Slight horizontal tracking noise, without rebuilding the menu.
                for j in 0..3 {
                    let row = ((pulse * 79 + j * 347) % 764) as usize;
                    let start = row * 4096;
                    data.copy_within(start..start + 4096 - 8, start + 8);
                }
            }
        }
    }
    fn card(&self, mute: bool, full: bool) -> ImageSurface {
        let (s, c) = surface(1024, 768);
        let e = &CAST[self.idx];
        RASTER.with_borrow_mut(|r| {
            if let Some(bg) = r.image(&json!("0626.png")) {
                c.save().unwrap();
                c.translate(1024., 0.);
                c.scale(-1., 1.);
                c.set_source_surface(bg, 0., 0.).unwrap();
                c.paint().unwrap();
                c.restore().unwrap();
            }
        });
        let shade = cairo::LinearGradient::new(0., 0., 0., 768.);
        for (pos, alpha) in [(0., 0.23), (0.36, 0.02), (0.58, 0.50), (1., 0.94)] {
            shade.add_color_stop_rgba(pos, 0., 0., 0., alpha);
        }
        c.set_source(&shade).unwrap();
        c.paint().unwrap();
        let glow = RadialGradient::new(738., 339., 5., 738., 339., 345.);
        glow.add_color_stop_rgba(0., 0.36, 0.02, 0.015, 0.70);
        glow.add_color_stop_rgba(1., 0.18, 0., 0., 0.);
        c.set_source(&glow).unwrap();
        c.paint().unwrap();
        text(
            &c,
            80.,
            58.,
            20.,
            "FIVE NIGHTS AT FREDDY’S  4",
            0x980a06,
            false,
        );
        text(&c, 79., 119., 49., "SETTINGS", WHITE, false);
        text(
            &c,
            82.,
            153.,
            19.,
            "A N I M A T R O N I C S",
            0xa80c08,
            false,
        );
        text(
            &c,
            831.,
            48.,
            19.,
            "BACK   [Esc]",
            if self.hover == 7 { RED } else { WHITE },
            false,
        );
        for (j, a) in CAST.iter().enumerate() {
            let y = 178. + j as f64 * 56.;
            let selected = j == self.idx;
            if selected || self.hover == j as i32 {
                let gradient = cairo::LinearGradient::new(0., 0., 465., 0.);
                gradient.add_color_stop_rgba(0., 0.05, 0., 0., 0.9);
                gradient.add_color_stop_rgba(0.75, 0.03, 0., 0., 0.7);
                gradient.add_color_stop_rgba(1., 0.03, 0., 0., 0.);
                c.set_source(&gradient).unwrap();
                c.rectangle(0., y + 3., 465., 49.);
                c.fill().unwrap();
                text(
                    &c,
                    34.,
                    y + 36.,
                    25.,
                    if selected { ">>" } else { ">" },
                    RED,
                    true,
                );
            }
            text(
                &c,
                82.,
                y + 36.,
                27.,
                &a.name.to_uppercase(),
                if selected || self.hover == j as i32 {
                    WHITE
                } else {
                    0xb00c08
                },
                false,
            );
            text(
                &c,
                286.,
                y + 34.,
                19.,
                a.night,
                if selected { 0xd8140e } else { GREY },
                false,
            );
        }
        for (j, x, label) in [
            (8, 54., if mute { "AUDIO OFF" } else { "AUDIO ON" }),
            (9, 235., if full { "WINDOWED" } else { "FULLSCREEN" }),
        ] {
            text(
                &c,
                x,
                638.,
                18.,
                if j == 8 { "[M]" } else { "[F11]" },
                RED,
                false,
            );
            text(
                &c,
                x + if j == 8 { 41. } else { 53. },
                638.,
                18.,
                label,
                if self.hover == j { RED } else { WHITE },
                false,
            );
        }
        text(
            &c,
            54.,
            697.,
            17.,
            "Arrows — Select     Space — Jumpscare",
            GREY,
            false,
        );
        text(
            &c,
            54.,
            725.,
            16.,
            "Loud audio and flashing lights. Press Esc to stop.",
            0x7a0805,
            false,
        );
        let [sheet, x, y, w, h] = e.crop;
        let zoom = (471. / h as f64).min(489. / w as f64);
        RASTER.with_borrow_mut(|r| {
            if let Some(img) = r.image(&json!(format!("portrait-M{sheet:04}.png"))) {
                c.save().unwrap();
                c.translate(738. - w as f64 * zoom * 0.5, 548. - h as f64 * zoom);
                c.scale(zoom, zoom);
                c.rectangle(0., 0., w as f64, h as f64);
                c.clip();
                c.set_source_surface(img, -x as f64, -y as f64).unwrap();
                c.source().set_filter(cairo::Filter::Best);
                c.paint().unwrap();
                c.restore().unwrap();
            }
        });
        let center = |s: &str, y: f64, px: f64, color: u32, bold: bool| {
            c.select_font_face(
                UI_FONT,
                FontSlant::Normal,
                if bold {
                    FontWeight::Bold
                } else {
                    FontWeight::Normal
                },
            );
            c.set_font_size(px);
            text(
                &c,
                738. - c.text_extents(s).unwrap().x_advance() / 2.,
                y,
                px,
                s,
                color,
                bold,
            )
        };
        center(
            &format!("{}   /   {}", e.name.to_uppercase(), e.night),
            596.,
            26.,
            WHITE,
            false,
        );
        center(e.tip, 627., 18., 0x9e0c08, false);
        let hot = self.hover == 10;
        let stripe = cairo::LinearGradient::new(526., 0., 949., 0.);
        for (pos, a) in [(0., 0.), (0.25, 0.75), (0.5, 1.), (0.75, 0.75), (1., 0.)] {
            stripe.add_color_stop_rgba(pos, if hot { 0.86 } else { 0.53 }, 0.015, 0.02, a);
        }
        c.set_source(&stripe).unwrap();
        c.rectangle(526., 661., 423., 66.);
        c.fill().unwrap();
        center(
            if hot {
                ">>   J U M P S C A R E   <<"
            } else {
                "J U M P S C A R E"
            },
            703.,
            27.,
            WHITE,
            false,
        );
        RASTER.with_borrow_mut(|r| {
            if let Some(noise) = r.image(&json!("0927.png")) {
                c.set_source_surface(noise, 0., 0.).unwrap();
                c.paint_with_alpha(0.044).unwrap();
            }
        });
        for y in (0..768).step_by(4) {
            c.set_source_rgba(0., 0., 0., 0.12);
            c.rectangle(0., y as f64, 1024., 1.);
            c.fill().unwrap()
        }
        s
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gallery_frames() {
        let mut g = Gallery::default();
        for (i, a) in CAST.iter().enumerate() {
            g.idx = i;
            let s = g.card(false, false);
            if let Ok(path) = std::env::var("NIGHT4_TEST_FRAMES") {
                s.write_to_png(&mut fs::File::create(format!("{path}/card{i}.png")).unwrap())
                    .unwrap();
            }
            assert_eq!(Gallery::action(125, 200 + i as i32 * 56), i as i32);
            for id in &motion::CLIPS[if i == 5 { 7 } else { i }] {
                let frame = super::super::raster::load(&format!("{id:04}.png")).unwrap();
                assert_eq!((frame.width(), frame.height()), (1024, 768));
            }
            assert!(root().join(format!("{:04}.ogg", a.sound)).is_file());
        }
        assert_eq!(Gallery::action(738, 695), 10)
    }
}
#[cfg(test)]
#[test]
fn preview_controls() {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin {
            file_path: root().to_string_lossy().into(),
            ..default()
        },
    ))
    .init_asset::<AudioSource>();
    let server = app.world().resource::<AssetServer>().clone();
    let mut win = Window {
        resolution: (1920, 1080).into(),
        focused: true,
        ..default()
    };
    let mut g = Gallery::default();
    g.menu = true;
    let mut muted = true;
    let mut input = |g: &mut Gallery, x: f32, y: f32, esc: bool| {
        let mut keys = ButtonInput::default();
        let mut mouse = ButtonInput::default();
        win.set_cursor_position(Some(
            Vec2::new(x, y) * Vec2::new(1920. / 1024., 1080. / 768.),
        ));
        if esc {
            keys.press(KeyCode::Escape)
        } else {
            mouse.press(MouseButton::Left)
        }
        g.input(
            &mut win,
            &keys,
            &mouse,
            false,
            &mut muted,
            0.02,
            &mut app.world_mut().commands(),
            &server,
        )
    };
    input(&mut g, 910., 31., false);
    assert!(!g.open);
    input(&mut g, 510., 480., false);
    assert!(g.open);
    for index in 0..7 {
        input(&mut g, 130., 202. + 56. * index as f32, false);
        assert_eq!(index, g.idx);
        input(&mut g, 731., 690., false);
        assert!(g.sound.is_some() && g.elapsed.is_some());
        input(&mut g, 0., 0., true);
        assert!(g.sound.is_none() && g.elapsed.is_none() && g.open);
    }
    assert!(input(&mut g, 0., 0., true));
    assert!(!g.open);
}
