//! Tray icon: the battery level in front of dimmed headphones, and the low-battery thresholds.

const SIZE: i32 = 64;
/// 3x5 digits, one row per byte, bit 2 = left column.
const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7], [2, 6, 2, 2, 7], [7, 1, 7, 4, 7], [7, 1, 7, 1, 7], [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7], [7, 4, 7, 5, 7], [7, 1, 1, 1, 1], [7, 5, 7, 5, 7], [7, 5, 7, 1, 7],
];
const WARN_AT: [u8; 2] = [20, 10];

// Breeze Dark text and warning colours. A pixmap does not follow the theme,
// so on a light panel FOREGROUND has to change.
const FOREGROUND: [u8; 3] = [252, 252, 252];
const LOW: [u8; 3] = [246, 116, 0];
const CRITICAL: [u8; 3] = [218, 68, 83];

/// ARGB32 in network byte order, as StatusNotifierItem expects.
pub fn battery_icon(percent: u8) -> ksni::Icon {
    let text = percent.min(100).to_string();
    let [r, g, b] = match percent {
        0..=10 => CRITICAL,
        11..=20 => LOW,
        _ => FOREGROUND,
    };
    // "100" is narrower per digit so that it still fits
    let (sx, sy) = if text.len() > 2 { (4, 7) } else { (6, 7) };
    let width = (text.len() as i32 * 4 - 1) * sx;
    let (left, top) = ((SIZE - width) / 2, SIZE - 5 * sy - 5);
    let lit = |x: i32, y: i32| {
        let (col, row) = ((x - left).div_euclid(sx), (y - top).div_euclid(sy));
        x >= left && x < left + width && (0..5).contains(&row) && col % 4 < 3 && {
            let digit = (text.as_bytes()[(col / 4) as usize] - b'0') as usize;
            DIGITS[digit][row as usize] & (4 >> (col % 4)) != 0
        }
    };
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            // a clear gap around the digits keeps them readable over the headphones
            let near = || (-3..=3).any(|j| (-3..=3).any(|i| lit(x + i, y + j)));
            data.extend_from_slice(&if lit(x, y) {
                [255, r, g, b]
            } else if headphones(x, y) && !near() {
                [110, FOREGROUND[0], FOREGROUND[1], FOREGROUND[2]]
            } else {
                [0; 4]
            });
        }
    }
    ksni::Icon { width: SIZE, height: SIZE, data }
}

/// Headband (upper half of a ring) and the two ear cups.
fn headphones(x: i32, y: i32) -> bool {
    // twice the distance from the centre, so that both sides are symmetric
    let (dx, dy) = (2 * x + 1 - SIZE, 2 * y + 1 - 62);
    let band = dy <= 0 && (44 * 44..=56 * 56).contains(&(dx * dx + dy * dy))
        || (31..36).contains(&y) && (44..=56).contains(&dx.abs());
    // ear cups: wider than the band, with rounded corners
    let (cx, cy) = ((dx.abs() - 50).abs() - 6, (2 * y + 1 - 92).abs() - 16);
    let cup = cx <= 6 && cy <= 8 && (cx <= 0 || cy <= 0 || cx * cx + cy * cy <= 40);
    band || cup
}

/// The threshold to warn about, if the level just fell through one.
pub fn crossed(previous: Option<u8>, now: u8) -> Option<u8> {
    WARN_AT.iter().rev().copied().find(|&t| now <= t && previous.map_or(true, |p| p > t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warns_once_per_threshold() {
        assert_eq!(crossed(None, 70), None);
        assert_eq!(crossed(Some(30), 20), Some(20));
        assert_eq!(crossed(Some(20), 20), None);
        assert_eq!(crossed(Some(20), 10), Some(10));
        assert_eq!(crossed(Some(10), 5), None);
        assert_eq!(crossed(None, 8), Some(10));
    }

    #[test]
    fn icon_has_the_right_size_for_all_levels() {
        for p in 0..=100u8 {
            assert_eq!(battery_icon(p).data.len(), 64 * 64 * 4);
        }
    }
}
