//! A video frame's YUV 4:2:0 planes as RGBA pixels, shared out between threads.

use ecolor::Color32;

/// The numbers of one conversion, in 65536ths: what black is, and how much of the light
/// and the colour differences goes into red, green and blue.
#[derive(Clone, Copy)]
pub struct Matrix {
    pub black: i32,
    pub y: i32,
    pub rv: i32,
    pub gu: i32,
    pub gv: i32,
    pub bu: i32,
}

/// The planes of a frame `width` by `height`, each row `*_stride` bytes after the last.
#[derive(Clone, Copy)]
pub struct Planes<'a> {
    pub y: &'a [u8],
    pub u: &'a [u8],
    pub v: &'a [u8],
    pub y_stride: usize,
    pub u_stride: usize,
    pub v_stride: usize,
    pub width: usize,
    pub height: usize,
}

/// More than this and starting the threads costs what they save.
const THREADS: usize = 4;
/// A frame smaller than this is done on the caller's thread.
const SMALL: usize = 320 * 240;

pub fn to_rgba(planes: Planes, m: Matrix) -> Vec<Color32> {
    let (w, h) = (planes.width, planes.height);
    let mut out = vec![Color32::BLACK; w * h];
    if w == 0 || h == 0 {
        return out;
    }
    let threads = if w * h <= SMALL { 1 } else { std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, THREADS)) };
    let band = h.div_ceil(threads);
    std::thread::scope(|scope| {
        let mut bands = out.chunks_mut(w * band).enumerate();
        let first = bands.next();
        for (i, pixels) in bands {
            scope.spawn(move || rows(planes, m, i * band, pixels));
        }
        if let Some((_, pixels)) = first {
            rows(planes, m, 0, pixels);
        }
    });
    out
}

/// As [`to_rgba`], for NV12: a plane of light, then one with U and V taking turns, both
/// `stride` bytes a row.
pub fn nv12_to_rgba(y: &[u8], uv: &[u8], stride: usize, width: usize, height: usize, m: Matrix) -> Vec<Color32> {
    let mut out = vec![Color32::BLACK; width * height];
    if width == 0 || height == 0 {
        return out;
    }
    let threads = if width * height <= SMALL { 1 } else { std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, THREADS)) };
    let band = height.div_ceil(threads);
    let rows = move |top: usize, out: &mut [Color32]| {
        for (i, line) in out.chunks_mut(width).enumerate() {
            let row = top + i;
            let light = &y[row * stride..][..width];
            let colour = &uv[row / 2 * stride..][..width.div_ceil(2) * 2];
            for ((pair, light), uv) in line.chunks_mut(2).zip(light.chunks(2)).zip(colour.chunks_exact(2)) {
                shade(pair, light, uv[0], uv[1], m);
            }
        }
    };
    std::thread::scope(|scope| {
        let mut bands = out.chunks_mut(width * band).enumerate();
        let first = bands.next();
        for (i, pixels) in bands {
            scope.spawn(move || rows(i * band, pixels));
        }
        if let Some((_, pixels)) = first {
            rows(0, pixels);
        }
    });
    out
}

/// Two pixels, which share their colour: its part is worked out once for both.
#[inline(always)]
fn shade(pair: &mut [Color32], light: &[u8], u: u8, v: u8, m: Matrix) {
    let (u, v) = (i32::from(u) - 128, i32::from(v) - 128);
    let (r, g, b) = (m.rv * v, -m.gu * u - m.gv * v, m.bu * u);
    for (px, &light) in pair.iter_mut().zip(light) {
        let l = (i32::from(light) - m.black) * m.y + 32768;
        let c = |x: i32| (x >> 16).clamp(0, 255) as u8;
        *px = Color32::from_rgb(c(l + r), c(l + g), c(l + b));
    }
}

/// The rows from `top` on, as many as `out` holds.
fn rows(p: Planes, m: Matrix, top: usize, out: &mut [Color32]) {
    let w = p.width;
    for (i, line) in out.chunks_mut(w).enumerate() {
        let row = top + i;
        let y = &p.y[row * p.y_stride..][..w];
        let u = &p.u[row / 2 * p.u_stride..][..w.div_ceil(2)];
        let v = &p.v[row / 2 * p.v_stride..][..w.div_ceil(2)];
        for (((pair, light), &u), &v) in line.chunks_mut(2).zip(y.chunks(2)).zip(u).zip(v) {
            shade(pair, light, u, v, m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TV-range BT.709.
    const M: Matrix = Matrix { black: 16, y: 76309, rv: 117489, gu: 13975, gv: 34925, bu: 138438 };

    #[test]
    fn every_band_matches_a_single_pass() {
        let (w, h): (usize, usize) = (641, 481);
        let y: Vec<u8> = (0..w * h).map(|i| (i * 7 % 251) as u8).collect();
        let u: Vec<u8> = (0..w.div_ceil(2) * h.div_ceil(2)).map(|i| (i * 11 % 239) as u8).collect();
        let v: Vec<u8> = u.iter().rev().copied().collect();
        let p = Planes { y: &y, u: &u, v: &v, y_stride: w, u_stride: w.div_ceil(2), v_stride: w.div_ceil(2), width: w, height: h };
        let mut whole = vec![Color32::BLACK; w * h];
        rows(p, M, 0, &mut whole);
        assert_eq!(to_rgba(p, M), whole);
    }

    #[test]
    fn nv12_matches_the_separate_planes() {
        let (w, h): (usize, usize) = (642, 480);
        let y: Vec<u8> = (0..w * h).map(|i| (i * 7 % 251) as u8).collect();
        let u: Vec<u8> = (0..w / 2 * h / 2).map(|i| (i * 11 % 239) as u8).collect();
        let v: Vec<u8> = u.iter().rev().copied().collect();
        let uv: Vec<u8> = u.iter().zip(&v).flat_map(|(&u, &v)| [u, v]).collect();
        let p = Planes { y: &y, u: &u, v: &v, y_stride: w, u_stride: w / 2, v_stride: w / 2, width: w, height: h };
        assert_eq!(nv12_to_rgba(&y, &uv, w, w, h, M), to_rgba(p, M));
    }

    #[test]
    fn tv_black_and_white_come_out_black_and_white() {
        let p = Planes { y: &[16, 235, 16, 235], u: &[128], v: &[128], y_stride: 2, u_stride: 1, v_stride: 1, width: 2, height: 2 };
        let out = to_rgba(p, M);
        assert_eq!(out[0], Color32::BLACK);
        assert_eq!(out[1], Color32::WHITE);
    }
}
