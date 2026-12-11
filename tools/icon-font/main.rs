//! Builds `assets/fonts/f7-icons.ttf` from Framework7 Icons' SVG files (MIT, see
//! `assets/fonts/LICENSE-framework7.txt`), only the shapes the app uses, each at the
//! code point the app already names it by (`theme::icon`).
//!
//!     rustc -O --edition 2024 tools/icon-font/main.rs -o icon-font.exe
//!     icon-font.exe <svg folder> assets/fonts/lucide.ttf assets/fonts/f7-icons.ttf
//!
//! The SVGs are one path each, in absolute `M`, `L`, `C` and `Z` only, on a 56 unit
//! square. The Lucide font is read for its metrics, so both sit alike in a line.

use std::{env, fs, path::Path};

/// Code point, and the SVG that draws it.
const ICONS: &[(u32, &str)] = &[
    (0xe0f5, "house_fill"),
    (0xe09b, "square_grid_2x2_fill"),
    (0xe151, "search"),
    (0xe06e, "chevron_left"),
    (0xe06f, "chevron_right"),
    (0xe070, "chevron_up"),
    (0xe06d, "chevron_down"),
    (0xe13c, "play_fill"),
    (0xe12e, "pause_fill"),
    (0xe15f, "backward_fill"),
    (0xe160, "forward_fill"),
    (0xe15e, "shuffle"),
    (0xe146, "repeat"),
    (0xe1fd, "repeat_1"),
    (0xe1ab, "speaker_3_fill"),
    (0xe1aa, "speaker_1_fill"),
    (0xe1ac, "speaker_slash_fill"),
    (0xe0f2, "heart"),
    (0xe2e0, "music_note_list"),
    (0xe349, "music_mic"),
    (0xe1b2, "xmark"),
    (0xe1f5, "clock"),
    (0xe18e, "trash"),
    (0xe0b7, "ellipsis"),
    (0xe142, "dot_radiowaves_left_right"),
    (0xe494, "square_stack"),
    (0xe19f, "person_fill"),
    (0xe154, "gear_alt"),
    (0xe122, "music_note"),
    (0xe412, "sparkles"),
    (0xe06c, "checkmark_alt"),
    (0xe461, "person_crop_circle"),
    (0xe19e, "tray_arrow_up"),
    (0xe1a4, "person_2"),
    (0xe09e, "doc_on_doc"),
    (0xe102, "link"),
    (0xe0f1, "headphones"),
    (0xe0b2, "arrow_down_circle"),
    (0xe247, "folder"),
    (0xe259, "pin"),
    // Beyond Lucide's: private use code points of the app's own.
    (0xf001, "heart_fill"),
    (0xf002, "list_bullet"),
    (0xf003, "quote_bubble"),
    (0xf004, "sidebar_left"),
    (0xf005, "speaker_fill"),
];

/// How much of the em the 56 unit square takes.
const FILL: f32 = 1.0;

#[derive(Clone, Copy)]
struct P {
    x: f32,
    y: f32,
}

fn mid(a: P, b: P) -> P {
    P { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0 }
}

/// A point of an outline, on the curve or a quadratic's control.
type Contour = Vec<(P, bool)>;

/// A cubic as quadratics: halved twice, each quarter by its middle control.
fn cubic(out: &mut Contour, p: [P; 4], depth: u32) {
    if depth == 0 {
        let [a, b, c, d] = p;
        let q = P { x: (3.0 * (b.x + c.x) - a.x - d.x) / 4.0, y: (3.0 * (b.y + c.y) - a.y - d.y) / 4.0 };
        out.push((q, false));
        out.push((d, true));
        return;
    }
    let [a, b, c, d] = p;
    let (ab, bc, cd) = (mid(a, b), mid(b, c), mid(c, d));
    let (abc, bcd) = (mid(ab, bc), mid(bc, cd));
    let m = mid(abc, bcd);
    cubic(out, [a, ab, abc, m], depth - 1);
    cubic(out, [m, bcd, cd, d], depth - 1);
}

