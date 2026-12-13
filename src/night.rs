use bevy::prelude::*;
#[derive(PartialEq, Debug, Clone, Copy, Default)]
pub enum Phase {
    #[default]
    Title,
    Active,
    Paused,
    Attack,
    Lost,
    Won,
    Bonus,
}
pub const HOME: usize = 4;
pub const END: f32 = 180.;
#[derive(Resource)]
pub struct Night {
    pub phase: Phase,
    pub number: u8,
    pub elapsed: f32,
    pub room: usize,
    pub transit: f32,
    pub danger: [f32; 4],
    pub holding: f32,
    pub lamp: bool,
    pub shut: bool,
    pub killer: usize,
    pub scare: f32,
    pub audio: Vec<u16>,
    pub mute: bool,
    pub hints: bool,
    pub ready: bool,
    pub bonus: Bonus,
    closing: f32,
    seed: u32,
    spawn: f32,
}
impl Default for Night {
    fn default() -> Self {
        Self {
            phase: Phase::Title,
            number: 1,
            elapsed: 0.,
            room: HOME,
            transit: 0.,
            danger: [0.; 4],
            holding: 0.,
            lamp: false,
            shut: false,
            killer: 0,
            scare: 0.,
            audio: vec![],
            mute: false,
            hints: true,
            ready: false,
            bonus: default(),
            closing: 0.,
            seed: 123,
            spawn: 4.,
        }
    }
}
impl Night {
    pub fn start(&mut self, seed: u32) {
        *self = Self {
            phase: Phase::Active,
            number: self.number,
            seed,
            mute: self.mute,
            hints: self.hints,
            ready: true,
            ..default()
        };
        self.audio.push(57)
    }
    fn random(&mut self) -> usize {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) as usize
    }
    pub fn go(&mut self, to: usize) {
        if self.phase != Phase::Active || self.transit > 0. || self.room == to {
            return;
        }
        self.room = to;
        self.holding = 0.;
        self.transit = 0.38;
        self.closing = 0.;
        self.shut = false;
        self.lamp = false;
        self.audio.push(5);
    }
    fn lose(&mut self, i: usize) {
        self.phase = Phase::Attack;
        self.killer = i;
        self.scare = 0.;
        self.audio.push(22)
    }
    pub fn step(&mut self, dt: f32, light: bool, close: bool) {
        if self.phase == Phase::Attack {
            self.scare += dt;
            if self.scare >= 1.25 {
                self.phase = Phase::Lost
            }
            return;
        }
        if self.phase != Phase::Active {
            return;
        }
        self.elapsed += dt;
        if self.elapsed >= END {
            self.phase = Phase::Won;
            self.audio.push(46);
            return;
        }
        self.transit = (self.transit - dt).max(0.);
        let r = self.room;
        let here = self.transit == 0. && r != HOME;
        let shut = here && close && r != 3;
        let lamp = here && light && !shut;
        if lamp && !self.lamp {
            self.audio.push(3)
        }
        if shut && !self.shut {
            self.audio.push(4)
        }
        self.closing = if shut { self.closing + dt } else { 0. };
        self.shut = shut;
        self.lamp = lamp;
        self.spawn -= dt;
        if self.spawn <= 0. {
            let first = self.random() % 4;
            // On night five only Fredbear moves. Preserve his approach when he changes rooms.
            let mut threat = 0.01;
            if self.number == 5 {
                if let Some(old) = self.danger.iter().position(|&x| x > 0.) {
                    if self.room != old || self.holding == 0. {
                        threat = self.danger[old];
                        self.danger[old] = 0.;
                    } else {
                        self.spawn = 1.;
                    }
                }
            }
            if self.spawn <= 0.
                && let Some(i) = (0..4)
                    .map(|n| (first + n) % 4)
                    .find(|&i| self.danger[i] == 0.)
            {
                self.danger[i] = threat;
                if self.number == 5 {
                    self.audio.push(28)
                }
                self.audio.push([16, 14, 18, 7][i]);
            }
            self.spawn = 10.2 - self.number as f32 * 1.05 - self.elapsed / 82.
                + (self.random() % 120) as f32 / 100.;
        }
        let mut countering = false;
        for i in 0..4 {
            let d = self.danger[i];
            if d == 0. {
                continue;
            }
            let near = d >= 0.55;
            if here && r == i && i < 2 && near && lamp {
                self.lose(i);
                return;
            }
            let correct = match i {
                0 | 1 => {
                    if near {
                        shut
                    } else {
                        lamp
                    }
                }
                2 => shut,
                _ => lamp,
            };
            if r == i && correct {
                countering = true;
                self.holding += dt;
                if self.holding
                    >= [
                        if near { 1.35 } else { 0.48 },
                        if near { 1.35 } else { 0.48 },
                        1.6,
                        1.1,
                    ][i]
                {
                    self.danger[i] = 0.;
                    self.audio.push(if i == 3 { 3 } else { 30 });
                    self.holding = 0.;
                }
            } else {
                self.danger[i] += dt / (21. - self.number as f32 * 1.8 - i as f32 * 0.25);
                if self.danger[i] >= 1. {
                    self.lose(i);
                    return;
                }
            }
        }
        if !countering {
            self.holding = 0.
        }
    }
    pub fn picture(&self) -> u16 {
        if self.phase == Phase::Attack {
            let (base, count) = if self.number == 5 {
                (348, 10)
            } else {
                [(464, 16), (425, 7), (329, 14), (516, 13)][self.killer]
            };
            return base + ((self.scare * 21.) as u16).min(count - 1);
        }
        if self.transit > 0. {
            let i = ((self.transit * 15.) as usize).min(5);
            return match self.room {
                HOME => [15, 56, 54, 52, 320, 323][i],
                0 => [109, 320, 297, 50, 48, 45][i],
                1 => [233, 320, 297, 16, 17, 15][i],
                2 => [325, 320, 297, 538, 56, 15][i],
                _ => [508, 323, 544, 52, 54, 15][i],
            };
        }
        let r = self.room;
        if r == HOME {
            return 15;
        }
        let d = self.danger[r];
        if self.shut {
            let stage = ((self.closing * 18.) as usize).min(3);
            return [
                [114, 80, 83, 86],
                [238, 366, 370, 375],
                [325, 413, 415, 441],
            ][r][stage];
        }
        if !self.lamp {
            return [109, 233, 325, 508][r];
        }
        if self.number == 5 && d > 0. {
            return [263, 265, 266, 267][r];
        }
        match r {
            0 => {
                if d > 0. {
                    5
                } else {
                    95
                }
            }
            1 => {
                if d > 0. {
                    264
                } else {
                    104
                }
            }
            2 => {
                if d > 0.5 {
                    290
                } else if d > 0. {
                    288
                } else {
                    413
                }
            }
            _ => {
                if d > 0.55 {
                    380
                } else if d > 0. {
                    401
                } else {
                    490
                }
            }
        }
    }
    pub fn sound_loop(&self) -> u16 {
        if self.mute || !self.ready {
            return 0;
        }
        match self.phase {
            Phase::Title => 43,
            Phase::Active
                if self.room < 2 && self.transit == 0. && self.danger[self.room] >= 0.55 =>
            {
                23
            }
            Phase::Active => 1,
            _ => 0,
        }
    }
}
#[derive(Default)]
pub struct Bonus {
    pub remaining: f32,
    pub pos: usize,
    pub result: Option<bool>,
    wait: f32,
    lit: bool,
}
impl Night {
    pub fn bonus_start(&mut self, seed: u32) {
        self.start(seed);
        self.phase = Phase::Bonus;
        self.bonus = Bonus {
            remaining: 35.,
            wait: 2.,
            ..default()
        };
    }
    pub fn bonus_tick(&mut self, dt: f32, light: bool) {
        if self.bonus.result.is_some() {
            return;
        }
        self.bonus.remaining -= dt;
        if light && !self.bonus.lit {
            self.audio.push(3)
        }
        self.bonus.lit = light;
        if self.bonus.remaining <= 0. {
            self.bonus.result = Some(false);
            self.audio.push(4);
        } else if light && self.bonus.pos == 5 {
            self.bonus.result = Some(true);
            self.audio.push(10);
        } else if !light {
            self.bonus.wait -= dt;
            if self.bonus.wait <= 0. {
                self.bonus.pos += 1;
                if self.bonus.pos > 5 {
                    self.bonus.result = Some(false);
                    self.audio.push(22)
                } else {
                    self.bonus.wait = if self.bonus.pos == 5 {
                        1.45
                    } else {
                        1.5 + (self.random() % 240) as f32 * 0.01
                    };
                    self.audio.push(if self.bonus.pos == 5 { 5 } else { 30 });
                }
            }
        }
    }
    pub fn bonus_frame(&self) -> u16 {
        if self.bonus.pos > 5 {
            return 953;
        }
        [879, 884, 783, 870, 874, 957][self.bonus.pos]
    }
    pub fn bonus_lit(&self) -> bool {
        self.bonus.lit || self.bonus.result.is_some()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_one_fredbear() {
        let mut g = Night::default();
        g.number = 5;
        g.start(23);
        for _ in 0..1000 {
            g.step(0.02, false, false);
            assert!(g.danger.iter().filter(|&&d| d > 0.).count() <= 1);
        }
        assert_eq!(g.phase, Phase::Lost);
    }
    #[test]
    fn bonus_timing() {
        let mut g = Night::default();
        g.bonus_start(4);
        for _ in 0..2000 {
            g.bonus_tick(0.02, g.bonus.pos == 5)
        }
        assert_eq!(g.bonus.result, Some(true));
        g.bonus_start(1);
        for _ in 0..2000 {
            g.bonus_tick(0.02, false)
        }
        assert_eq!(g.bonus.result, Some(false));
    }
    #[test]
    fn door_hold() {
        let mut g = Night::default();
        g.start(1);
        g.go(1);
        g.danger[1] = 0.7;
        for _ in 0..110 {
            g.step(0.02, false, true);
        }
        assert_eq!(g.danger[1], 0.);
        assert_eq!(g.picture(), 375);
    }
    #[test]
    fn idle_loses() {
        let mut g = Night::default();
        g.start(42);
        for _ in 0..3000 {
            g.step(0.02, false, false);
        }
        assert_eq!(g.phase, Phase::Lost)
    }
    #[test]
    fn breathing() {
        let mut g = Night::default();
        g.start(42);
        g.room = 0;
        g.danger[0] = 0.7;
        assert_eq!(g.sound_loop(), 23);
        g.step(0.02, true, false);
        assert_eq!(g.phase, Phase::Attack)
    }
    #[test]
    fn pause() {
        let mut g = Night::default();
        g.phase = Phase::Paused;
        g.step(1., true, false);
        assert_eq!(g.elapsed, 0.)
    }
    #[test]
    fn five_nights() {
        for n in 1..=5 {
            let mut g = Night::default();
            g.number = n;
            g.start(123);
            for _ in 0..11000 {
                if g.phase != Phase::Active {
                    break;
                }
                if g.room == HOME || g.danger[g.room] == 0. {
                    if let Some(i) = (0..4).find(|&i| g.danger[i] > 0.) {
                        g.go(i)
                    }
                }
                let r = g.room;
                let close = r == 2 || r < 2 && g.danger[r] >= 0.55;
                g.step(1. / 60., !close, close);
            }
            assert_eq!(g.phase, Phase::Won)
        }
    }
}
