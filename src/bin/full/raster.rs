use cairo::{Context, Filter, FontSlant, FontWeight, Format, ImageSurface, Operator};
use serde_json::Value as V;
use std::collections::{HashMap, HashSet};
#[derive(Default)]
pub struct Raster {
    layers: HashMap<u32, (ImageSurface, Context)>,
    cache: HashMap<String, (ImageSurface, u64)>,
    tick: u64,
    warm: Option<std::sync::mpsc::Receiver<(String, cairo::ImageSurfaceDataOwned, bool)>>,
    pinned: HashMap<String, ImageSurface>,
    opaque: HashSet<String>,
    previous: Vec<V>,
    png_us: u64,
    png_count: u32,
    mask_us: u64,
    mask_count: u32,
    warm_done: bool,
}
fn draw_loading_clock(c: &Context, angle: f64) {
    let _ = c.save();
    let (cx, cy, r) = (966.0, 710.0, 22.0);
    c.arc(cx, cy, r, 0.0, std::f64::consts::TAU);
    c.set_source_rgba(0.05, 0.0, 0.0, 0.92);
    let _ = c.fill_preserve();
    c.set_source_rgba(0.80, 0.08, 0.05, 0.95);
    c.set_line_width(2.4);
    let _ = c.stroke();

    c.set_source_rgba(0.62, 0.05, 0.03, 0.90);
    c.set_line_width(1.5);
    for i in 0..12 {
        let a = i as f64 * (std::f64::consts::TAU / 12.0);
        let (dx, dy) = (a.cos(), a.sin());
        c.move_to(cx + dx * (r - 5.5), cy + dy * (r - 5.5));
        c.line_to(cx + dx * (r - 2.0), cy + dy * (r - 2.0));
    }
    let _ = c.stroke();

    let hour = angle * 0.55 - std::f64::consts::FRAC_PI_2;
    c.set_source_rgba(0.86, 0.09, 0.05, 0.98);
    c.set_line_width(2.6);
    c.move_to(cx, cy);
    c.line_to(cx + hour.cos() * 10.5, cy + hour.sin() * 10.5);
    let _ = c.stroke();

    let minute = angle * 4.2 - std::f64::consts::FRAC_PI_2;
    c.set_source_rgba(0.95, 0.14, 0.08, 1.0);
    c.set_line_width(1.8);
    c.move_to(cx, cy);
    c.line_to(cx + minute.cos() * 15.5, cy + minute.sin() * 15.5);
    let _ = c.stroke();

    c.arc(cx, cy, 2.4, 0.0, std::f64::consts::TAU);
    let _ = c.fill();
    let _ = c.restore();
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
pub(super) fn load(name: &str) -> Option<ImageSurface> {
    let game = super::root();
    // UI and portraits share atlases. Use graded copies only for the portrait crop.
    let source = name.strip_prefix("portrait-").unwrap_or(name);
    super::motion::source_image(&game, source, !name.starts_with('M'))
}
fn is_all_opaque(format: Format, data: &[u8]) -> bool {
    format == Format::Rgb24 || data.chunks_exact(4).all(|p| p[3] != 0)
}
fn warm_priority(name: &str) -> u8 {
    if name.starts_with('M') {
        return 0;
    }
    let Some(id) = name
        .strip_suffix(".png")
        .and_then(|s| s.parse::<u16>().ok())
    else {
        return 3;
    };
    if (1..=328).contains(&id)
        || (358..=424).contains(&id)
        || (490..=548).contains(&id)
        || matches!(
            id,
            626 | 654 | 732 | 739 | 746 | 749 | 977 | 978 | 1005 | 1009 | 1018 | 1031
        )
    {
        1
    } else if id <= 654 {
        2
    } else {
        3
    }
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
        let mut names: Vec<String> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(super::root()) {
            for entry in entries.flatten() {
                if let Ok(name) = entry.file_name().into_string() {
                    if name.ends_with(".png") {
                        names.push(name);
                    }
                }
            }
        }
        if names.is_empty() {
            names.extend((1..=20).map(|i| format!("M{i:04}.png")));
            let ranges = [
                626, 746, 749, 732, 739, 1009, 1018, 978, 977, 1005, 1031, 654,
            ];
            names.extend(
                ranges
                    .into_iter()
                    .chain(1..=328)
                    .chain(358..=424)
                    .chain(490..=548)
                    .map(|i| format!("{i:04}.png")),
            );
        }
        names.sort_by(|a, b| {
            warm_priority(a)
                .cmp(&warm_priority(b))
                .then_with(|| a.cmp(b))
        });
        names.dedup();
        let names = std::sync::Arc::new(names);
        for lane in 0..4 {
            let names = names.clone();
            let tx = tx.clone();
            std::thread::spawn(move || {
                for name in names.iter().skip(lane).step_by(4) {
                    if let Some(img) = load(name) {
                        let fmt = img.format();
                        if let Ok(data) = img.take_data() {
                            let opaque = is_all_opaque(fmt, &data);
                            if tx.send((name.clone(), data, opaque)).is_err() {
                                break;
                            }
                        }
                    }
                }
            });
        }
    }
    fn collect_ready(&mut self) {
        let mut disconnected = false;
        if let Some(rx) = &self.warm {
            loop {
                match rx.try_recv() {
                    Ok((name, data, opaque)) => {
                        if opaque {
                            self.opaque.insert(name.clone());
                        }
                        self.cache.remove(&name);
                        self.pinned.insert(name, data.into_inner());
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if disconnected {
            self.warm_done = true;
            self.warm = None;
        }
    }
    pub fn take_stats(&mut self) -> (u64, u32, u64, u32, bool) {
        self.collect_ready();
        (
            std::mem::take(&mut self.png_us),
            std::mem::take(&mut self.png_count),
            std::mem::take(&mut self.mask_us),
            std::mem::take(&mut self.mask_count),
            self.warm_done,
        )
    }

    pub(super) fn image(&mut self, key: &V) -> Option<ImageSurface> {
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
        let t0 = std::time::Instant::now();
        let loaded = load(name);
        self.png_us += t0.elapsed().as_micros() as u64;
        self.png_count += 1;
        let img = loaded?;
        let fmt = img.format();
        let mut opaque = false;
        let _ = img.with_data(|d| opaque = is_all_opaque(fmt, d));
        if opaque {
            self.opaque.insert(name.to_owned());
        }
        if self.cache.len() >= 256 {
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
        let t0 = std::time::Instant::now();
        let bits = self.mask_inner(name, x, y, w, h, platform);
        self.mask_us += t0.elapsed().as_micros() as u64;
        self.mask_count += 1;
        bits
    }
    fn mask_inner(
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
        if src.format() == Format::Rgb24 || self.opaque.contains(name) {
            let n = if platform { rows.min(6) } else { rows };
            for row in bits.chunks_exact_mut(stride).take(n) {
                row[..cols / 16].fill(u16::MAX);
                if cols % 16 != 0 {
                    row[cols / 16] = u16::MAX << (16 - cols % 16);
                }
            }
            return bits;
        }
        let _ = src.with_data(|data| {
            if !platform {
                for j in 0..rows {
                    let offset = (y + j) * src.stride() as usize + x * 4;
                    let row = &data[offset..offset + 4 * cols];
                    let dst = &mut bits[j * stride..(j + 1) * stride];
                    for (word_idx, chunk) in row.chunks(64).enumerate() {
                        let mut word = 0u16;
                        for (bit, px) in chunk.chunks_exact(4).enumerate() {
                            if px[3] != 0 {
                                word |= 0x8000 >> bit;
                            }
                        }
                        dst[word_idx] = word;
                    }
                }
                return;
            }
            let mut top = vec![usize::MAX; cols];
            for j in 0..rows {
                let offset = (y + j) * src.stride() as usize + x * 4;
                for (i, pixel) in data[offset..offset + 4 * cols].chunks_exact(4).enumerate() {
                    if pixel[3] == 0 {
                        continue;
                    }
                    if top[i] == usize::MAX {
                        top[i] = j + 6;
                    }
                    if j >= top[i] {
                        continue;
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
        // Only skip self-contained repaints that use immutable PNGs.
        let cacheable = ops.len() < 64
            && ops[0][0] == 0
            && (ops[0][1] == "fill" || ops[0][1] == "clearRect")
            && ops[0][2] == 0
            && ops[0][3] == 0
            && ops[0][4] == 1024
            && ops[0][5] == 768
            && (ops[0][1] == "clearRect" || ops[0][7] == 1)
            && ops.iter().all(|a| {
                a[0] == 0
                    && (a[1] == "fill"
                        || a[1] == "clearRect"
                        || (a[1] == "img" && a[2].is_string()))
            });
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
                "settings" => super::menu::label(&c, f(2), f(3) as i32),
                "clock" => draw_loading_clock(&c, f(2)),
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
                    c.source()
                        .set_filter(if x.fract() != 0. || y.fract() != 0. {
                            Filter::Bilinear
                        } else {
                            Filter::Nearest
                        });
                    c.set_operator(match a[12].as_str().unwrap_or("") {
                        "lighter" => Operator::Add,
                        "source-atop" => Operator::Atop,
                        "xor" => Operator::Xor,
                        "multiply" => Operator::Multiply,
                        "screen" => Operator::Screen,
                        _ => Operator::Over,
                    });
                    if a[12] == "menu-ink" {
                        let glyph = c.source();
                        c.set_source_rgba(0.68, 0.03, 0.02, 0.78 + 0.22 * f(11));
                        let _ = c.mask(glyph);
                    } else {
                        let _ = c.paint_with_alpha(f(11).min(1.));
                    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_mask_matches_pixel_scan() {
        let w = 37i32;
        let h = 14i32;
        let s = ImageSurface::create(Format::ARgb32, w, h).unwrap();
        {
            let c = Context::new(&s).unwrap();
            c.set_source_rgba(0.5, 0.2, 0.1, 1.0);
            c.paint().unwrap();
        }
        let mut r = Raster::default();
        r.pinned.insert("opaque.png".into(), s.clone());
        let scan_false = r.mask("opaque.png", 3, 2, 23, 10, false);
        let scan_true = r.mask("opaque.png", 3, 2, 23, 10, true);
        r.opaque.insert("opaque.png".into());
        let fast_false = r.mask("opaque.png", 3, 2, 23, 10, false);
        let fast_true = r.mask("opaque.png", 3, 2, 23, 10, true);
        assert_eq!(scan_false, fast_false);
        assert_eq!(scan_true, fast_true);
    }
}