fn path(d: &str) -> Vec<Contour> {
    let spaced: String = d.chars().flat_map(|c| if c.is_ascii_alphabetic() { vec![' ', c, ' '] } else if c == ',' { vec![' '] } else { vec![c] }).collect();
    let mut words = spaced.split_whitespace().peekable();
    let (mut out, mut cur, mut at, mut cmd) = (Vec::new(), Contour::new(), P { x: 0.0, y: 0.0 }, ' ');
    while let Some(w) = words.peek() {
        if w.chars().all(|c| c.is_ascii_alphabetic()) {
            cmd = words.next().unwrap().chars().next().unwrap();
            if cmd == 'Z' {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                continue;
            }
        }
        let mut point = || P { x: words.next().unwrap().parse().unwrap(), y: words.next().unwrap().parse().unwrap() };
        match cmd {
            'M' => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                at = point();
                cur.push((at, true));
                cmd = 'L';
            }
            'L' => {
                at = point();
                cur.push((at, true));
            }
            'C' => {
                let (b, c, d) = (point(), point(), point());
                cubic(&mut cur, [at, b, c, d], 2);
                at = d;
            }
            other => panic!("path command {other}"),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn be16(v: &mut Vec<u8>, x: i32) {
    v.extend((x as u16).to_be_bytes());
}

fn be32(v: &mut Vec<u8>, x: u32) {
    v.extend(x.to_be_bytes());
}

fn table<'a>(font: &'a [u8], tag: &[u8; 4]) -> &'a [u8] {
    let n = u16::from_be_bytes([font[4], font[5]]) as usize;
    for i in 0..n {
        let r = &font[12 + i * 16..28 + i * 16];
        if &r[..4] == tag {
            let at = u32::from_be_bytes(r[8..12].try_into().unwrap()) as usize;
            let len = u32::from_be_bytes(r[12..16].try_into().unwrap()) as usize;
            return &font[at..at + len];
        }
    }
    panic!("no table {}", String::from_utf8_lossy(tag));
}

fn word(t: &[u8], at: usize) -> i32 {
    i32::from(i16::from_be_bytes([t[at], t[at + 1]]))
}

fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, c| {
        let mut w = [0; 4];
        w[..c.len()].copy_from_slice(c);
        sum.wrapping_add(u32::from_be_bytes(w))
    })
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [svgs, like, out] = &args[..] else { panic!("usage: icon-font <svg folder> <metrics font> <out.ttf>") };
    let like = fs::read(like).unwrap();
    let upem = word(table(&like, b"head"), 18);
    let (ascent, descent) = (word(table(&like, b"hhea"), 4), word(table(&like, b"hhea"), 6));
    let scale = upem as f32 * FILL / 56.0;
    // The square sits centred on the line's middle.
    let middle = (ascent + descent) as f32 / 2.0;

    let mut icons = ICONS.to_vec();
    icons.sort_by_key(|i| i.0);
    // Glyph 0 is the empty "missing" glyph.
    let mut glyphs: Vec<Vec<u8>> = vec![Vec::new()];
    let mut bounds = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
    let (mut max_points, mut max_contours) = (0, 0);
    let mut lsb = vec![0i32];
    for (_, name) in &icons {
        let svg = fs::read_to_string(Path::new(svgs).join(format!("{name}.svg"))).unwrap_or_else(|e| panic!("{name}: {e}"));
        let d = &svg[svg.find(" d=\"").unwrap() + 4..];
        let contours: Vec<Vec<(i32, i32, bool)>> = path(&d[..d.find('"').unwrap()])
            .into_iter()
            .map(|c| c.into_iter().map(|(p, on)| (((p.x - 28.0) * scale + upem as f32 / 2.0).round() as i32, (middle + (28.0 - p.y) * scale).round() as i32, on)).collect())
            .collect();
        let all = contours.iter().flatten();
        let b = [all.clone().map(|p| p.0).min().unwrap(), all.clone().map(|p| p.1).min().unwrap(), all.clone().map(|p| p.0).max().unwrap(), all.clone().map(|p| p.1).max().unwrap()];
        bounds = [bounds[0].min(b[0]), bounds[1].min(b[1]), bounds[2].max(b[2]), bounds[3].max(b[3])];
        let mut g = Vec::new();
        be16(&mut g, contours.len() as i32);
        for v in b {
            be16(&mut g, v);
        }
        let mut end = 0;
        for c in &contours {
            end += c.len();
            be16(&mut g, end as i32 - 1);
        }
        max_points = max_points.max(end);
        max_contours = max_contours.max(contours.len());
        be16(&mut g, 0); // no instructions
        let points: Vec<_> = contours.into_iter().flatten().collect();
        g.extend(points.iter().map(|p| u8::from(p.2)));
        for axis in 0..2 {
            let mut last = 0;
            for p in &points {
                let v = if axis == 0 { p.0 } else { p.1 };
                be16(&mut g, v - last);
                last = v;
            }
        }
        while g.len() % 4 != 0 {
            g.push(0);
        }
        glyphs.push(g);
        lsb.push(b[0]);
    }
    let count = glyphs.len();

    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for g in &glyphs {
        be32(&mut loca, glyf.len() as u32);
        glyf.extend(g);
    }
    be32(&mut loca, glyf.len() as u32);

    let mut head = Vec::new();
    be32(&mut head, 0x0001_0000);
    be32(&mut head, 0x0001_0000);
    be32(&mut head, 0); // checksum adjustment, set at the end
    be32(&mut head, 0x5F0F_3CF5);
    be16(&mut head, 0x000b);
    be16(&mut head, upem);
    head.extend([0; 16]); // created, modified
    for v in bounds {
        be16(&mut head, v);
    }
    be16(&mut head, 0);
    be16(&mut head, 8);
    be16(&mut head, 2);
    be16(&mut head, 1); // long loca
    be16(&mut head, 0);

    let mut hhea = Vec::new();
    be32(&mut hhea, 0x0001_0000);
    for v in [ascent, descent, 0, upem, 0, 0, upem, 1, 0, 0, 0, 0, 0, 0, 0, count as i32] {
        be16(&mut hhea, v);
    }
    let mut hmtx = Vec::new();
    for l in &lsb {
        be16(&mut hmtx, upem);
        be16(&mut hmtx, *l);
    }
    let mut maxp = Vec::new();
    be32(&mut maxp, 0x0001_0000);
    for v in [count, max_points, max_contours, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0] {
        be16(&mut maxp, v as i32);
    }
    // cmap format 4: one segment a code point, and the closing one.
    let seg = icons.len() + 1;
    let mut sub = Vec::new();
    let search = 2 * (1 << (usize::BITS - 1 - seg.leading_zeros()));
    for v in [4, 16 + 8 * seg, 0, 2 * seg, search, (search / 2).trailing_zeros() as usize, 2 * seg - search] {
        be16(&mut sub, v as i32);
    }
    for (c, _) in &icons {
        be16(&mut sub, *c as i32);
    }
    be16(&mut sub, 0xffff);
    be16(&mut sub, 0);
    for (c, _) in &icons {
        be16(&mut sub, *c as i32);
    }
    be16(&mut sub, 0xffff);
    for (i, (c, _)) in icons.iter().enumerate() {
        be16(&mut sub, i as i32 + 1 - *c as i32);
    }
    be16(&mut sub, 1);
    sub.extend(vec![0; 2 * seg]);
    let mut cmap = Vec::new();
    for v in [0, 1, 3, 1] {
        be16(&mut cmap, v);
    }
    be32(&mut cmap, 12);
    cmap.extend(sub);
    let family: Vec<u8> = "Framework7 Icons subset".encode_utf16().flat_map(u16::to_be_bytes).collect();
    let mut name = Vec::new();
    for v in [0, 1, 18, 3, 1, 0x409, 1, family.len() as i32, 0] {
        be16(&mut name, v);
    }
    name.extend(family);
    let mut post = Vec::new();
    be32(&mut post, 0x0003_0000);
    post.extend([0; 28]);

    let tables: [(&[u8; 4], &[u8]); 9] = [(b"cmap", &cmap), (b"glyf", &glyf), (b"head", &head), (b"hhea", &hhea), (b"hmtx", &hmtx), (b"loca", &loca), (b"maxp", &maxp), (b"name", &name), (b"post", &post)];
    let mut font = Vec::new();
    be32(&mut font, 0x0001_0000);
    for v in [9, 128, 3, 16] {
        be16(&mut font, v);
    }
    let mut at = 12 + 16 * tables.len();
    let mut head_at = 0;
    for (tag, data) in tables {
        font.extend(tag);
        be32(&mut font, checksum(data));
        be32(&mut font, at as u32);
        be32(&mut font, data.len() as u32);
        if tag == b"head" {
            head_at = at;
        }
        at += data.len().next_multiple_of(4);
    }
    for (_, data) in tables {
        font.extend(data);
        while font.len() % 4 != 0 {
            font.push(0);
        }
    }
    let adjust = 0xB1B0_AFBAu32.wrapping_sub(checksum(&font));
    font[head_at + 8..head_at + 12].copy_from_slice(&adjust.to_be_bytes());
    fs::write(out, &font).unwrap();
    println!("{} icons, {} bytes, em {upem}, ascent {ascent}, descent {descent}", icons.len(), font.len());
}
