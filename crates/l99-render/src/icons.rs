//! Icons: the flat (single colour) icon masks of the current renderer. The drawing instructions come from `icondata`
//! (recorded from the current code); this file runs them on a 4x supersampled mask and shrinks the result with the
//! Lanczos filter, exactly like `_flat_icon` does.

use crate::fonts::{Fonts, ASCENT_K};
use crate::icondata::{ops, Op};
use crate::raster::{or_into, p_arc, p_ellipse, p_pie, p_poly, p_rect, p_rrect, p_wide_line, reg_pts, Plane};
use crate::resample::resize_plane;

/// Default icons by Btn position (position modulo 16), the order of the current Gaming skin set.
pub const DEFAULT_ICONS: [&str; 16] = [
    "email", "chrome", "teams", "calendar", "word", "excel", "powerpoint", "onedrive", "explorer", "calc", "notepad", "screenshot", "copy",
    "paste", "lock", "settings",
];

const EXTRA_KEYS: [&str; 10] = ["mute", "play", "prev", "next", "camera", "mic", "chat", "share", "apps", "game"];

#[derive(Clone, Debug, PartialEq)]
pub enum IconKind {
    /// a skin icon by name
    Skin(String),
    /// a custom image (`asset:<file>`), the file name without the prefix
    Asset(String),
    /// anything else: the first two characters are drawn as text
    Text(String),
}

fn is_skin_key(k: &str) -> bool {
    DEFAULT_ICONS.contains(&k) || EXTRA_KEYS.contains(&k)
}

/// What a brick's `static_icon` means (the same rules as the current renderer's `icon_key`).
pub fn icon_key(raw_icon: &str, position: i32) -> IconKind {
    let raw = raw_icon.trim();
    if raw.starts_with("asset:") {
        return IconKind::Asset(raw[6..].to_string());
    }
    let lower = raw.to_lowercase();
    let mut k: &str = lower.as_str();
    if let Some(rest) = k.strip_prefix("icon_") {
        k = rest;
    }
    if k == "icon" {
        k = "";
    }
    if is_skin_key(k) {
        return IconKind::Skin(k.to_string());
    }
    if k.is_empty() || k.chars().all(|c| c.is_ascii_digit()) || k.starts_with("big_") || k.starts_with("v_") || k.starts_with("h_") {
        let idx = position.rem_euclid(16) as usize;
        return IconKind::Skin(DEFAULT_ICONS[idx].to_string());
    }
    IconKind::Text(raw.to_string())
}

fn apply(m: &mut Vec<f64>, mm: &Plane, v: u8) {
    for i in 0..m.len() {
        if mm[i] {
            m[i] = v as f64;
        }
    }
}

/// Run drawing instructions on an s x s mask (0..255). Letters are cut in only when a font is given.
pub fn run_ops(list: &[Op], s: usize, fonts: Option<&Fonts>) -> Vec<f64> {
    run_ops_named("", list, s, fonts)
}

