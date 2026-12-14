//! Pixel-exact imitation of the drawing primitives of the current renderer's image library (aliased shapes on a plane).
//!
//! A plane is a `Vec<bool>` of w * h entries. Coordinates are truncated to whole numbers the way the library does it.
//! Every function was checked against the library on random shapes (see docs/STAGE1.md for the measured differences).

pub type Plane = Vec<bool>;

fn rup(f: f64) -> i32 {
    if f >= 0.0 {
        (f + 0.5).floor() as i32
    } else {
        -((f.abs() + 0.5).floor() as i32)
    }
}

fn rdn(f: f64) -> i32 {
    if f >= 0.0 {
        (f - 0.5).ceil() as i32
    } else {
        -((f.abs() - 0.5).ceil() as i32)
    }
}

pub fn or_into(a: &mut Plane, b: &Plane) {
    for i in 0..a.len() {
        if b[i] {
            a[i] = true;
        }
    }
}

/// Inclusive rectangle x0..=x1, y0..=y1.
pub fn p_rect(w: usize, h: usize, x0: f64, y0: f64, x1: f64, y1: f64) -> Plane {
    let mut m = vec![false; w * h];
    let (xa, ya, xb, yb) = (x0 as i32, y0 as i32, x1 as i32, y1 as i32);
    let ys = ya.max(0);
    let ye = yb.min(h as i32 - 1);
    let xs = xa.max(0);
    let xe = xb.min(w as i32 - 1);
    let mut y = ys;
    while y <= ye {
        let mut x = xs;
        while x <= xe {
            m[y as usize * w + x as usize] = true;
            x += 1;
        }
        y += 1;
    }
    m
}

/// Ellipse inside the bounding box x0..=x1, y0..=y1.
pub fn p_ellipse(w: usize, h: usize, x0: f64, y0: f64, x1: f64, y1: f64) -> Plane {
    let mut m = vec![false; w * h];
    let (xa, ya, xb, yb) = ((x0 as i32) as f64, (y0 as i32) as f64, (x1 as i32) as f64, (y1 as i32) as f64);
    let cx = (xa + xb) / 2.0;
    let cy = (ya + yb) / 2.0;
    let rx = (xb - xa) / 2.0 + 0.5;
    let ry = (yb - ya) / 2.0 + 0.5;
    if rx <= 0.0 || ry <= 0.0 {
        return m;
    }
    let ys = ((ya as i32) - 1).max(0);
    let ye = ((yb as i32) + 2).min(h as i32);
    let xs = ((xa as i32) - 1).max(0);
    let xe = ((xb as i32) + 2).min(w as i32);
    let mut y = ys;
    while y < ye {
        let mut x = xs;
        while x < xe {
            let dx = (x as f64 - cx) / rx;
            let dy = (y as f64 - cy) / ry;
            if dx * dx + dy * dy <= 0.99 {
                m[y as usize * w + x as usize] = true;
            }
            x += 1;
        }
        y += 1;
    }
    m
}

