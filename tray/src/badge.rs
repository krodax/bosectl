//! Tray icon showing the battery level as a number, and the low-battery thresholds.

const SIZE: i32 = 64;
/// 3x5 digits, one row per byte, bit 2 = left column.
const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7], [2, 6, 2, 2, 7], [7, 1, 7, 4, 7], [7, 1, 7, 1, 7], [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7], [7, 4, 7, 5, 7], [7, 1, 1, 1, 1], [7, 5, 7, 5, 7], [7, 5, 7, 1, 7],
];
const WARN_AT: [u8; 2] = [20, 10];

/// ARGB32 in network byte order, as StatusNotifierItem expects.
pub fn battery_icon(percent: u8) -> ksni::Icon {
    let text = percent.min(100).to_string();
    let background: [u8; 4] = match percent {
        0..=10 => [255, 198, 40, 40],
        11..=20 => [255, 230, 126, 34],
        _ => [255, 46, 125, 50],
    };
    let scale = if text.len() > 2 { 5 } else { 8 };
    let width = (text.len() as i32 * 4 - 1) * scale;
    let (left, top) = ((SIZE - width) / 2, (SIZE - 5 * scale) / 2);
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            // rounded corners
            let (dx, dy) = ((x - SIZE / 2).abs() - 20, (y - SIZE / 2).abs() - 20);
            let outside = dx > 0 && dy > 0 && dx * dx + dy * dy > 144;
            let (col, row) = ((x - left).div_euclid(scale), (y - top).div_euclid(scale));
            let lit = x >= left && x < left + width && (0..5).contains(&row) && col % 4 < 3 && {
                let digit = (text.as_bytes()[(col / 4) as usize] - b'0') as usize;
                DIGITS[digit][row as usize] & (4 >> (col % 4)) != 0
            };
            data.extend_from_slice(&if outside { [0; 4] } else if lit { [255; 4] } else { background });
        }
    }
    ksni::Icon { width: SIZE, height: SIZE, data }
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
