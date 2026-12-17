// PNG decoding for gui.rhl. Files are untrusted input: every read is bounds checked and a bad file gives None.
use super::*;

pub struct Picture {
    pub w: i64,
    pub h: i64,
    /// 0xAARRGGBB
    pub px: Vec<u32>,
}

struct Bits<'a> { d: &'a [u8], at: usize, held: u32, n: u32 }
impl Bits<'_> {
    fn take(&mut self, count: u32) -> Option<u32> {
        while self.n < count {
            self.held |= (*self.d.get(self.at)? as u32) << self.n;
            self.at += 1;
            self.n += 8;
        }
        let v = self.held & ((1u32 << count) - 1);
        self.held >>= count;
        self.n -= count;
        Some(v)
    }
}
struct Codes { counts: [u16; 16], symbols: Vec<u16> }
impl Codes {
    fn new(lengths: &[u8]) -> Codes {
        let mut counts = [0u16; 16];
        for l in lengths { counts[*l as usize] += 1 }
        counts[0] = 0;
        let mut symbols = Vec::new();
        for len in 1..16u8 {
            for (i, l) in lengths.iter().enumerate() {
                if *l == len { symbols.push(i as u16) }
            }
        }
        Codes { counts, symbols }
    }
    fn read(&self, b: &mut Bits) -> Option<usize> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= b.take(1)? as i32;
            let count = self.counts[len] as i32;
            if code - first < count { return self.symbols.get((index + code - first) as usize).map(|s| *s as usize) }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}
fn inflate(d: &[u8], limit: usize) -> Option<Vec<u8>> {
    const LEN: [u16; 29] = [3,4,5,6,7,8,9,10,11,13,15,17,19,23,27,31,35,43,51,59,67,83,99,115,131,163,195,227,258];
    const LEN_EXTRA: [u8; 29] = [0,0,0,0,0,0,0,0,1,1,1,1,2,2,2,2,3,3,3,3,4,4,4,4,5,5,5,5,0];
    const DIST: [u16; 30] = [1,2,3,4,5,7,9,13,17,25,33,49,65,97,129,193,257,385,513,769,1025,1537,2049,3073,4097,6145,8193,12289,16385,24577];
    const DIST_EXTRA: [u8; 30] = [0,0,0,0,1,1,2,2,3,3,4,4,5,5,6,6,7,7,8,8,9,9,10,10,11,11,12,12,13,13];
    let mut b = Bits { d, at: 2, held: 0, n: 0 };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = b.take(1)? == 1;
        let kind = b.take(2)?;
        if kind == 0 {
            (b.held, b.n) = (0, 0);
            let n = *d.get(b.at)? as usize | (*d.get(b.at + 1)? as usize) << 8;
            out.extend_from_slice(d.get(b.at + 4..b.at + 4 + n)?);
            b.at += 4 + n;
        } else {
            let (lit, dist) = if kind == 1 {
                let mut l = [8u8; 288];
                l[144..256].fill(9);
                l[256..280].fill(7);
                (Codes::new(&l), Codes::new(&[5u8; 30]))
            } else if kind == 2 {
                let (nl, nd, nc) = (b.take(5)? as usize + 257, b.take(5)? as usize + 1, b.take(4)? as usize + 4);
                let mut cl = [0u8; 19];
                for i in [16,17,18,0,8,7,9,6,10,5,11,4,12,3,13,2,14,1,15].iter().take(nc) { cl[*i] = b.take(3)? as u8 }
                let cc = Codes::new(&cl);
                let mut all: Vec<u8> = Vec::new();
                while all.len() < nl + nd {
                    let (value, times) = match cc.read(&mut b)? {
                        s @ 0..=15 => (s as u8, 1),
                        16 => (*all.last()?, 3 + b.take(2)?),
                        17 => (0, 3 + b.take(3)?),
                        _ => (0, 11 + b.take(7)?),
                    };
                    for _ in 0..times { all.push(value) }
                }
                if all.len() != nl + nd { return None }
                (Codes::new(&all[..nl]), Codes::new(&all[nl..]))
            } else { return None };
            loop {
                let s = lit.read(&mut b)?;
                if s < 256 { out.push(s as u8) } else if s == 256 { break } else {
                    let i = s - 257;
                    let len = *LEN.get(i)? as usize + b.take(LEN_EXTRA[i] as u32)? as usize;
                    let j = dist.read(&mut b)?;
                    let back = *DIST.get(j)? as usize + b.take(DIST_EXTRA[j] as u32)? as usize;
                    if back > out.len() { return None }
                    for _ in 0..len { out.push(out[out.len() - back]) }
                }
                if out.len() > limit { return None }
            }
        }
        if out.len() > limit { return None }
        if last { return Some(out) }
    }
}

