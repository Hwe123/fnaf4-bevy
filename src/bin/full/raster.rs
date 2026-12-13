use cairo::{Context, Filter, FontSlant, FontWeight, Format, ImageSurface, Operator};
use serde_json::Value as V;
use std::{collections::HashMap, fs::File, io::BufReader};
#[derive(Default)]
pub struct Raster {
    layers: HashMap<u32, (ImageSurface, Context)>,
    cache: HashMap<String, (ImageSurface, u64)>,
    tick: u64,
    warm: Option<std::sync::mpsc::Receiver<(String, cairo::ImageSurfaceDataOwned)>>,
    pinned: HashMap<String, ImageSurface>,
    previous: Vec<V>,
}
fn number(v: &V) -> f64 {
    v.as_f64().unwrap_or(0.)
}
fn font(c: &Context, name: &str) {
    let size = name
        .split("px")
        .next()
        .unwrap()
        .split_whitespace()
        .last()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(14.);
    let face = if name.contains("LCD") {
        "monospace"
    } else if name.contains("Times") || name.contains("Antiqua") {
        "serif"
    } else {
        "sans"
    };
    c.select_font_face(
        face,
        FontSlant::Normal,
        if name.contains("bold") {
            FontWeight::Bold
        } else {
            FontWeight::Normal
        },
    );
    c.set_font_size(size);
}
pub fn measure(name: String, text: String) -> f64 {
    let c = Context::new(ImageSurface::create(Format::ARgb32, 1, 1).unwrap()).unwrap();
    font(&c, &name);
    c.text_extents(&text).map_or(0., |v| v.x_advance())
}
fn color(c: &Context, v: &V, alpha: f64) {
    let s = v.as_str().unwrap_or("#000000").trim_start_matches('#');
    let n = u32::from_str_radix(s, 16).unwrap_or(0);
    c.set_source_rgba(
        (n >> 16 & 255) as f64 / 255.,
        (n >> 8 & 255) as f64 / 255.,
        (n & 255) as f64 / 255.,
        alpha,
    );
}
fn load(name: &str) -> Option<ImageSurface> {
    let file = File::open(super::root().join(name)).ok()?;
    ImageSurface::create_from_png(&mut BufReader::new(file)).ok()
}
impl Raster {
    // Keep the frequently revisited room and corridor sequences out of the LRU.
    // The render thread never waits for a worker, including on a cold start.
    pub fn warm_up(&mut self) {
        if self.warm.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.warm = Some(rx);
        let mut names: Vec<_> = (1..=20).map(|i| format!("M{i:04}.png")).collect();
        let ranges = [
            626, 746, 749, 732, 739, 1009, 1018, 978, 977, 1005, 1031, 654,
        ];
        names.extend(
            ranges
                .into_iter()
                .chain(1..=260)
                .chain(286..=325)
                .chain(358..=376)
                .chain(403..=424)
                .chain(490..=494)
                .chain(504..=511)
                .chain(534..=548)
                .map(|i| format!("{i:04}.png")),
        );
        let names = std::sync::Arc::new(names);
        for lane in 0..3 {
            let names = names.clone();
            let tx = tx.clone();
            std::thread::spawn(move || {
                for name in names.iter().skip(lane).step_by(3) {
                    if let Some(data) = load(name).and_then(|img| img.take_data().ok()) {
                        if tx.send((name.clone(), data)).is_err() {
                            break;
                        }
                    }
                }
            });
        }
    }
    fn collect_ready(&mut self) {
        if let Some(rx) = &self.warm {
            for (name, data) in rx.try_iter() {
                self.cache.remove(&name);
                self.pinned.insert(name, data.into_inner());
            }
        }
    }

