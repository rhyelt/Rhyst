// TrueType fonts for gui.rhl: reads the outlines from a .ttf file and rasterizes them with smooth edges.
// A font file is untrusted input, so every read is bounds checked and a bad offset reads as 0.
use super::*;
use alloc::collections::BTreeMap;

#[derive(Clone)]
pub struct Glyph {
    pub left: i64,
    pub top: i64,
    pub w: i64,
    pub h: i64,
    pub cover: Vec<u8>,
    /// How far to move for the next character, in 64ths of a pixel.
    pub advance: i64,
}
pub struct Font {
    d: Vec<u8>,
    cmap: usize,
    format: u16,
    glyf: usize,
    loca: usize,
    long_loca: bool,
    hmtx: usize,
    metrics: usize,
    units: i64,
    ascent: i64,
    descent: i64,
    cache: BTreeMap<(char, i64), Glyph>,
}
type Contour = Vec<(i64, i64, bool)>;

impl Font {
    fn u8(&self, at: usize) -> u8 { self.d.get(at).copied().unwrap_or(0) }
    fn u16(&self, at: usize) -> u16 { (self.u8(at) as u16) << 8 | self.u8(at + 1) as u16 }
    fn i16(&self, at: usize) -> i64 { self.u16(at) as i16 as i64 }
    fn u32(&self, at: usize) -> usize { (self.u16(at) as usize) << 16 | self.u16(at + 2) as usize }

