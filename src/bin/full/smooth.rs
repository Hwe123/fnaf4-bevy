use super::*;
// Logic remains on the source clock. Only tween self-contained screen repaints.
#[derive(Default)]
pub struct Smooth {
    previous: V,
    target: V,
    remaining: f32,
    frame: u16,
    next: u16,
    age: f32,
}
impl Smooth {
    pub fn resume(&self, player: &mut motion::Playback) {
        if self.frame != 0 {
            player.behind = true;
            let zoom = if self.frame == 1186 {
                1. + 0.055 * (1. - (-self.age * 3.).exp())
            } else {
                1.
            };
            // A held still must not drift into a predicted neighbouring frame.
            let next = if self.age > 0.055 {
                self.frame
            } else {
                self.next
            };
            player.request = Some((self.frame, next, (self.age * 30.).min(1.), zoom));
        }
    }
    pub fn draw(&mut self, mut list: V, dt: f32, player: &mut motion::Playback) -> V {
        self.age += dt;
        self.remaining = (self.remaining - dt * 60.).max(0.);
        if self.remaining < 0.06 {
            self.remaining = 0.;
        }
        if !list.as_array().unwrap().is_empty() {
            let ops = list.as_array_mut().unwrap();
            let repaint = ops[0][0] == 0
                && ops[0][1] == "fill"
                && ops[0][4] == 1024
                && ops[0][5] == 768
                && ops[0][7] == 1;
            let mut id = 0;
            if repaint {
                // Keep clocks, hints, fades and other foreground sprites in Cairo.
                for i in 1..ops.len() {
                    let a = &ops[i];
                    if a[0] != 0 || a[1] != "img" {
                        break;
                    }
                    if a[7] == 0
                        && a[8] == 0
                        && a[9] == 1024
                        && a[10] == 768
                        && a[11] == 1
                        && a[5] == 1024
                        && a[6] == 768
                    {
                        let Some(n) = a[2]
                            .as_str()
                            .and_then(|s| s.strip_suffix(".png"))
                            .and_then(|s| s.parse::<u16>().ok())
                        else {
                            continue;
                        };
                        if !player.ready(n) {
                            continue;
                        }
                        id = n;
                        ops.drain(1..=i);
                        ops[0] = json!([0, "clearRect", 0, 0, 1024, 768]);
                        break;
                    }
                }
            }
            if self.frame != id {
                let prev = self.frame;
                self.frame = id;
                self.age = 0.;
                self.next = id;
                if id != 0 {
                    // Require an actual sequence match for room images also used as stills.
                    for clip in motion::CLIPS.iter() {
                        if let Some(i) = clip.iter().position(|&x| x == id) {
                            if i > 0 && clip[i - 1] == prev
                                || i == 0 && !matches!(id, 180 | 358 | 325 | 510 | 373 | 88)
                            {
                                self.next = clip.get(i + 1).copied().unwrap_or(id);
                                break;
                            }
                        }
                    }
                }
            }
            if repaint
                && id == 0
                && ops.len() < 256
                && ops
                    .iter()
                    .all(|a| a[0] == 0 && matches!(a[1].as_str(), Some("img" | "fill" | "text")))
            {
                self.previous = std::mem::replace(&mut self.target, list.clone());
                self.remaining = (1. - dt * 60.).clamp(0., 0.5);
            } else {
                self.target = V::Null;
                self.previous = V::Null;
            }
        }
        self.resume(player);
        if self.previous.is_array() && self.target.is_array() {
            if self.remaining == 0. {
                self.previous = V::Null;
                return self.target.clone();
            }
            let mut blended = self.target.clone();
            let mut changed = false;
            for (a, b) in self
                .previous
                .as_array()
                .unwrap()
                .iter()
                .zip(blended.as_array_mut().unwrap())
            {
                if a[1] != "img" || b[1] != "img" || a[2] != b[2] || a[5] != b[5] || a[6] != b[6] {
                    continue;
                }
                for k in [7, 8, 11] {
                    let from = a[k].as_f64().unwrap_or_default();
                    let to = b[k].as_f64().unwrap_or_default();
                    if from != to && (from - to).abs() <= 64. {
                        b[k] = json!(to + (from - to) * self.remaining as f64);
                        changed = true;
                    }
                }
            }
            if changed {
                return blended;
            }
            self.previous = V::Null;
        }
        list
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pan_at_120_and_cut() {
        let mut smooth = Smooth::default();
        let mut player = motion::Playback::default();
        let scene = |x: i32| {
            json!([
                [0, "fill", 0, 0, 1024, 768, "#000000", 1],
                [
                    0,
                    "img",
                    "0023.png",
                    0,
                    0,
                    1300,
                    768,
                    x,
                    0,
                    1300,
                    768,
                    1,
                    "source-over"
                ]
            ])
        };
        let step = 1. / 120.;
        smooth.draw(scene(0), step, &mut player);
        assert_eq!(smooth.draw(scene(-20), step, &mut player)[1][7], -10.);
        assert_eq!(smooth.draw(json!([]), step, &mut player)[1][7], -20);
        assert_eq!(smooth.draw(scene(-200), step, &mut player)[1][7], -200);
    }
    #[test]
    fn motion_assets_complete() {
        let dir = root().parent().unwrap().join("motion");
        for clip in motion::CLIPS.iter() {
            for pair in clip.windows(2) {
                let path = dir.join(format!("{}-{}.flow", pair[0], pair[1]));
                assert_eq!(fs::metadata(path).unwrap().len(), 512 * 384 * 4);
            }
        }
        let mut player = motion::Playback::default();
        for i in 0..11 {
            let mut last = None;
            for tick in 0..100 {
                player.clip(i, tick as f32 / 120., 22.);
                assert_ne!(player.request, last);
                last = player.request;
            }
        }
    }
}
