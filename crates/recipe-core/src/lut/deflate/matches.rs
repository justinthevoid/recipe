// Copyright 2026 The Go Authors. All rights reserved.
// Adapted from compress/flate/level6.go and deflatefast.go. See GO-LICENSE.
use super::Token;

const WINDOW: usize = 32768;
pub(super) struct Finder {
    short: Vec<usize>,
    long: Vec<[usize; 2]>,
}
fn hashes(src: &[u8], i: usize) -> (usize, usize) {
    let mut word = [0; 8];
    word[..7].copy_from_slice(&src[i..i + 7]);
    let v = u64::from_le_bytes(word);
    (
        ((v as u32).wrapping_mul(2654435761) >> 17) as usize,
        ((v << 8).wrapping_mul(58295818150454627) >> 49) as usize,
    )
}
fn length(src: &[u8], i: usize, j: usize) -> usize {
    src[i..]
        .iter()
        .zip(&src[j..])
        .take_while(|(a, b)| a == b)
        .count()
}
impl Finder {
    pub(super) fn new() -> Self {
        Self {
            short: vec![usize::MAX; WINDOW],
            long: vec![[usize::MAX; 2]; WINDOW],
        }
    }
    fn insert(&mut self, src: &[u8], i: usize, short: bool) -> (usize, [usize; 2]) {
        let (a, b) = hashes(src, i);
        let old = (self.short[a], self.long[b]);
        if short {
            self.short[a] = i
        }
        self.long[b] = [i, old.1[0]];
        old
    }
    // The RGBTable stream fits in the Go encoder's history buffer. Use
    // absolute positions across its three full blocks and short tail.
    pub(super) fn tokens(&mut self, src: &[u8], start: usize) -> Vec<Token> {
        let limit = src.len() - 11;
        let mut out = vec![];
        let mut emit = start;
        let mut s = start;
        let mut repeat = 1;
        let matches =
            |i: usize, j: usize| j < i && i - j < WINDOW && src[i..i + 4] == src[j..j + 4];
        while s < limit {
            let next = s + 1 + ((s - emit) >> 7);
            if next > limit {
                break;
            }
            let (short, long) = self.insert(src, s, true);
            let mut t;
            let mut len;
            if let Some(pos) = long.into_iter().find(|&j| matches(s, j)) {
                self.insert(src, next, true);
                t = pos;
                len = length(src, s, t);
                if pos == long[0]
                    && matches(s, long[1])
                    && length(src, s, long[1]).min(258) > len.min(258)
                {
                    t = long[1];
                    len = length(src, s, t)
                }
            } else if matches(s, short) {
                t = short;
                len = length(src, s, t);
                let (_, candidates) = self.insert(src, next, true);
                let prev = s + 1 - repeat;
                if matches(s + 1, prev) && length(src, s + 1, prev).min(258) > len.min(258) {
                    s += 1;
                    t = prev;
                    len = length(src, s, t)
                } else {
                    for j in candidates {
                        if matches(next, j) && length(src, next, j).min(258) > len.min(258) {
                            s = next;
                            t = j;
                            len = length(src, s, t)
                        }
                    }
                }
            } else {
                s = next;
                continue;
            }
            // A long match at the end may extend farther if we skip two bytes.
            if s + len < limit {
                let candidates = self.long[hashes(src, s + len).1];
                let shifted = s + 2;
                for j in candidates {
                    if j == usize::MAX || s + len >= j + WINDOW {
                        break;
                    }
                    if let Some(at) = (j + 2).checked_sub(len)
                        && at < shifted
                    {
                        let n = length(src, shifted, at);
                        if n > len {
                            len = n;
                            t = at;
                            s = shifted
                        }
                    }
                }
            }
            while t > 0 && s > emit && src[t - 1] == src[s - 1] {
                s -= 1;
                t -= 1;
                len += 1
            }
            out.extend(src[emit..s].iter().copied().map(Token::Literal));
            repeat = s - t;
            s += len;
            while len > 0 {
                let take = match len {
                    259..=261 => 255,
                    _ => len.min(258),
                };
                out.push(Token::Match(take, repeat));
                len -= take;
            }
            emit = s;
            s = s.max(next + 1);
            if s >= limit {
                for i in (next + 1..src.len() - 8).step_by(2) {
                    self.insert(src, i, true);
                }
                break;
            }
            for i in (next + 1..s - 1).step_by(2) {
                self.insert(src, i, true);
                self.insert(src, i + 1, false);
            }
        }
        if !out.is_empty() {
            out.extend(src[emit..].iter().copied().map(Token::Literal))
        }
        out
    }
}