    pub fn parse(d: Vec<u8>) -> Option<Font> {
        let mut f = Font { d, cmap: 0, format: 0, glyf: 0, loca: 0, long_loca: false, hmtx: 0, metrics: 0, units: 0, ascent: 0, descent: 0, cache: BTreeMap::new() };
        let start = if f.d.starts_with(b"ttcf") { f.u32(12) } else { 0 };
        let (mut head, mut hhea, mut cmap) = (0, 0, 0);
        for i in 0..f.u16(start + 4) as usize {
            let at = start + 12 + i * 16;
            let off = f.u32(at + 8);
            match f.d.get(at..at + 4)? {
                b"head" => head = off, b"hhea" => hhea = off, b"cmap" => cmap = off,
                b"glyf" => f.glyf = off, b"loca" => f.loca = off, b"hmtx" => f.hmtx = off,
                _ => {}
            }
        }
        if head == 0 || hhea == 0 || cmap == 0 || f.glyf == 0 || f.loca == 0 || f.hmtx == 0 { return None }
        f.units = f.u16(head + 18) as i64;
        f.long_loca = f.u16(head + 50) == 1;
        f.ascent = f.i16(hhea + 4);
        f.descent = f.i16(hhea + 6);
        f.metrics = f.u16(hhea + 34) as usize;
        for i in 0..f.u16(cmap + 2) as usize {
            let at = cmap + 4 + i * 8;
            let (platform, sub) = (f.u16(at), cmap + f.u32(at + 4));
            let format = f.u16(sub);
            if (platform == 0 || platform == 3) && (format == 12 || (format == 4 && f.format != 12)) {
                f.cmap = sub;
                f.format = format;
            }
        }
        if f.units == 0 || f.metrics == 0 || f.format == 0 { return None }
        Some(f)
    }
    fn index(&self, ch: char) -> usize {
        let (c, t) = (ch as usize, self.cmap);
        if self.format == 12 {
            let (mut lo, mut hi) = (0, self.u32(t + 12).min(self.d.len() / 12));
            while lo < hi {
                let mid = (lo + hi) / 2;
                let g = t + 16 + mid * 12;
                if c < self.u32(g) { hi = mid } else if c > self.u32(g + 4) { lo = mid + 1 } else { return self.u32(g + 8) + c - self.u32(g) }
            }
            return 0
        }
        let n = self.u16(t + 6) as usize;
        for i in 0..n / 2 {
            if c > self.u16(t + 14 + i * 2) as usize { continue }
            let first = self.u16(t + 16 + n + i * 2) as usize;
            if c < first { return 0 }
            let delta = self.u16(t + 16 + n * 2 + i * 2) as usize;
            let at = t + 16 + n * 3 + i * 2;
            let range = self.u16(at) as usize;
            if range == 0 { return (c + delta) & 0xffff }
            let g = self.u16(at + range + (c - first) * 2) as usize;
            return if g == 0 { 0 } else { (g + delta) & 0xffff }
        }
        0
    }
    fn outline(&self, glyph: usize, depth: u32, out: &mut Vec<Contour>) {
        if depth > 5 || out.len() > 4096 { return }
        let (from, to) = if self.long_loca {
            (self.u32(self.loca + glyph * 4), self.u32(self.loca + glyph * 4 + 4))
        } else {
            (self.u16(self.loca + glyph * 2) as usize * 2, self.u16(self.loca + glyph * 2 + 2) as usize * 2)
        };
        if to <= from { return }
        let g = self.glyf + from;
        let count = self.i16(g);
        let mut at = g + 10;
        if count < 0 {
            loop {
                let flags = self.u16(at);
                let child = self.u16(at + 2) as usize;
                at += 4;
                let (dx, dy) = if flags & 1 != 0 { at += 4; (self.i16(at - 4), self.i16(at - 2)) } else { at += 2; (self.u8(at - 2) as i8 as i64, self.u8(at - 1) as i8 as i64) };
                let (dx, dy) = if flags & 2 != 0 { (dx, dy) } else { (0, 0) };
                let mut m = [16384, 0, 0, 16384];
                if flags & 8 != 0 { m[0] = self.i16(at); m[3] = m[0]; at += 2 }
                else if flags & 0x40 != 0 { m[0] = self.i16(at); m[3] = self.i16(at + 2); at += 4 }
                else if flags & 0x80 != 0 { m = [self.i16(at), self.i16(at + 2), self.i16(at + 4), self.i16(at + 6)]; at += 8 }
                let first = out.len();
                self.outline(child, depth + 1, out);
                for c in &mut out[first..] {
                    for p in c.iter_mut() {
                        *p = ((p.0 * m[0] + p.1 * m[2]) / 16384 + dx, (p.0 * m[1] + p.1 * m[3]) / 16384 + dy, p.2);
                    }
                }
                if flags & 0x20 == 0 || at > self.d.len() { return }
            }
        }
        let ends: Vec<usize> = (0..count as usize).map(|i| self.u16(at + i * 2) as usize).collect();
        let Some(last) = ends.last() else { return };
        let points = last + 1;
        at += count as usize * 2;
        at += 2 + self.u16(at) as usize;
        let mut flags = Vec::with_capacity(points);
        while flags.len() < points {
            let f = self.u8(at);
            at += 1;
            let mut times = 1;
            if f & 8 != 0 { times += self.u8(at) as usize; at += 1 }
            for _ in 0..times { flags.push(f) }
        }
        let mut axis = |short: u8, same: u8| {
            let mut v = 0;
            flags[..points].iter().map(|f| {
                if f & short != 0 { let d = self.u8(at) as i64; at += 1; v += if f & same != 0 { d } else { -d } }
                else if f & same == 0 { v += self.i16(at); at += 2 }
                v
            }).collect::<Vec<i64>>()
        };
        let xs = axis(2, 16);
        let ys = axis(4, 32);
        let mut start = 0;
        for end in ends {
            if end < start || end >= points { return }
            out.push((start..=end).map(|i| (xs[i], ys[i], flags[i] & 1 != 0)).collect());
            start = end + 1;
        }
    }
    pub fn height(&self, size: i64) -> i64 { (self.ascent - self.descent) * size / self.units }
    pub fn glyph(&mut self, ch: char, size: i64) -> Glyph {
        if let Some(g) = self.cache.get(&(ch, size)) { return g.clone() }
        let id = self.index(ch);
        let advance = self.u16(self.hmtx + id.min(self.metrics - 1) * 4) as i64 * size * 64 / self.units;
        let mut contours = Vec::new();
        self.outline(id, 0, &mut contours);
        // Straight edges, in 256ths of a pixel, measured down from the top of the line.
        let mut edges: Vec<(i64, i64, i64, i64)> = Vec::new();
        let place = |x: i64, y: i64| (x * size * 256 / self.units, (self.ascent - y) * size * 256 / self.units);
        for c in &contours {
            let n = c.len();
            if n < 2 { continue }
            // Between two off-curve points there is an implied point on the curve.
            let mut pts: Contour = Vec::new();
            for i in 0..n {
                let (a, b) = (c[i], c[(i + 1) % n]);
                let p = place(a.0, a.1);
                pts.push((p.0, p.1, a.2));
                if !a.2 && !b.2 {
                    let q = place(b.0, b.1);
                    pts.push(((p.0 + q.0) / 2, (p.1 + q.1) / 2, true));
                }
            }
            let Some(s) = pts.iter().position(|p| p.2) else { continue };
            pts.rotate_left(s);
            pts.push(pts[0]);
            let mut i = 0;
            while i + 1 < pts.len() {
                let (a, b) = (pts[i], pts[i + 1]);
                if b.2 || i + 2 >= pts.len() { edges.push((a.0, a.1, b.0, b.1)); i += 1; continue }
                let e = pts[i + 2];
                let mut prev = (a.0, a.1);
                for t in 1..=8i64 {
                    let u = 8 - t;
                    let p = ((a.0 * u * u + 2 * b.0 * u * t + e.0 * t * t) / 64, (a.1 * u * u + 2 * b.1 * u * t + e.1 * t * t) / 64);
                    edges.push((prev.0, prev.1, p.0, p.1));
                    prev = p;
                }
                i += 2;
            }
        }
        let mut g = Glyph { left: 0, top: 0, w: 0, h: 0, cover: Vec::new(), advance };
        if !edges.is_empty() {
            let (mut x0, mut y0, mut x1, mut y1) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
            for e in &edges {
                x0 = x0.min(e.0).min(e.2); x1 = x1.max(e.0).max(e.2);
                y0 = y0.min(e.1).min(e.3); y1 = y1.max(e.1).max(e.3);
            }
            g.left = x0 >> 8;
            g.top = y0 >> 8;
            g.w = ((x1 >> 8) - g.left + 1).min(4096);
            g.h = ((y1 >> 8) - g.top + 1).min(4096);
            g.cover = alloc::vec![0; (g.w * g.h) as usize];
            let mut row = alloc::vec![0i64; g.w as usize];
            let mut hits: Vec<(i64, i64)> = Vec::new();
            for py in 0..g.h {
                row.fill(0);
                for sub in 0..8 {
                    let y = (g.top + py) * 256 + sub * 32 + 16;
                    hits.clear();
                    for e in &edges {
                        let dir = if e.1 <= y && y < e.3 { 1 } else if e.3 <= y && y < e.1 { -1 } else { continue };
                        hits.push((e.0 + (e.2 - e.0) * (y - e.1) / (e.3 - e.1) - g.left * 256, dir));
                    }
                    hits.sort_unstable();
                    let mut wind = 0;
                    for k in 0..hits.len() {
                        wind += hits[k].1;
                        if wind == 0 || k + 1 == hits.len() { continue }
                        let (a, b) = (hits[k].0.clamp(0, g.w * 256), hits[k + 1].0.clamp(0, g.w * 256));
                        let mut x = a;
                        while x < b {
                            let next = ((x >> 8) + 1) * 256;
                            row[(x >> 8) as usize] += next.min(b) - x;
                            x = next;
                        }
                    }
                }
                for (px, v) in row.iter().enumerate() {
                    g.cover[py as usize * g.w as usize + px] = (v / 8).min(255) as u8;
                }
            }
        }
        if self.cache.len() > 8192 { self.cache.clear() }
        self.cache.insert((ch, size), g.clone());
        g
    }
}

fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}
unsafe fn search(dir: &str, wanted: &str, depth: u32) -> Option<String> {
    let mut names = entries(dir, true)?;
    names.sort_unstable();
    for n in names {
        let p = format!("{}/{}", dir, n);
        if let Some((stem, ext)) = n.rsplit_once('.') {
            if matches!(plain(ext).as_str(), "ttf" | "ttc") {
                let stem = plain(stem);
                if stem == wanted || stem.strip_prefix(wanted) == Some("regular") { return Some(p) }
                continue
            }
        }
        if depth > 0 && is_folder(&p) {
            if let Some(found) = search(&p, wanted, depth - 1) { return Some(found) }
        }
    }
    None
}
/// A font from a path to a .ttf file, or from the name of one installed on the computer.
pub unsafe fn load(name: &str) -> Result<Font, String> {
    let file = if name.contains(|c| matches!(c, '/' | '\\' | '.')) { Some(String::from(name)) } else {
        let mut dirs: Vec<String> = Vec::new();
        if cfg!(windows) {
            dirs.push(environment("WINDIR").unwrap_or_else(|| "C:/Windows".to_string()) + "/Fonts");
            if let Some(d) = environment("LOCALAPPDATA") { dirs.push(d + "/Microsoft/Windows/Fonts") }
        } else {
            if let Some(h) = environment("HOME") { dirs.push(h.clone() + "/.local/share/fonts"); dirs.push(h + "/.fonts") }
            dirs.push("/usr/local/share/fonts".to_string());
            dirs.push("/usr/share/fonts".to_string());
        }
        dirs.iter().find_map(|d| search(d, &plain(name), 4))
    };
    let Some(file) = file else { return Err(format!("there is no font called '{}' on this computer. You can also give the path to a .ttf file", name)) };
    let z = file.clone() + "\0";
    let fd = sys(2, z.as_ptr() as usize, 0, 0, 0, 0, 0);
    if fd < 0 { return Err(format!("can't read the font {}{}", file, why(fd))) }
    let d = read_fd(fd as usize);
    sys(3, fd as usize, 0, 0, 0, 0, 0);
    Font::parse(d).ok_or(format!("{} is not a TrueType font that can be used. Try a .ttf file", file))
}
