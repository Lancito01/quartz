//! A soft blur for the wallpaper backdrop, painted once.

/// Three box blurs, which come close to a Gaussian. `pixels` is BGRA, and edges repeat.
pub fn blur(pixels: &mut [u8], width: usize, height: usize, radius: usize) {
    assert_eq!(pixels.len(), width * height * 4);
    if radius == 0 || pixels.is_empty() {
        return;
    }
    let mut line = Vec::new();
    for _ in 0..3 {
        for y in 0..height {
            pass(pixels, y * width, 1, width, radius, &mut line);
        }
        for x in 0..width {
            pass(pixels, x, width, height, radius, &mut line);
        }
    }
}

fn pass(
    pixels: &mut [u8],
    start: usize,
    step: usize,
    count: usize,
    radius: usize,
    line: &mut Vec<[u8; 4]>,
) {
    line.clear();
    line.extend((0..count).map(|i| {
        let at = (start + i * step) * 4;
        [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
    }));
    let at = |i: isize| line[i.clamp(0, count as isize - 1) as usize];
    let radius = radius as isize;
    let size = (radius * 2 + 1) as u32;
    let mut sum = [0u32; 4];
    for i in -radius..=radius {
        (0..4).for_each(|c| sum[c] += u32::from(at(i)[c]));
    }
    for i in 0..count as isize {
        let to = (start + i as usize * step) * 4;
        for c in 0..4 {
            pixels[to + c] = ((sum[c] + size / 2) / size) as u8;
            sum[c] = sum[c] + u32::from(at(i + radius + 1)[c]) - u32::from(at(i - radius)[c]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_picture_stays_flat() {
        let mut pixels = [10, 20, 30, 255].repeat(12 * 7);
        blur(&mut pixels, 12, 7, 4);
        assert_eq!(pixels, [10, 20, 30, 255].repeat(12 * 7));
    }

    #[test]
    fn a_point_spreads_evenly_and_keeps_its_light() {
        let mut pixels = vec![0; 41 * 41 * 4];
        pixels[(20 * 41 + 20) * 4] = 255;
        pixels[(20 * 41 + 21) * 4] = 255;
        pixels[(21 * 41 + 20) * 4] = 255;
        pixels[(21 * 41 + 21) * 4] = 255;
        blur(&mut pixels, 41, 41, 1);
        assert!(pixels[(20 * 41 + 20) * 4] < 255 && pixels[(18 * 41 + 20) * 4] > 0);
        let sum: u32 = pixels.iter().map(|p| u32::from(*p)).sum();
        assert!((sum as i32 - 4 * 255).abs() < 60, "{sum}");
    }

    #[test]
    fn a_radius_past_the_edge_is_fine() {
        blur(&mut [1, 2, 3, 4].repeat(3), 3, 1, 50);
        blur(&mut [], 0, 0, 5);
    }
}
