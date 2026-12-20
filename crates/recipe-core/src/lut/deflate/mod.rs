//! Go 1.27 level 6 zlib layout for a single 32³ RGBTable stream.
// Copyright 2009, 2026 The Go Authors. All rights reserved.
// Adapted from compress/flate. See GO-LICENSE.
mod huffman;
mod matches;
use huffman::{Header, Tree};

enum Token {
    Literal(u8),
    Match(usize, usize),
}
const LENGTH: [usize; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const DIST: [usize; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
fn len_bits(i: usize) -> usize {
    if i == 28 {
        0
    } else {
        (i / 4).saturating_sub(1)
    }
}
fn dist_bits(i: usize) -> usize {
    (i / 2).saturating_sub(1)
}
#[derive(Default)]
struct Bits {
    data: Vec<u8>,
    pending: usize,
    n: usize,
}
impl Bits {
    fn len(&self) -> usize {
        self.data.len() * 8 + self.n
    }
    fn put(&mut self, v: usize, n: usize) {
        self.pending |= v << self.n;
        self.n += n;
        while self.n >= 8 {
            self.data.push(self.pending as u8);
            self.pending >>= 8;
            self.n -= 8
        }
    }
    fn align(&mut self) {
        self.put(0, (8 - self.n) % 8)
    }
    fn store(&mut self, input: &[u8]) {
        self.put(0, 3);
        self.align();
        let n = input.len() as u16;
        self.data.extend(n.to_le_bytes());
        self.data.extend((!n).to_le_bytes());
        self.data.extend(input)
    }
}
fn finish(out: &mut Bits, active: &mut Option<Header>) {
    if let Some(h) = active.take() {
        h.lit.emit(out, 256)
    }
}

fn literal_block(out: &mut Bits, active: &mut Option<Header>, input: &[u8]) {
    let mut f = [0; 257];
    f[256] = 1;
    for &b in input {
        f[b as usize] += 1
    }
    let mut estimate = Tree::build(&f, 15).cost(&f) + active.as_ref().map_or(560, |h| h.bits);
    estimate += estimate >> 7;
    if estimate >= (input.len() + 5) * 8 {
        finish(out, active);
        out.store(input);
        return;
    }
    if active
        .as_ref()
        .is_some_and(|h| !h.lit.covers(&f) || h.lit.cost(&f[..256]) > estimate)
    {
        finish(out, active)
    }
    let h = active.get_or_insert_with(|| Header::emit(out, &f, &[1], true));
    for &b in input {
        h.lit.emit(out, b as usize)
    }
}

fn entropy(f: &[usize], count: usize) -> f32 {
    let inv = 1. / count as f32;
    f.iter()
        .filter(|&&n| n > 0)
        .map(|&n| {
            let bits = (n as f32 * inv).to_bits();
            let x = f32::from_bits((bits & 0x7fffff) | (127 << 23));
            let log =
                ((bits >> 23) as f32 - 128.) + ((-0.34484842 * x + 2.0246658) * x - 0.6748776);
            n as f32 * (-log).clamp(1., 15.)
        })
        .sum()
}

fn block(out: &mut Bits, active: &mut Option<Header>, input: &[u8], tokens: &[Token]) {
    if tokens.is_empty() {
        finish(out, active);
        out.store(input);
        return;
    }
    if tokens.len() > input.len() - (input.len() >> 4) {
        literal_block(out, active, input);
        return;
    }
    let mut lf = [0; 286];
    let mut df = [0; 30];
    let mut extra = 0;
    lf[256] = 1;
    for token in tokens {
        match *token {
            Token::Literal(b) => lf[b as usize] += 1,
            Token::Match(n, d) => {
                let a = LENGTH.partition_point(|&x| x <= n) - 1;
                let b = DIST.partition_point(|&x| x <= d) - 1;
                lf[257 + a] += 1;
                df[b] += 1;
                extra += len_bits(a) + dist_bits(b)
            }
        }
    }
    if let Some(h) = active {
        let cost = h.lit.cost(&lf) + h.dist.cost(&df) + extra;
        let estimate = entropy(&lf[..256], tokens.len())
            + 15.
            + entropy(&lf[257..], tokens.len())
            + entropy(&df, df.iter().sum());
        let new = h.bits + estimate as usize + extra;
        if h.literal_only
            || !h.lit.covers(&lf)
            || !h.dist.covers(&df)
            || new + h.lit.widths[256] + (new >> 7) < cost
        {
            finish(out, active);
        } else if cost >= (input.len() + 5) * 8 {
            finish(out, active);
            out.store(input);
            return;
        }
    }
    if active.is_none() {
        let mut header = Bits::default();
        let h = Header::emit(&mut header, &lf, &df, false);
        if h.bits + h.lit.cost(&lf) + h.dist.cost(&df) + extra >= (input.len() + 5) * 8 {
            out.store(input);
            return;
        }
        for b in header.data {
            out.put(b as usize, 8)
        }
        out.put(header.pending, header.n);
        *active = Some(h);
    }
    if let Some(h) = active {
        for token in tokens {
            match *token {
                Token::Literal(b) => h.lit.emit(out, b as usize),
                Token::Match(n, d) => {
                    let a = LENGTH.partition_point(|&x| x <= n) - 1;
                    let b = DIST.partition_point(|&x| x <= d) - 1;
                    h.lit.emit(out, 257 + a);
                    out.put(n - LENGTH[a], len_bits(a));
                    h.dist.emit(out, b);
                    out.put(d - DIST[b], dist_bits(b))
                }
            }
        }
    }
}
pub(super) fn compress(stream: &[u8]) -> Vec<u8> {
    let mut out = Bits::default();
    out.data.extend([0x78, 0x9c]);
    let mut finder = matches::Finder::new();
    let mut active = None;
    for (i, input) in stream.chunks(65535).enumerate() {
        let start = i * 65535;
        if input.len() < 128 {
            literal_block(&mut out, &mut active, input)
        } else {
            let tokens = finder.tokens(&stream[..start + input.len()], start);
            block(&mut out, &mut active, input, &tokens);
        }
    }
    finish(&mut out, &mut active);
    out.put(3, 10);
    out.align();
    let (mut a, mut b) = (1u32, 0u32);
    for &v in stream {
        a = (a + v as u32) % 65521;
        b = (b + a) % 65521
    }
    out.data.extend(((b << 16) | a).to_be_bytes());
    out.data
}