/// Like `run_ops`, but knows the icon name: the sun rays of `bright` and `screen` and the spokes of `chrome` are not taken from the
/// recorded (rounded) coordinates but computed with the same formula as the current renderer (see `apply_trig`).
pub fn run_ops_named(name: &str, list: &[Op], s: usize, fonts: Option<&Fonts>) -> Vec<f64> {
    let u = s as f64 / 100.0;
    let mut m = vec![0.0f64; s * s];
    let trig_lines = name == "bright" || name == "screen" || name == "chrome";
    for op in list.iter() {
        match op {
            Op::Poly { pts, v } => {
                let p: Vec<(f64, f64)> = pts.iter().map(|&(x, y)| (x * u, y * u)).collect();
                apply(&mut m, &p_poly(s, s, &p), *v);
            }
            Op::Rect { b, v } => {
                apply(&mut m, &p_rect(s, s, b[0] * u, b[1] * u, b[2] * u, b[3] * u), *v);
            }
            Op::RRect { b, r, v } => {
                let rad = (r * u) as i32;
                apply(&mut m, &p_rrect(s, s, b[0] * u, b[1] * u, b[2] * u, b[3] * u, rad), *v);
            }
            Op::Ell { b, v } => {
                apply(&mut m, &p_ellipse(s, s, b[0] * u, b[1] * u, b[2] * u, b[3] * u), *v);
            }
            Op::Line { pts, w, v } => {
                if trig_lines {
                    continue;
                }
                let wd = (w * u) as i32;
                let p: Vec<(f64, f64)> = pts.iter().map(|&(x, y)| (x * u, y * u)).collect();
                let mut t: Plane = vec![false; s * s];
                let mut i = 0;
                while i + 1 < p.len() {
                    or_into(&mut t, &p_wide_line(s, s, p[i].0, p[i].1, p[i + 1].0, p[i + 1].1, wd));
                    i += 1;
                }
                apply(&mut m, &t, *v);
            }
            Op::Arc { b, s: sa, e, w, v } => {
                let wd = (w * u) as i32;
                apply(&mut m, &p_arc(s, s, b[0] * u, b[1] * u, b[2] * u, b[3] * u, *sa, *e, wd), *v);
            }
            Op::Pie { b, s: sa, e, v } => {
                apply(&mut m, &p_pie(s, s, b[0] * u, b[1] * u, b[2] * u, b[3] * u, *sa, *e), *v);
            }
            Op::Reg { c, r, n, rot, v } => {
                let p = reg_pts(c.0 * u, c.1 * u, r * u, *n, *rot);
                apply(&mut m, &p_poly(s, s, &p), *v);
            }
            Op::Text { ch, x, y, size, v } => {
                if let Some(f) = fonts {
                    let px = size * u;
                    let txt = ch.to_string();
                    let tw = f.width(&txt, px as f32, true) as f64;
                    let start = x * u - tw / 2.0;
                    let baseline = y * u + ASCENT_K as f64 * px;
                    let (mask, x0, y0) = f.run_at(&txt, start as f32, baseline as f32, px as f32, true);
                    for my in 0..mask.h {
                        for mx in 0..mask.w {
                            let cov = mask.a[my * mask.w + mx] as f64;
                            if cov <= 0.0 {
                                continue;
                            }
                            let gx = x0 + mx as i32;
                            let gy = y0 + my as i32;
                            if gx >= 0 && gy >= 0 && (gx as usize) < s && (gy as usize) < s {
                                let i = gy as usize * s + gx as usize;
                                m[i] = m[i] * (1.0 - cov) + (*v as f64) * cov;
                            }
                        }
                    }
                }
            }
        }
    }
    apply_trig(name, &mut m, s, u);
    m
}

/// Lines whose end points come from sin and cos. The current renderer evaluates `c + 24 * u * cos(a)` in floating point and the image
/// library then cuts the number to a whole pixel, so a value like 123.99999999999999 becomes 123 where an exact 124 would not.
/// Rounded coordinates lose that, therefore these lines are computed here with the same operations in the same order.
fn apply_trig(name: &str, m: &mut Vec<f64>, s: usize, u: f64) {
    if name == "bright" || name == "screen" {
        let c = s as f64 / 2.0;
        let wd = (8.0 * u) as i32;
        let mut t: Plane = vec![false; s * s];
        for j in 0..8 {
            let a = (j as f64 * std::f64::consts::PI) / 4.0;
            let x0 = c + 24.0 * u * a.cos();
            let y0 = c + 24.0 * u * a.sin();
            let x1 = c + 36.0 * u * a.cos();
            let y1 = c + 36.0 * u * a.sin();
            or_into(&mut t, &p_wide_line(s, s, x0, y0, x1, y1, wd));
        }
        apply(m, &t, 255);
    }
    if name == "chrome" {
        let wd = (6.0 * u) as i32;
        let mut t: Plane = vec![false; s * s];
        for deg in [90.0f64, 210.0, 330.0].iter() {
            let r = *deg * (std::f64::consts::PI / 180.0);
            let x0 = 50.0 * u + 20.0 * u * r.cos();
            let y0 = 50.0 * u - 20.0 * u * r.sin();
            let r2 = r + 0.9;
            let x1 = 50.0 * u + 40.0 * u * r2.cos();
            let y1 = 50.0 * u - 40.0 * u * r2.sin();
            or_into(&mut t, &p_wide_line(s, s, x0, y0, x1, y1, wd));
        }
        apply(m, &t, 0);
    }
}

