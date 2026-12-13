use super::*;
const STEP: i32 = 46;
pub fn hit(x: i32, y: i32) -> bool {
    (420..624).contains(&x) && (456..502).contains(&y)
}
// Keep original hit testing for unlockable entries below the inserted row.
pub fn runtime_pos(x: i32, y: i32) -> (i32, i32) {
    match y {
        456..502 if hit(x, y) => (490, 433),
        456..502 => (x, 700),
        502..650 => (x, y - STEP),
        _ => (x, y),
    }
}
pub fn layout(list: &mut V, hover: bool) -> bool {
    let Some(ops) = list.as_array_mut() else {
        return false;
    };
    let Some(i) = ops.iter().position(|a| {
        a[1] == "img" && a[2] == "M0013.png" && a[3] == 164 && a[4] == 997 && a[8] == 425
    }) else {
        return false;
    };
    let alpha = ops[i][11].as_f64().unwrap_or(1.);
    let mut selected = 0;
    for a in ops.iter_mut() {
        if a[1] != "img" {
            continue;
        }
        let y = a[8].as_i64().unwrap_or(-1);
        let unlock = (a[2] == "M0013.png" && a[3] == 547 && y == 470)
            || (a[2] == "M0003.png" && a[3] == 918 && y == 517);
        let bar = a[9] == 1024 && a[10] == 50;
        if unlock || bar && (y >= 453 || hover && y == 408) {
            a[8] = json!(y + i64::from(STEP));
        }
        if bar {
            selected = match a[8].as_i64() {
                Some(362) => 1,
                Some(408) => 2,
                Some(454) => 3,
                _ => 0,
            };
        }
        if a[2] == "M0003.png" && a[3] == 604 && a[9] == 408 {
            a[11] = json!(a[11].as_f64().unwrap_or(1.).max(0.55));
        }
    }
    ops.push(json!([0, "settings", alpha, selected]));
    true
}
const UI_FONT: &str = if cfg!(target_os = "windows") {
    "Times New Roman"
} else {
    "Liberation Serif"
};
pub fn label(c: &cairo::Context, alpha: f64, _selected: i32) {
    let _ = c.save();
    c.select_font_face(UI_FONT, cairo::FontSlant::Normal, cairo::FontWeight::Normal);
    c.translate(442., 488.);
    c.scale(1.18, 1.0);
    c.set_font_size(24.5);
    c.set_source_rgba(0.55, 0.0, 0.0, alpha.clamp(0., 1.));
    c.move_to(0., 0.);
    let _ = c.show_text("SETTINGS");
    let _ = c.restore();
}
#[test]
fn hover_third() {
    let engine = Engine::open(Some(1));
    let mut found = false;
    for i in 0..265 {
        let events = [json!(["mousemove", 490, 433, 0])];
        let mut v = engine.tick(20., if i == 205 { &events[..] } else { &[] });
        if layout(&mut v[0], true)
            && i > 220
            && v[0]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a[8] == 454 && a[9] == 1024)
        {
            found = true;
        }
        RASTER.with_borrow_mut(|r| {
            r.commands(&v[0]);
            if i == 260 {
                super::tests::capture(r, "third".into());
            }
        });
    }
    assert!(found);
    assert_eq!(runtime_pos(480, 524), (480, 478));
    assert_eq!(runtime_pos(480, 571), (480, 525));
}