    fn image(&mut self, key: &V) -> Option<ImageSurface> {
        if let Some(i) = key.as_u64() {
            return self.layers.get(&(i as u32)).map(|p| p.0.clone());
        }
        let name = key.as_str()?;
        if !name.ends_with(".png") || name.contains('/') || name.contains("..") {
            return None;
        }
        self.collect_ready();
        if let Some(img) = self.pinned.get(name) {
            return Some(img.clone());
        }
        self.tick += 1;
        if let Some((s, time)) = self.cache.get_mut(name) {
            *time = self.tick;
            return Some(s.clone());
        }
        let img = load(name)?;
        if self.cache.len() >= 72 {
            let oldest = self.cache.iter().min_by_key(|p| p.1.1).unwrap().0.clone();
            self.cache.remove(&oldest);
        }
        self.cache.insert(name.to_owned(), (img.clone(), self.tick));
        Some(img)
    }
    pub fn mask(
        &mut self,
        name: &str,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        platform: bool,
    ) -> Vec<u16> {
        let stride = w.div_ceil(16);
        let mut bits = vec![0u16; stride * h + 1];
        let Some(src) = self.image(&V::String(name.to_owned())) else {
            return bits;
        };
        let cols = w.min((src.width() as usize).saturating_sub(x));
        let rows = h.min((src.height() as usize).saturating_sub(y));
        if cols == 0 || rows == 0 {
            return bits;
        }
        if src.format() == Format::Rgb24 {
            let n = if platform { rows.min(6) } else { rows };
            for row in bits.chunks_exact_mut(stride).take(n) {
                row[..cols / 16].fill(u16::MAX);
                if cols % 16 != 0 {
                    row[cols / 16] = u16::MAX << (16 - cols % 16);
                }
            }
            return bits;
        }
        let mut top = vec![usize::MAX; cols];
        let _ = src.with_data(|data| {
            for j in 0..rows {
                let offset = (y + j) * src.stride() as usize + x * 4;
                for (i, pixel) in data[offset..offset + 4 * cols].chunks_exact(4).enumerate() {
                    if pixel[3] == 0 {
                        continue;
                    }
                    if platform {
                        if top[i] == usize::MAX {
                            top[i] = j + 6;
                        }
                        if j >= top[i] {
                            continue;
                        }
                    }
                    bits[j * stride + i / 16] |= 0x8000 >> (i % 16);
                }
            }
        });
        bits
    }
    pub fn commands(&mut self, list: &V) -> bool {
        let ops = list.as_array().unwrap();
        if ops.is_empty() {
            return false;
        }
        // Only skip self-contained opaque repaints that use immutable PNGs.
        let cacheable = ops.len() < 64
            && ops[0][0] == 0
            && ops[0][1] == "fill"
            && ops[0][2] == 0
            && ops[0][3] == 0
            && ops[0][4] == 1024
            && ops[0][5] == 768
            && ops[0][7] == 1
            && ops
                .iter()
                .all(|a| a[0] == 0 && (a[1] == "fill" || (a[1] == "img" && a[2].is_string())));
        if cacheable && self.previous == *ops {
            return false;
        }
        self.previous.clear();
        if cacheable {
            self.previous.extend_from_slice(ops)
        }
        let mut changed = false;
        for a in list.as_array().unwrap() {
            let id = number(&a[0]) as u32;
            let op = a[1].as_str().unwrap_or("");
            let f = |i: usize| number(&a[i]);
            if op == "init" {
                let w = (f(2) as i32).clamp(1, 8192);
                let h = (f(3) as i32).clamp(1, 8192);
                let s = ImageSurface::create(Format::ARgb32, w, h).unwrap();
                let c = Context::new(&s).unwrap();
                self.layers.insert(id, (s, c));
                continue;
            }
            if op == "drop" {
                self.layers.remove(&id);
                continue;
            }
            let Some((_, c)) = self.layers.get(&id) else {
                continue;
            };
            let c = c.clone();
            if id == 0 {
                changed = true
            }
            match op {
                "img" => {
                    let (sx, sy, sw, sh, x, y, w, h) =
                        (f(3), f(4), f(5), f(6), f(7), f(8), f(9), f(10));
                    if sw <= 0. || sh <= 0. || w <= 0. || h <= 0. || f(11) <= 0. {
                        continue;
                    }
                    let (px, py) = c.user_to_device(x, y);
                    let (qx, qy) = c.user_to_device(x + w, y + h);
                    if id == 0
                        && c.matrix().xy() == 0.
                        && (px.min(qx) >= 1024.
                            || py.min(qy) >= 768.
                            || px.max(qx) <= 0.
                            || py.max(qy) <= 0.)
                    {
                        continue;
                    }
                    let Some(img) = self.image(&a[2]) else {
                        continue;
                    };
                    let _ = c.save();
                    c.rectangle(x, y, w, h);
                    c.clip();
                    c.translate(x, y);
                    c.scale(w / sw, h / sh);
                    let _ = c.set_source_surface(img, -sx, -sy);
                    c.source().set_filter(Filter::Nearest);
                    c.set_operator(match a[12].as_str().unwrap_or("") {
                        "lighter" => Operator::Add,
                        "source-atop" => Operator::Atop,
                        "xor" => Operator::Xor,
                        "multiply" => Operator::Multiply,
                        "screen" => Operator::Screen,
                        _ => Operator::Over,
                    });
                    let _ = c.paint_with_alpha(f(11).min(1.));
                    let _ = c.restore();
                }
                "fill" if a.as_array().unwrap().len() > 3 => {
                    color(&c, &a[6], f(7));
                    c.rectangle(f(2), f(3), f(4), f(5));
                    let _ = c.fill();
                }
                "fill" => {
                    let _ = c.fill();
                }
                "text" => {
                    font(&c, a[5].as_str().unwrap_or(""));
                    color(&c, &a[6], f(7));
                    c.move_to(f(3), f(4) + c.font_extents().map_or(12., |e| e.ascent()));
                    let _ = c.show_text(a[2].as_str().unwrap_or(""));
                }
                "clearRect" => {
                    let _ = c.save();
                    c.set_operator(Operator::Clear);
                    c.rectangle(f(2), f(3), f(4), f(5));
                    let _ = c.fill();
                    let _ = c.restore();
                }
                "save" => {
                    let _ = c.save();
                }
                "restore" => {
                    let _ = c.restore();
                }
                "scale" if f(2) != 0. && f(3) != 0. => c.scale(f(2), f(3)),
                "translate" => c.translate(f(2), f(3)),
                "rotate" => c.rotate(f(2)),
                "transform" | "setTransform" => {
                    let m = cairo::Matrix::new(f(2), f(3), f(4), f(5), f(6), f(7));
                    if op == "transform" {
                        c.transform(m)
                    } else {
                        c.set_matrix(m)
                    }
                }
                "beginPath" => c.new_path(),
                "closePath" => c.close_path(),
                "clip" => c.clip(),
                "rect" => c.rectangle(f(2), f(3), f(4), f(5)),
                "moveTo" => c.move_to(f(2), f(3)),
                "lineTo" => c.line_to(f(2), f(3)),
                "stroke" => {
                    let _ = c.stroke();
                }
                "arc" => c.arc(f(2), f(3), f(4), f(5), f(6)),
                "strokeRect" => {
                    c.rectangle(f(2), f(3), f(4), f(5));
                    let _ = c.stroke();
                }
                _ => {}
            }
        }
        changed
    }
    pub fn snapshot(&self, id: u32, x: usize, y: usize, w: usize, h: usize) -> Vec<u8> {
        let mut out = vec![0; w * h * 4];
        if let Some((s, _)) = self.layers.get(&id) {
            let bytes = w.min((s.width() as usize).saturating_sub(x)) * 4;
            if bytes > 0 {
                let _ = s.with_data(|d| {
                    for i in 0..h.min((s.height() as usize).saturating_sub(y)) {
                        let k = (y + i) * s.stride() as usize + x * 4;
                        out[i * w * 4..i * w * 4 + bytes].copy_from_slice(&d[k..k + bytes]);
                    }
                });
            }
        }
        out
    }
    pub fn present(&self, out: &mut [u8]) {
        if let Some((s, _)) = self.layers.get(&0) {
            let _ = s.with_data(|d| {
                if out.len() == d.len() {
                    out.copy_from_slice(d)
                }
            });
        }
    }
}
