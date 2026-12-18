//! Page 22 geometry in twelfths ("Width" layout), the Rust form of the project's `l99_units.py`:
//! a brick has x and width in twelfths of the screen width (widths 1/4, 1/3, 1/2, 2/3, 3/4, full), a row and a height in rows (3 or 4 rows
//! below the 80 px status bar and header). The rectangle is rounded the way Python's `round` does it (half to even).

use crate::interface::{Failure, Res};

pub const WIDTHS: [usize; 6] = [3, 4, 6, 8, 9, 12];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brick {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    pub btn: usize,
}

impl Brick {
    /// The OpenDeck position the builders derive from the place: row * 4 + x / 3.
    pub fn open_deck_position(&self) -> usize {
        self.y * 4 + self.x / 3
    }
}

/// num / den rounded half to even (Python's `round` of a true quotient).
pub fn round_div(num: usize, den: usize) -> usize {
    let q = num / den;
    let r = num % den;
    if 2 * r > den || (2 * r == den && q % 2 == 1) {
        q + 1
    } else {
        q
    }
}

/// Checks a layout the way `layout_units` does: widths, bounds, ids, no overlap.
pub fn check(rows: usize, bricks: &[Brick]) -> Res<()> {
    if rows != 3 && rows != 4 {
        return Err(Failure::Refused("Invalid Page 22 grid: rows must be 3 or 4".to_string()));
    }
    if bricks.len() > rows * 4 {
        return Err(Failure::Refused("Invalid Page 22 grid: too many bricks".to_string()));
    }
    let mut cells: Vec<(usize, usize)> = Vec::new();
    let mut ids: Vec<usize> = Vec::new();
    for b in bricks.iter() {
        let ok = WIDTHS.contains(&b.w) && b.x + b.w <= 12 && b.h >= 1 && b.h <= rows && b.y + b.h <= rows && b.btn < rows * 4;
        if !ok {
            return Err(Failure::Refused(format!("Invalid brick geometry or ID: {:?}", b)));
        }
        if ids.contains(&b.btn) {
            return Err(Failure::Refused(format!("Duplicate brick ID {}", b.btn)));
        }
        ids.push(b.btn);
        for i in b.x..b.x + b.w {
            for j in b.y..b.y + b.h {
                if cells.contains(&(i, j)) {
                    return Err(Failure::Refused(format!("Overlapping bricks at unit ({}, {})", i, j)));
                }
                cells.push((i, j));
            }
        }
    }
    Ok(())
}

/// The rectangle x1, y1, x2, y2 (x2 and y2 exclusive) of a brick, as `l99_units.rect`.
pub fn rect(b: &Brick, rows: usize) -> (usize, usize, usize, usize) {
    (round_div(b.x * 320, 12), 80 + round_div(b.y * 400, rows), round_div((b.x + b.w) * 320, 12), 80 + round_div((b.y + b.h) * 400, rows))
}

/// The touch rectangle the firmware stores (x2 and y2 inclusive).
pub fn touch_rect(b: &Brick, rows: usize) -> [usize; 4] {
    let (x1, y1, x2, y2) = rect(b, rows);
    [x1, y1, x2 - 1, y2 - 1]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(x: usize, y: usize, w: usize, btn: usize) -> Brick {
        Brick { x, y, w, h: 1, btn }
    }

    #[test]
    fn rounding_is_half_to_even() {
        assert_eq!(round_div(5, 2), 2);
        assert_eq!(round_div(7, 2), 4);
        assert_eq!(round_div(1280, 12), 107);
        assert_eq!(round_div(400, 3), 133);
        assert_eq!(round_div(800, 3), 267);
    }

    #[test]
    fn the_flashed_width_test_layout_gives_the_records_on_the_device() {
        // PAGE22_TEST of l99_merged_build.py and the touch records read from the flashed image 7A34D8B2
        let layout = vec![b(0, 0, 3, 0), b(3, 0, 3, 1), b(6, 0, 6, 2), b(0, 1, 4, 4), b(4, 1, 4, 5), b(8, 1, 4, 6), b(0, 2, 6, 8), b(6, 2, 3, 10), b(9, 2, 3, 11), b(0, 3, 12, 12)];
        check(4, &layout).unwrap();
        let want: [[usize; 4]; 10] = [
            [0, 80, 79, 179], [80, 80, 159, 179], [160, 80, 319, 179],
            [0, 180, 106, 279], [107, 180, 212, 279], [213, 180, 319, 279],
            [0, 280, 159, 379], [160, 280, 239, 379], [240, 280, 319, 379],
            [0, 380, 319, 479],
        ];
        for (k, br) in layout.iter().enumerate() {
            assert_eq!(touch_rect(br, 4), want[k], "brick {}", k);
            assert_eq!(br.open_deck_position(), br.btn);
        }
    }

    #[test]
    fn bad_layouts_are_refused() {
        assert!(check(5, &[]).is_err());
        assert!(check(4, &[b(0, 0, 5, 0)]).is_err());
        assert!(check(4, &[b(10, 0, 3, 0)]).is_err());
        assert!(check(4, &[b(0, 0, 6, 0), b(3, 0, 3, 1)]).is_err());
        assert!(check(4, &[b(0, 0, 3, 0), b(3, 0, 3, 0)]).is_err());
        assert!(check(3, &[b(0, 0, 3, 12)]).is_err());
    }
}
