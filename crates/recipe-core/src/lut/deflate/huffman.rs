// Copyright 2009 The Go Authors. All rights reserved.
// Based on compress/flate/huffman_code.go. See GO-LICENSE.
use super::Bits;
pub(super) struct Tree {
    pub widths: Vec<usize>,
    codes: Vec<usize>,
}
impl Tree {
    pub fn build(freq: &[usize], limit: usize) -> Self {
        // Binary package-merge. Prefer pairs over individual symbols on a
        // frequency tie, then assign shorter codes to higher symbol numbers.
        let mut leaves: Vec<_> = freq
            .iter()
            .copied()
            .enumerate()
            .filter(|&(_, n)| n > 0)
            .map(|(i, n)| (n, i))
            .collect();
        leaves.sort_unstable();
        let mut widths = vec![0; freq.len()];
        if leaves.len() <= 2 {
            for (_, i) in leaves {
                widths[i] = 1
            }
        } else {
            let mut layers = vec![leaves.clone()];
            for level in 1..limit.min(leaves.len() - 1) {
                let pairs = layers[level - 1]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|[a, b]| (a.0 + b.0, usize::MAX));
                let mut layer: Vec<_> = pairs.chain(leaves.iter().copied()).collect();
                layer.sort_by_key(|v| v.0);
                layers.push(layer);
            }
            let mut count = 2 * leaves.len() - 2;
            for level in layers.iter().rev() {
                let mut pairs = 0;
                for &(_, symbol) in &level[..count] {
                    if symbol == usize::MAX {
                        pairs += 1
                    } else {
                        widths[symbol] += 1
                    }
                }
                count = pairs * 2;
            }
        }
        Self::canonical(widths)
    }
    fn canonical(widths: Vec<usize>) -> Self {
        let mut codes = vec![0; widths.len()];
        let mut next = 0usize;
        for n in 1..=15 {
            next <<= 1;
            for (i, &w) in widths.iter().enumerate() {
                if n == w {
                    codes[i] = next.reverse_bits() >> (usize::BITS as usize - n);
                    next += 1
                }
            }
        }
        Self { widths, codes }
    }
    pub fn emit(&self, out: &mut Bits, symbol: usize) {
        out.put(self.codes[symbol], self.widths[symbol])
    }
    pub fn cost(&self, freq: &[usize]) -> usize {
        self.widths.iter().zip(freq).map(|(a, b)| a * b).sum()
    }
    pub fn covers(&self, freq: &[usize]) -> bool {
        self.widths
            .iter()
            .zip(freq)
            .all(|(&w, &n)| w != 0 || n == 0)
    }
}

const ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];
pub(super) struct Header {
    pub lit: Tree,
    pub dist: Tree,
    pub bits: usize,
    pub literal_only: bool,
}
impl Header {
    pub fn emit(out: &mut Bits, lf: &[usize], df: &[usize], literal_only: bool) -> Self {
        let lit = Tree::build(lf, 15);
        let dist = Tree::build(df, 15);
        let nl = lf.iter().rposition(|&v| v != 0).unwrap_or(256) + 1;
        let nd = df.iter().rposition(|&v| v != 0).unwrap_or(0) + 1;
        let widths = [&lit.widths[..nl], &dist.widths[..nd]].concat();
        let mut runs = vec![];
        for group in widths.chunk_by(|a, b| a == b) {
            let w = group[0];
            let mut n = group.len();
            if w == 0 {
                while n >= 11 {
                    let k = n.min(138);
                    runs.push((18, k - 11, 7));
                    n -= k
                }
                if n >= 3 {
                    runs.push((17, n - 3, 3));
                    n = 0
                }
            } else {
                runs.push((w, 0, 0));
                n -= 1;
                while n >= 3 {
                    let k = n.min(6);
                    runs.push((16, k - 3, 2));
                    n -= k
                }
            }
            runs.extend(std::iter::repeat_n((w, 0, 0), n));
        }
        let mut f = [0; 19];
        for &(i, _, _) in &runs {
            f[i] += 1
        }
        let codes = Tree::build(&f, 7);
        let count = (ORDER.iter().rposition(|&i| f[i] != 0).unwrap_or(0) + 1).max(4);
        let start = out.len();
        out.put(4, 3);
        out.put(nl - 257, 5);
        out.put(nd - 1, 5);
        out.put(count - 4, 4);
        for &i in &ORDER[..count] {
            out.put(codes.widths[i], 3)
        }
        for (i, v, n) in runs {
            codes.emit(out, i);
            out.put(v, n)
        }
        Self {
            lit,
            dist,
            bits: out.len() - start,
            literal_only,
        }
    }
}