/// Alpha (0..255, size x size) of the flat icon `name`; None if the name has no drawing instructions.
pub fn flat_icon_alpha(name: &str, size: usize, fonts: Option<&Fonts>) -> Option<Vec<f64>> {
    let list = ops(name)?;
    let s = size * 4;
    let m = run_ops_named(name, list, s, fonts);
    Some(resize_plane(&m, s, s, size, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_keys_follow_the_current_rules() {
        assert_eq!(icon_key("icon_05", 3), IconKind::Skin("calendar".to_string()));
        assert_eq!(icon_key("", 14), IconKind::Skin("lock".to_string()));
        assert_eq!(icon_key("icon_chrome", 0), IconKind::Skin("chrome".to_string()));
        assert_eq!(icon_key("play", 0), IconKind::Skin("play".to_string()));
        assert_eq!(icon_key("asset:abc.png", 0), IconKind::Asset("abc.png".to_string()));
        assert_eq!(icon_key("Zx", 0), IconKind::Text("Zx".to_string()));
        assert_eq!(icon_key("big_2x2", 33), IconKind::Skin("chrome".to_string()));
    }

    #[test]
    fn every_listed_icon_has_ink() {
        for name in crate::icondata::NAMES.iter() {
            let a = flat_icon_alpha(name, 50, None).expect("icon exists");
            let ink: f64 = a.iter().sum();
            assert!(ink > 255.0 * 100.0, "icon {} is nearly empty", name);
        }
    }

    #[test]
    fn default_icons_all_exist() {
        for name in DEFAULT_ICONS.iter() {
            assert!(ops(name).is_some(), "missing icon {}", name);
        }
    }

    #[test]
    fn flat_icons_have_the_shape_of_the_current_renderer() {
        // (name, total alpha, every second row sum, every second column sum) of the current renderer's 62 px flat icons, without letters
        let golden: [(&str, i64, [i64; 31], [i64; 31]); 31] = [
        ("email", 320548, [0, 0, 0, 0, 0, 0, 0, 0, 11300, 11922, 10715, 9501, 9467, 9469, 9476, 9467, 9462, 9543, 10789, 12014, 12104, 12108, 12120, 804, 48, 0, 0, 0, 0, 0, 0], [0, 0, 0, 0, 7650, 6634, 6646, 6645, 6646, 6645, 6660, 6645, 6646, 6645, 6646, 6644, 6646, 6646, 6641, 6650, 6644, 6647, 6658, 6645, 6646, 6654, 7294, 5694, 60, 0, 0]),
        ("chrome", 284811, [0, 0, 0, 30, 844, 4662, 6482, 7463, 4885, 6446, 6715, 5856, 6713, 7215, 7630, 7827, 7817, 7836, 7436, 5695, 5518, 6433, 8159, 7329, 6179, 4713, 2471, 12, 0, 0, 0], [0, 0, 0, 30, 860, 4668, 6486, 7306, 7879, 7938, 4719, 3232, 4117, 6179, 8036, 8473, 8862, 8598, 7936, 6258, 6297, 6893, 7787, 6968, 5817, 4332, 2791, 8, 0, 0, 0]),
        ("teams", 250135, [0, 0, 0, 19, 526, 2716, 4372, 6636, 7471, 7676, 7246, 6102, 3649, 220, 3765, 8306, 10731, 11556, 12135, 12494, 12678, 7431, 0, 0, 0, 0, 0, 0, 0, 0, 0], [0, 0, 10, 958, 2158, 2839, 3250, 5514, 7000, 7773, 8183, 8220, 7892, 7204, 5968, 3351, 2929, 3388, 5728, 6356, 6860, 6918, 6538, 5699, 3540, 2756, 2292, 1575, 39, 2, 0]),
        ("calendar", 389168, [0, 0, 0, 2502, 2662, 2787, 6210, 10800, 11390, 11412, 11338, 4332, 2602, 11414, 11092, 6410, 6438, 6358, 11414, 11374, 7710, 6498, 6498, 7710, 11378, 11211, 10387, 6, 0, 0, 0], [0, 0, 0, 102, 2206, 9790, 9861, 9709, 8087, 8142, 8093, 7447, 9779, 9757, 6449, 6449, 6468, 8901, 9705, 9533, 8106, 8090, 7682, 9768, 9755, 10266, 9426, 6, 0, 0, 0]),
        ("word", 445589, [0, 0, 1, 6046, 6950, 7485, 7995, 8505, 9021, 9244, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9254, 613, 37, 0], [0, 0, 0, 0, 0, 0, 0, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12748, 12687, 12202, 11692, 11182, 10672, 10164, 3, 0, 0, 0, 0, 0]),
        ("excel", 445589, [0, 0, 1, 6046, 6950, 7485, 7995, 8505, 9021, 9244, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9254, 613, 37, 0], [0, 0, 0, 0, 0, 0, 0, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12748, 12687, 12202, 11692, 11182, 10672, 10164, 3, 0, 0, 0, 0, 0]),
        ("powerpoint", 445589, [0, 0, 1, 6046, 6950, 7485, 7995, 8505, 9021, 9244, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9242, 9254, 613, 37, 0], [0, 0, 0, 0, 0, 0, 0, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12748, 12687, 12202, 11692, 11182, 10672, 10164, 3, 0, 0, 0, 0, 0]),
        ("onedrive", 302680, [0, 0, 0, 0, 0, 0, 15, 282, 3309, 4668, 5504, 6124, 6683, 8495, 10654, 11694, 12290, 12642, 12753, 12653, 12360, 11820, 10931, 9198, 12, 0, 0, 0, 0, 0, 0], [0, 0, 14, 1473, 3334, 4204, 4746, 5041, 5104, 6362, 7114, 7602, 7933, 8129, 8265, 8291, 8246, 8110, 7896, 7558, 7049, 6201, 5747, 5650, 5378, 4880, 4144, 2800, 70, 4, 0]),
        ("explorer", 365365, [0, 0, 0, 0, 0, 0, 57, 1235, 5146, 5608, 6432, 12679, 9500, 0, 12788, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12750, 12780, 0, 0, 0, 0, 0, 0], [0, 0, 0, 7721, 8187, 8216, 8216, 8216, 8216, 8216, 8216, 8216, 8208, 7705, 7066, 6625, 6624, 6624, 6624, 6624, 6624, 6624, 6624, 6624, 6624, 6624, 6624, 6624, 446, 27, 0]),
        ("calc", 267334, [0, 0, 65, 5429, 8326, 8437, 2478, 2490, 2490, 2490, 2590, 5690, 8764, 8864, 3889, 3951, 3874, 8864, 3896, 3951, 3991, 7518, 6342, 4028, 3971, 4268, 8765, 8139, 455, 28, 0], [0, 0, 0, 0, 0, 0, 8, 11463, 12302, 8723, 4929, 4854, 5079, 9752, 4838, 4838, 4838, 9752, 4838, 4838, 4866, 8478, 12590, 11995, 5526, 175, 0, 0, 0, 0, 0]),
        ("notepad", 364789, [0, 0, 1, 6046, 6950, 7485, 7995, 8505, 9021, 9244, 9194, 4730, 3166, 9242, 9218, 8841, 3179, 7696, 9170, 9242, 3164, 3585, 9242, 9194, 4730, 3166, 9242, 9254, 613, 37, 0], [0, 0, 0, 0, 0, 0, 0, 12750, 12750, 12750, 9353, 9353, 9353, 9353, 9353, 9353, 9353, 9353, 9351, 9290, 8805, 8295, 11182, 10672, 10164, 3, 0, 0, 0, 0, 0]),
        ("screenshot", 264268, [0, 0, 0, 0, 9104, 9048, 9028, 8716, 3938, 3948, 3968, 4870, 6618, 3444, 2414, 2174, 2254, 2704, 3680, 6218, 3954, 3948, 3968, 4280, 9058, 9048, 8942, 6738, 72, 0, 0], [0, 0, 0, 0, 9048, 9048, 9030, 8716, 3948, 3948, 3968, 4888, 6646, 3442, 2424, 2168, 2244, 2704, 3674, 6202, 3956, 3948, 3966, 4280, 9048, 9048, 8952, 6768, 70, 0, 0]),
        ("copy", 293224, [0, 0, 63, 5360, 8053, 8288, 8288, 8288, 8288, 8276, 11022, 11384, 5304, 5035, 5039, 5039, 5039, 5039, 5038, 5009, 4649, 1905, 1916, 1916, 1918, 2024, 6890, 7910, 446, 28, 0], [0, 0, 0, 93, 2028, 8752, 5953, 2046, 1916, 1926, 2087, 5166, 5354, 5355, 5355, 5355, 5355, 5355, 5628, 12641, 12293, 8928, 8925, 8925, 8924, 8896, 8318, 5, 0, 0, 0]),
        ("paste", 419425, [0, 16, 259, 4905, 5170, 5143, 9652, 10130, 10134, 10134, 10134, 10134, 10134, 10034, 6960, 3934, 8508, 10034, 9712, 3750, 4182, 10134, 10134, 3740, 3738, 10134, 10132, 10080, 9355, 6, 0], [0, 0, 0, 0, 0, 4, 11249, 11722, 11682, 10207, 8815, 10196, 10326, 10327, 10327, 10327, 10327, 10327, 10326, 10321, 10022, 8734, 11730, 11729, 11584, 10067, 9, 0, 0, 0, 0]),
        ("lock", 278525, [0, 0, 0, 8, 2618, 4096, 4808, 3380, 3016, 2858, 2750, 2036, 2040, 2005, 7999, 8720, 8853, 8524, 7214, 6948, 7292, 7856, 7842, 7858, 8356, 8843, 8351, 5429, 65, 0, 0], [0, 0, 0, 0, 0, 0, 8, 5788, 6794, 8159, 10435, 10372, 9280, 8631, 6965, 4842, 5074, 7944, 8836, 9767, 10854, 9955, 6985, 6402, 2678, 86, 0, 0, 0, 0, 0]),
        ("settings", 324392, [0, 0, 4, 278, 1275, 2235, 3024, 8996, 9042, 9048, 9044, 8686, 7118, 7384, 7828, 8638, 8298, 7538, 7244, 8246, 9048, 9048, 9048, 8986, 6768, 2815, 1743, 771, 4, 0, 0], [0, 0, 5, 280, 1272, 2239, 3034, 8954, 9042, 9048, 9044, 8676, 7098, 7392, 7822, 8636, 8294, 7558, 7254, 8264, 9030, 9048, 9048, 8986, 6824, 2797, 1735, 771, 10, 0, 0]),
        ("mute", 162548, [0, 0, 0, 0, 0, 0, 1, 326, 862, 1446, 2062, 4574, 7372, 9287, 8555, 7717, 8160, 8954, 9348, 5896, 3233, 1699, 1130, 596, 53, 3, 0, 0, 0, 0, 0], [0, 0, 0, 0, 12, 214, 3192, 3192, 3192, 3192, 3192, 3828, 4794, 5684, 6668, 7576, 8512, 0, 8, 1036, 3088, 4518, 3570, 2470, 3528, 4512, 3320, 1290, 10, 0, 0]),
        ("play", 159742, [0, 0, 0, 0, 0, 4, 611, 1403, 2196, 2968, 3759, 4558, 5354, 6149, 6925, 7735, 7417, 6616, 5809, 5010, 4208, 3415, 2616, 1818, 1023, 246, 3, 0, 0, 0, 0], [0, 0, 0, 0, 0, 0, 0, 0, 158, 5100, 9402, 8908, 8280, 7588, 6943, 6304, 5648, 4974, 4335, 3682, 3008, 2368, 1726, 1068, 421, 3, 0, 0, 0, 0, 0]),
        ("prev", 226014, [0, 0, 0, 0, 0, 0, 5, 2057, 3138, 4265, 5412, 6572, 7752, 8881, 10001, 11025, 10679, 9560, 8404, 7260, 6062, 4872, 3706, 2545, 793, 26, 0, 0, 0, 0, 0], [0, 0, 0, 0, 8926, 8799, 4622, 1148, 1901, 2805, 3714, 4590, 5480, 6399, 7327, 8170, 2800, 1636, 2445, 3359, 4271, 5170, 6046, 6936, 7822, 8158, 0, 0, 0, 0, 0]),
        ("next", 227025, [0, 0, 0, 0, 0, 0, 5, 2056, 3151, 4293, 5448, 6605, 7767, 8920, 10056, 11027, 10724, 9618, 8440, 7280, 6096, 4916, 3734, 2548, 793, 26, 0, 0, 0, 0, 0], [0, 0, 0, 0, 36, 618, 8344, 7434, 6536, 5667, 4778, 3869, 2970, 2118, 1214, 8626, 7729, 6836, 5919, 5030, 4171, 3270, 2353, 1439, 511, 8926, 8826, 6678, 70, 0, 0]),
        ("camera", 250831, [0, 0, 0, 0, 0, 0, 0, 0, 114, 3547, 8879, 10331, 11041, 9749, 9185, 8823, 8804, 9121, 9724, 10883, 10459, 9227, 6845, 12, 0, 0, 0, 0, 0, 0, 0], [0, 0, 0, 7, 5732, 6560, 6755, 6758, 6751, 4785, 3798, 3377, 3250, 3444, 3998, 5231, 6749, 6758, 6756, 6487, 5533, 2655, 3288, 3888, 4473, 5080, 5660, 6246, 459, 27, 0]),
        ("mic", 167361, [0, 0, 0, 7, 1954, 3126, 3688, 3893, 3887, 3887, 3887, 3887, 3887, 3887, 3885, 3820, 4977, 4689, 2610, 2669, 3422, 5052, 3440, 1071, 1085, 1138, 2775, 4351, 3318, 36, 0], [0, 0, 0, 0, 0, 0, 0, 9, 841, 1907, 2040, 2235, 7695, 8798, 9383, 11159, 11146, 9140, 8474, 5892, 1611, 2240, 1514, 35, 2, 0, 0, 0, 0, 0, 0]),
        ("chat", 342010, [0, 0, 0, 0, 0, 6, 10321, 11371, 11893, 12053, 12027, 11693, 7725, 7137, 9061, 12031, 12047, 12050, 11798, 11180, 9853, 2574, 2092, 1658, 1223, 729, 276, 2, 0, 0, 0], [0, 0, 0, 8, 5712, 6877, 7448, 7731, 9425, 8423, 7867, 8203, 8494, 8050, 6646, 6011, 6240, 7524, 7644, 7618, 6298, 5990, 6482, 7643, 7623, 7266, 6500, 3767, 49, 0, 0]),
        ("share", 175320, [0, 0, 13, 1259, 2793, 3531, 3863, 3886, 3917, 4374, 3559, 1980, 3840, 4345, 3848, 3899, 3788, 4075, 4404, 2482, 2227, 4381, 4221, 3771, 3899, 3726, 3251, 2262, 43, 3, 0], [0, 0, 0, 0, 10, 1604, 2870, 3542, 3814, 3792, 3484, 2950, 3366, 2536, 2511, 2511, 2516, 2518, 2624, 5513, 6476, 7448, 7780, 7512, 6680, 4854, 436, 22, 0, 0, 0]),
        ("apps", 347010, [0, 0, 0, 0, 15, 7136, 9333, 9559, 9563, 9563, 9563, 9563, 9563, 9175, 5495, 72, 7, 8338, 9514, 9559, 9563, 9563, 9563, 9563, 9573, 8933, 1761, 84, 0, 0, 0], [0, 0, 0, 0, 18, 7165, 9316, 9560, 9563, 9563, 9563, 9563, 9560, 9156, 5531, 71, 11, 8347, 9496, 9560, 9563, 9563, 9563, 9563, 9559, 8921, 1782, 82, 0, 0, 0]),
        ("game", 259225, [0, 0, 0, 0, 0, 0, 0, 0, 0, 12, 8479, 10292, 11312, 11274, 10014, 9510, 8888, 9952, 11291, 11918, 11203, 10090, 7593, 18, 0, 0, 0, 0, 0, 0, 0], [0, 0, 26, 1226, 3693, 4841, 5607, 5045, 4533, 3928, 4658, 5404, 6441, 6441, 6441, 6441, 6441, 6441, 6432, 5937, 5108, 5423, 5389, 5039, 5663, 5345, 4466, 3122, 75, 4, 0]),
        ("screen", 144400, [0, 0, 0, 19, 610, 1195, 1218, 2234, 3291, 3187, 1548, 2126, 3484, 4316, 5664, 8778, 8792, 4484, 3912, 2922, 1088, 2594, 3184, 3267, 1356, 1222, 1235, 0, 0, 0, 0], [0, 0, 0, 19, 626, 1203, 1224, 2237, 3296, 3179, 1552, 2142, 3486, 4327, 6189, 8768, 8742, 4472, 3898, 2924, 1108, 2588, 3156, 3252, 1376, 1222, 1214, 0, 0, 0, 0]),
        ("bright", 144400, [0, 0, 0, 19, 610, 1195, 1218, 2234, 3291, 3187, 1548, 2126, 3484, 4316, 5664, 8778, 8792, 4484, 3912, 2922, 1088, 2594, 3184, 3267, 1356, 1222, 1235, 0, 0, 0, 0], [0, 0, 0, 19, 626, 1203, 1224, 2237, 3296, 3179, 1552, 2142, 3486, 4327, 6189, 8768, 8742, 4472, 3898, 2924, 1108, 2588, 3156, 3252, 1376, 1222, 1214, 0, 0, 0, 0]),
        ("volume down", 161958, [0, 0, 0, 0, 0, 0, 3597, 3926, 862, 1511, 2921, 3932, 5153, 7864, 8012, 7906, 7957, 8134, 7549, 4088, 3617, 2193, 1132, 596, 53, 3, 0, 0, 0, 0, 0], [0, 0, 0, 0, 12, 214, 3192, 3192, 3192, 3192, 3192, 3828, 4794, 5684, 6668, 7576, 8512, 0, 0, 10, 560, 4258, 3506, 2946, 4881, 5760, 3850, 1034, 70, 4, 0]),
        ("volume up", 172040, [0, 0, 0, 956, 1018, 992, 3597, 3926, 1858, 2456, 3279, 3921, 5153, 7864, 8012, 7906, 7957, 8134, 7549, 4088, 3617, 2193, 1132, 596, 53, 3, 0, 0, 0, 0, 0], [0, 0, 0, 0, 12, 214, 3192, 3192, 3192, 3192, 3192, 3828, 4794, 5684, 6668, 7576, 8512, 0, 0, 10, 560, 4258, 3513, 3072, 7271, 8419, 3849, 1034, 70, 4, 0]),
        ("cloud", 302680, [0, 0, 0, 0, 0, 0, 15, 282, 3309, 4668, 5504, 6124, 6683, 8495, 10654, 11694, 12290, 12642, 12753, 12653, 12360, 11820, 10931, 9198, 12, 0, 0, 0, 0, 0, 0], [0, 0, 14, 1473, 3334, 4204, 4746, 5041, 5104, 6362, 7114, 7602, 7933, 8129, 8265, 8291, 8246, 8110, 7896, 7558, 7049, 6201, 5747, 5650, 5378, 4880, 4144, 2800, 70, 4, 0]),
        ];
        for (name, total, rows, cols) in golden.iter() {
            let a = flat_icon_alpha(name, 62, None).expect("icon exists");
            let got_total: f64 = a.iter().sum();
            assert!((got_total - *total as f64).abs() <= *total as f64 * 0.012 + 300.0, "{}: total {} expected {}", name, got_total, total);
            for i in 0..31 {
                let mut rs = 0.0;
                let mut cs = 0.0;
                for k in 0..62 {
                    rs += a[(i * 2) * 62 + k];
                    cs += a[k * 62 + i * 2];
                }
                assert!((rs - rows[i] as f64).abs() <= 400.0, "{}: row {} sum {} expected {}", name, i * 2, rs, rows[i]);
                assert!((cs - cols[i] as f64).abs() <= 400.0, "{}: column {} sum {} expected {}", name, i * 2, cs, cols[i]);
            }
        }
    }
}