pub fn decode(d: &[u8]) -> Option<Picture> {
    if !d.starts_with(b"\x89PNG\r\n\x1a\n") { return None }
    let word = |at: usize| Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?) as usize);
    let (mut at, mut w, mut h, mut depth, mut color) = (8, 0, 0, 0usize, 0u8);
    let (mut palette, mut alphas, mut packed): (Vec<u8>, Vec<u8>, Vec<u8>) = (Vec::new(), Vec::new(), Vec::new());
    loop {
        let n = word(at)?;
        let body = d.get(at + 8..at + 8 + n)?;
        match d.get(at + 4..at + 8)? {
            b"IHDR" => {
                (w, h) = (word(at + 8)?, word(at + 12)?);
                depth = *body.get(8)? as usize;
                color = *body.get(9)?;
                if *body.get(12)? != 0 { return None } // interlaced
            }
            b"PLTE" => palette = body.to_vec(),
            b"tRNS" => alphas = body.to_vec(),
            b"IDAT" => packed.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        at += 12 + n;
    }
    let channels = match color { 0 | 3 => 1, 2 => 3, 4 => 2, 6 => 4, _ => return None };
    let ok = match color { 3 => matches!(depth, 1 | 2 | 4 | 8), 0 => matches!(depth, 1 | 2 | 4 | 8 | 16), _ => matches!(depth, 8 | 16) };
    if !ok || w == 0 || h == 0 || w > 16384 || h > 16384 { return None }
    let stride = (w * channels * depth + 7) / 8;
    let step = (channels * depth / 8).max(1);
    let mut raw = inflate(&packed, (stride + 1) * h)?;
    if raw.len() < (stride + 1) * h { return None }
    for y in 0..h {
        let row = y * (stride + 1);
        let filter = raw[row];
        for i in 0..stride {
            let a = if i >= step { raw[row + 1 + i - step] as i32 } else { 0 };
            let b = if y > 0 { raw[row - stride + i] as i32 } else { 0 };
            let c = if y > 0 && i >= step { raw[row - stride + i - step] as i32 } else { 0 };
            let add = match filter {
                0 => 0, 1 => a, 2 => b, 3 => (a + b) / 2,
                4 => { let p = a + b - c; let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs()); if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c } }
                _ => return None,
            };
            raw[row + 1 + i] = raw[row + 1 + i].wrapping_add(add as u8);
        }
    }
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        let line = &raw[y * (stride + 1) + 1..][..stride];
        for x in 0..w {
            let sample = |ch: usize| -> u32 {
                let n = x * channels + ch;
                match depth {
                    16 => line[n * 2] as u32,
                    8 => line[n] as u32,
                    _ => (line[n * depth / 8] >> (8 - depth - n * depth % 8)) as u32 & ((1 << depth) - 1),
                }
            };
            let (r, g, b, a) = match color {
                3 => { let i = sample(0) as usize; let p = palette.get(i * 3..i * 3 + 3)?; (p[0] as u32, p[1] as u32, p[2] as u32, alphas.get(i).map_or(255, |a| *a as u32)) }
                0 => { let v = if depth < 8 { sample(0) * 255 / ((1 << depth) - 1) } else { sample(0) }; (v, v, v, 255) }
                4 => (sample(0), sample(0), sample(0), sample(1)),
                2 => (sample(0), sample(1), sample(2), 255),
                _ => (sample(0), sample(1), sample(2), sample(3)),
            };
            px.push(a << 24 | r << 16 | g << 8 | b);
        }
    }
    Some(Picture { w: w as i64, h: h as i64, px })
}
