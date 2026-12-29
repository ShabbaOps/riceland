pub fn fit_icon(pixels: &[u8], width: u32, height: u32) -> Option<(u32, Vec<u8>)> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || pixels.len() < w * h * 4 {
        return None;
    }
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0usize, 0usize);
    for y in 0..h {
        for x in 0..w {
            if pixels[(y * w + x) * 4 + 3] >= 48 {
                left = left.min(x);
                top = top.min(y);
                right = right.max(x + 1);
                bottom = bottom.max(y + 1);
            }
        }
    }
    if right <= left || bottom <= top {
        return None;
    }
    let (ink_w, ink_h) = (right - left, bottom - top);
    let side = ink_w.max(ink_h);
    let (dx, dy) = ((side - ink_w) / 2, (side - ink_h) / 2);
    let mut out = vec![0u8; side * side * 4];
    for y in 0..ink_h {
        let from = ((top + y) * w + left) * 4;
        let to = ((dy + y) * side + dx) * 4;
        out[to..to + ink_w * 4].copy_from_slice(&pixels[from..from + ink_w * 4]);
    }
    Some((side as u32, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_edges_are_trimmed_and_the_shape_is_centred() {
        let mut pixels = vec![0u8; 10 * 10 * 4];
        for y in 2..8 {
            for x in 5..7 {
                pixels[(y * 10 + x) * 4 + 3] = 255;
            }
        }
        let (side, out) = fit_icon(&pixels, 10, 10).unwrap();
        assert_eq!(side, 6);
        for y in 0..6 {
            for x in 0..6 {
                let solid = out[(y * 6 + x) * 4 + 3] == 255;
                assert_eq!(solid, x == 2 || x == 3);
            }
        }
        assert!(fit_icon(&[0; 400], 10, 10).is_none());
    }
}
