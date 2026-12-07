/// 构建 Win32 `WM_KEYDOWN` / `WM_KEYUP` / `WM_SYSKEYDOWN` / `WM_SYSKEYUP` 的 `lParam` 位域。
/// - bits 0..15: repeat count (= 1)
/// - bits 16..23: OEM scan code
/// - bit 24: extended key flag
/// - bit 29: context code (Alt pressed)
/// - bit 30: previous key state (1 for Up, 0 for Down)
/// - bit 31: transition state (1 for Up, 0 for Down)
pub fn build_key_lparam(scan_code: u16, extended: bool, is_up: bool, alt_down: bool) -> isize {
    let mut val: u32 = 1;
    val |= ((scan_code & 0xFF) as u32) << 16;
    if extended {
        val |= 1 << 24;
    }
    if alt_down {
        val |= 1 << 29;
    }
    if is_up {
        val |= (1 << 30) | (1 << 31);
    }
    (val as i32) as isize
}

/// 将 2D 坐标打包为 Win32 `LPARAM`（安全截断 16 位有符号数，保留负坐标符号）。
#[inline]
pub fn pack_point_lparam(x: i32, y: i32) -> isize {
    let lx = (x as i16 as u16) as u32;
    let ly = (y as i16 as u16) as u32;
    (((ly << 16) | lx) as i32) as isize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_lparam_bitfields_are_exact() {
        // 'A': scancode 0x1E, not extended, Down
        let down = build_key_lparam(0x1E, false, false, false) as u32;
        assert_eq!(down & 0xFFFF, 1);
        assert_eq!((down >> 16) & 0xFF, 0x1E);
        assert_eq!((down >> 24) & 1, 0);
        assert_eq!((down >> 30) & 1, 0);
        assert_eq!((down >> 31) & 1, 0);

        // ArrowUp: scancode 0x48, extended=true, Up, Alt=true
        let up = build_key_lparam(0x48, true, true, true) as u32;
        assert_eq!((up >> 16) & 0xFF, 0x48);
        assert_eq!((up >> 24) & 1, 1);
        assert_eq!((up >> 29) & 1, 1);
        assert_eq!((up >> 30) & 1, 1);
        assert_eq!((up >> 31) & 1, 1);
    }

    #[test]
    fn point_lparam_preserves_negative_coords() {
        let lp = pack_point_lparam(-120, 450) as u32;
        let x = (lp & 0xFFFF) as i16;
        let y = ((lp >> 16) & 0xFFFF) as i16;
        assert_eq!(x, -120);
        assert_eq!(y, 450);
    }
}