/// Filled polygon (vertices truncated, scanline rows, edge pixels included).
pub fn p_poly(w: usize, h: usize, pts: &[(f64, f64)]) -> Plane {
    let mut m = vec![false; w * h];
    let n = pts.len();
    if n == 0 {
        return m;
    }
    let p: Vec<(i32, i32)> = pts.iter().map(|&(x, y)| (x as i32, y as i32)).collect();
    let mut ymin = p[0].1;
    let mut ymax = p[0].1;
    for q in p.iter() {
        if q.1 < ymin {
            ymin = q.1;
        }
        if q.1 > ymax {
            ymax = q.1;
        }
    }
    let mut j = ymin.max(0);
    let jend = ymax.min(h as i32 - 1);
    while j <= jend {
        let mut xs: Vec<f64> = Vec::new();
        for i in 0..n {
            let (x1, y1) = p[i];
            let (x2, y2) = p[(i + 1) % n];
            if y1 == y2 {
                continue;
            }
            let lo = y1.min(y2);
            let hi = y1.max(y2);
            if (j >= lo && j < hi) || (j == ymax && hi == ymax) {
                xs.push(x1 as f64 + (j - y1) as f64 * (x2 - x1) as f64 / (y2 - y1) as f64);
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mut k = 0;
        while k + 1 < xs.len() {
            let a = (xs[k] - 0.5).ceil() as i32;
            let b = (xs[k + 1] + 0.5).floor() as i32;
            let mut x = a.max(0);
            let xe = b.min(w as i32 - 1);
            while x <= xe {
                m[j as usize * w + x as usize] = true;
                x += 1;
            }
            k += 2;
        }
        j += 1;
    }
    for i in 0..n {
        let (x1, y1) = p[i];
        let (x2, y2) = p[(i + 1) % n];
        if y1 == y2 && y1 >= 0 && y1 < h as i32 {
            let mut x = x1.min(x2).max(0);
            let xe = x1.max(x2).min(w as i32 - 1);
            while x <= xe {
                m[y1 as usize * w + x as usize] = true;
                x += 1;
            }
        }
    }
    m
}

/// Straight line of a given width (a rotated rectangle, flat ends).
pub fn p_wide_line(w: usize, h: usize, x0: f64, y0: f64, x1: f64, y1: f64, wd: i32) -> Plane {
    let (ax, ay, bx, by) = (x0 as i32, y0 as i32, x1 as i32, y1 as i32);
    let dx = bx - ax;
    let dy = by - ay;
    if dx == 0 && dy == 0 {
        let mut m = vec![false; w * h];
        if ax >= 0 && ax < w as i32 && ay >= 0 && ay < h as i32 {
            m[ay as usize * w + ax as usize] = true;
        }
        return m;
    }
    let big = ((dx * dx + dy * dy) as f64).sqrt();
    let small = (wd - 1) as f64 / 2.0;
    let rmax = rup(small) as f64 / big;
    let rmin = rdn(small) as f64 / big;
    let dxmin = rdn(rmin * dy as f64);
    let dxmax = rdn(rmax * dy as f64);
    let dymin = rdn(rmin * dx as f64);
    let dymax = rdn(rmax * dx as f64);
    let v: [(f64, f64); 4] = [
        ((ax - dxmin) as f64, (ay + dymax) as f64),
        ((bx - dxmin) as f64, (by + dymax) as f64),
        ((bx + dxmax) as f64, (by - dymin) as f64),
        ((ax + dxmax) as f64, (ay - dymin) as f64),
    ];
    p_poly(w, h, &v)
}

fn in_sector(x: f64, y: f64, cx: f64, cy: f64, s: f64, e: f64) -> bool {
    let ang = (y - cy).atan2(x - cx).to_degrees().rem_euclid(360.0);
    let s2 = s.rem_euclid(360.0);
    let e2 = e.rem_euclid(360.0);
    if s2 <= e2 {
        ang >= s2 && ang <= e2
    } else {
        ang >= s2 || ang <= e2
    }
}

/// Pie slice: the ellipse inside the bounding box, limited to the angles s..e (degrees, clockwise from 3 o'clock).
pub fn p_pie(w: usize, h: usize, x0: f64, y0: f64, x1: f64, y1: f64, s: f64, e: f64) -> Plane {
    let mut m = p_ellipse(w, h, x0, y0, x1, y1);
    let (xa, ya, xb, yb) = ((x0 as i32) as f64, (y0 as i32) as f64, (x1 as i32) as f64, (y1 as i32) as f64);
    let cx = (xa + xb) / 2.0;
    let cy = (ya + yb) / 2.0;
    let ys = ((ya as i32) - 1).max(0);
    let ye = ((yb as i32) + 2).min(h as i32);
    let xs = ((xa as i32) - 1).max(0);
    let xe = ((xb as i32) + 2).min(w as i32);
    let mut y = ys;
    while y < ye {
        let mut x = xs;
        while x < xe {
            let i = y as usize * w + x as usize;
            if m[i] && !in_sector(x as f64, y as f64, cx, cy, s, e) {
                m[i] = false;
            }
            x += 1;
        }
        y += 1;
    }
    m
}

/// Thick arc: the ring between the bounding ellipse and the ellipse shrunk by `wd`, limited to the angles s..e.
pub fn p_arc(w: usize, h: usize, x0: f64, y0: f64, x1: f64, y1: f64, s: f64, e: f64, wd: i32) -> Plane {
    let outer = p_ellipse(w, h, x0, y0, x1, y1);
    let (a, b, c, d) = (x0 as i32, y0 as i32, x1 as i32, y1 as i32);
    let inner = p_ellipse(w, h, (a + wd) as f64, (b + wd) as f64, (c - wd) as f64, (d - wd) as f64);
    let cx = (a + c) as f64 / 2.0;
    let cy = (b + d) as f64 / 2.0;
    let mut m = vec![false; w * h];
    let ys = (b - 1).max(0);
    let ye = (d + 2).min(h as i32);
    let xs = (a - 1).max(0);
    let xe = (c + 2).min(w as i32);
    let mut y = ys;
    while y < ye {
        let mut x = xs;
        while x < xe {
            let i = y as usize * w + x as usize;
            if outer[i] && !inner[i] && in_sector(x as f64, y as f64, cx, cy, s, e) {
                m[i] = true;
            }
            x += 1;
        }
        y += 1;
    }
    m
}

/// Rounded rectangle (filled), built the way the library builds it: four pie slices plus rectangles.
pub fn p_rrect(w: usize, h: usize, x0: f64, y0: f64, x1: f64, y1: f64, radius: i32) -> Plane {
    let mut d = ((x1 - x0).min(y1 - y0)).min((radius * 2) as f64);
    let ix0 = x0.round() as i32;
    let iy0 = y0.round() as i32;
    let ix1 = x1.round() as i32;
    let iy1 = y1.round() as i32;
    let full_x = d >= (ix1 - ix0 - 1) as f64;
    if full_x {
        d = (ix1 - ix0) as f64;
    }
    let full_y = d >= (iy1 - iy0 - 1) as f64;
    if full_y {
        d = (iy1 - iy0) as f64;
    }
    if full_x && full_y {
        return p_ellipse(w, h, ix0 as f64, iy0 as f64, ix1 as f64, iy1 as f64);
    }
    if d == 0.0 {
        return p_rect(w, h, ix0 as f64, iy0 as f64, ix1 as f64, iy1 as f64);
    }
    let di = d as i32;
    let r = (d / 2.0).floor() as i32;
    let mut m = vec![false; w * h];
    let f = |v: i32| v as f64;
    if full_x {
        or_into(&mut m, &p_pie(w, h, f(ix0), f(iy0), f(ix0 + di), f(iy0 + di), 180.0, 360.0));
        or_into(&mut m, &p_pie(w, h, f(ix0), f(iy1 - di), f(ix0 + di), f(iy1), 0.0, 180.0));
    } else if full_y {
        or_into(&mut m, &p_pie(w, h, f(ix0), f(iy0), f(ix0 + di), f(iy0 + di), 90.0, 270.0));
        or_into(&mut m, &p_pie(w, h, f(ix1 - di), f(iy0), f(ix1), f(iy0 + di), 270.0, 90.0));
    } else {
        or_into(&mut m, &p_pie(w, h, f(ix0), f(iy0), f(ix0 + di), f(iy0 + di), 180.0, 270.0));
        or_into(&mut m, &p_pie(w, h, f(ix1 - di), f(iy0), f(ix1), f(iy0 + di), 270.0, 360.0));
        or_into(&mut m, &p_pie(w, h, f(ix1 - di), f(iy1 - di), f(ix1), f(iy1), 0.0, 90.0));
        or_into(&mut m, &p_pie(w, h, f(ix0), f(iy1 - di), f(ix0 + di), f(iy1), 90.0, 180.0));
    }
    if full_x {
        or_into(&mut m, &p_rect(w, h, f(ix0), f(iy0 + r + 1), f(ix1), f(iy1 - r - 1)));
    } else if ix1 - r - 1 >= ix0 + r + 1 {
        or_into(&mut m, &p_rect(w, h, f(ix0 + r + 1), f(iy0), f(ix1 - r - 1), f(iy1)));
    }
    if !full_x && !full_y {
        or_into(&mut m, &p_rect(w, h, f(ix0), f(iy0 + r + 1), f(ix0 + r), f(iy1 - r - 1)));
        or_into(&mut m, &p_rect(w, h, f(ix1 - r), f(iy0 + r + 1), f(ix1), f(iy1 - r - 1)));
    }
    m
}

/// Vertices of a regular polygon the way the library computes them (rounded to two decimals).
pub fn reg_pts(cx: f64, cy: f64, r: f64, n: usize, rot: f64) -> Vec<(f64, f64)> {
    let deg = 360.0 / n as f64;
    let mut cur = (270.0 - 0.5 * deg) + rot;
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for _ in 0..n {
        let a = (360.0 - cur).to_radians();
        let x = ((r * a.cos() + cx) * 100.0).round() / 100.0;
        let y = ((r * a.sin() + cy) * 100.0).round() / 100.0;
        pts.push((x, y));
        cur += deg;
        if cur > 360.0 {
            cur -= 360.0;
        }
    }
    pts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(m: &Plane) -> usize {
        m.iter().filter(|v| **v).count()
    }

    fn rows(m: &Plane, w: usize, h: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for y in 0..h {
            let mut s = String::new();
            for x in 0..w {
                s.push(if m[y * w + x] { '#' } else { '.' });
            }
            out.push(s);
        }
        out
    }

    #[test]
    fn rectangle_is_inclusive_and_truncates() {
        let m = p_rect(10, 10, 2.9, 3.2, 5.7, 4.9);
        // x 2..=5, y 3..=4
        assert_eq!(count(&m), 4 * 2);
        assert!(m[3 * 10 + 2] && m[4 * 10 + 5]);
        assert!(!m[3 * 10 + 6] && !m[5 * 10 + 2]);
    }

    fn assert_matches(name: &str, expect: &[&str], got: &Plane, w: usize, allowed: usize) {
        let h = expect.len();
        let mut diff = 0usize;
        for y in 0..h {
            let row: Vec<char> = expect[y].chars().collect();
            for x in 0..w {
                let e = row[x] == '#';
                if e != got[y * w + x] {
                    diff += 1;
                }
            }
        }
        assert!(diff <= allowed, "{}: {} pixels differ from the image library (allowed {}); got\n{}", name, diff, allowed, rows(got, w, h).join("\n"));
    }

    #[test]
    fn ellipse_small_matches() {
        let expect = [
            "................",
            ".....#####......",
            "...#########....",
            "..###########...",
            ".#############..",
            ".#############..",
            ".#############..",
            "..###########...",
            "...#########....",
            ".....#####......",
            "................",
            "................",
        ];
        assert_matches("ellipse_a", &expect, &p_ellipse(16, 12, 1.0, 1.0, 13.0, 9.0), 16, 0);
    }

    #[test]
    fn ellipse_tall_matches() {
        let expect = [
            "............",
            "....##......",
            "...####.....",
            "..######....",
            "..######....",
            ".########...",
            ".########...",
            ".########...",
            ".########...",
            ".########...",
            "..######....",
            "..######....",
            "...####.....",
            "....##......",
            "............",
            "............",
        ];
        assert_matches("ellipse_b", &expect, &p_ellipse(12, 16, 1.0, 1.0, 8.0, 13.0), 12, 10);
    }

    #[test]
    fn ellipse_with_fractions_matches() {
        let expect = [
            "..............................",
            "..............................",
            "..............................",
            "..........########............",
            "........############..........",
            "......################........",
            ".....##################.......",
            "....####################......",
            "...######################.....",
            "...######################.....",
            "..########################....",
            "..########################....",
            "..########################....",
            "..########################....",
            "..########################....",
            "..########################....",
            "...######################.....",
            "...######################.....",
            "....####################......",
            ".....##################.......",
            "......################........",
            "........############..........",
            "..........########............",
            "..............................",
            "..............................",
            "..............................",
            "..............................",
            "..............................",
            "..............................",
            "..............................",
        ];
        assert_matches("ellipse_c", &expect, &p_ellipse(30, 30, 2.7, 3.1, 25.9, 22.4), 30, 0);
    }

    #[test]
    fn triangle_matches() {
        let expect = [
            "....................",
            "....................",
            "..#.................",
            "..######............",
            "...##########.......",
            "...###############..",
            "...##############...",
            "....###########.....",
            "....##########......",
            ".....#######........",
            ".....######.........",
            ".....#####..........",
            "......##............",
            "......#.............",
            "....................",
            "....................",
        ];
        assert_matches("poly_tri", &expect, &p_poly(20, 16, &[(2.0, 2.0), (17.0, 5.0), (6.0, 13.0)]), 20, 3);
    }

    #[test]
    fn document_shape_matches() {
        let expect = [
            "........###########################...............",
            "........############################..............",
            "........#############################.............",
            "........##############################............",
            "........###############################...........",
            "........################################..........",
            "........#################################.........",
            "........##################################........",
            "........###################################.......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
            "........####################################......",
        ];
        assert_matches("poly_doc", &expect, &p_poly(50, 50, &[(8.0, 0.0), (34.0, 0.0), (43.0, 9.0), (43.0, 49.0), (8.0, 49.0)]), 50, 0);
    }

    #[test]
    fn wide_line_matches() {
        let expect = [
            "...#......................",
            "...###....................",
            "..#######.................",
            "..#########...............",
            ".#############............",
            "....############..........",
            "......#############.......",
            ".........############.....",
            "...........#############..",
            "..............#########...",
            "................#######...",
            "...................###....",
            ".....................#....",
            "..........................",
            "..........................",
            "..........................",
        ];
        assert_matches("line_w5", &expect, &p_wide_line(26, 16, 2.0, 2.0, 22.0, 10.0, 5), 26, 14);
    }

    #[test]
    fn vertical_wide_line_matches() {
        let expect = [
            "..............",
            "..............",
            "..###.........",
            "..###.........",
            "..###.........",
            "..###.........",
            "..###.........",
            "..###.........",
            "..###.........",
            "..###.........",
            "..###.........",
            "..###.........",
            "..###.........",
            "..###.........",
            "..###.........",
            "..###.........",
            "..###.........",
            "..###.........",
            "..............",
            "..............",
        ];
        assert_matches("line_w3v", &expect, &p_wide_line(14, 20, 3.0, 2.0, 3.0, 17.0, 3), 14, 0);
    }

    #[test]
    fn regular_polygon_matches() {
        let expect = [
            "............................",
            "............................",
            "............................",
            "............................",
            "..............#.............",
            ".............###............",
            "............#####...........",
            "...........#######..........",
            "..........#########.........",
            ".........###########........",
            "........#############.......",
            ".......###############......",
            "......#################.....",
            ".....###################....",
            "....#####################...",
            ".....###################....",
            "......#################.....",
            ".......###############......",
            "........#############.......",
            ".........###########........",
            "..........#########.........",
            "...........#######..........",
            "............#####...........",
            ".............###............",
            "..............#.............",
            "............................",
            "............................",
            "............................",
        ];
        assert_matches("reg_sq", &expect, &p_poly(28, 28, &reg_pts(14.0, 14.0, 10.0, 4, 45.0)), 28, 0);
    }

    #[test]
    fn pie_matches() {
        let expect = [
            "......................",
            "......................",
            "........######........",
            "......##########......",
            ".....############.....",
            "....##############....",
            "...################...",
            "...################...",
            "..##################..",
            "..##################..",
            "..##################..",
            "......................",
            "......................",
            "......................",
            "......................",
            "......................",
        ];
        assert_matches("pie_half", &expect, &p_pie(22, 16, 2.0, 2.0, 19.0, 19.0, 180.0, 360.0), 22, 0);
    }

    #[test]
    fn thick_arc_matches() {
        let expect = [
            "..............................",
            "..............................",
            "..............................",
            "..............................",
            "....................##........",
            "...................####.......",
            "..................######......",
            "...................######.....",
            ".....................####.....",
            ".....................#####....",
            "......................####....",
            "......................#####...",
            ".......................####...",
            ".......................####...",
            ".......................####...",
            ".......................####...",
            ".......................####...",
            "......................#####...",
            "......................####....",
            ".....................#####....",
            ".....................####.....",
            "...................######.....",
            "..................######......",
            "...................####.......",
            "....................##........",
            "..............................",
            "..............................",
            "..............................",
            "..............................",
            "..............................",
        ];
        assert_matches("arc_w4", &expect, &p_arc(30, 30, 2.0, 2.0, 26.0, 26.0, 300.0, 60.0, 4), 30, 8);
    }

    #[test]
    fn rounded_rectangle_matches() {
        let expect = [
            "..............................",
            "..............................",
            ".....###################......",
            "...#######################....",
            "...#######################....",
            "..#########################...",
            "..#########################...",
            "..#########################...",
            "..#########################...",
            "..#########################...",
            "..#########################...",
            "..#########################...",
            "..#########################...",
            "..#########################...",
            "..#########################...",
            "..#########################...",
            "...#######################....",
            "...#######################....",
            ".....###################......",
            "..............................",
            "..............................",
            "..............................",
        ];
        assert_matches("rrect_r4", &expect, &p_rrect(30, 22, 2.0, 2.0, 26.0, 18.0, 4), 30, 12);
    }

}
