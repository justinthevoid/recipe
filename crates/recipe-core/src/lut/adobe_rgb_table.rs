use md5::{Digest, Md5};
const ALPHABET: &[u8; 85] =
    b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ.-:+=^!/*?`'|()[]{}@%$#";

pub fn compress_and_encode(samples: &[u8]) -> Result<(String, String), String> {
    if samples.len() != 32 * 32 * 32 * 12 {
        return Err("expected a 32 cubed RGB table".into());
    }
    encode(0., 2., |r, g, b| {
        let pos = ((b * 32 + g) * 32 + r) * 12;
        let mut node = [0; 3];
        for (channel, code) in node.iter_mut().enumerate() {
            let i = pos + channel * 4;
            let v = f32::from_le_bytes(samples[i..i + 4].try_into().map_err(|_| "invalid sample")?)
                as f64;
            if !(0.0..=1.0).contains(&v) {
                return Err(format!(
                    "RGBTable sample ({r},{g},{b}) channel {channel} is not finite SDR [0,1]"
                ));
            }
            *code = (v * 65535. + 0.5).floor() as u16;
        }
        Ok(node)
    })
}

pub(crate) fn fixed_look(nodes: &[[u16; 3]]) -> Result<(String, String), String> {
    if nodes.len() != 32 * 32 * 32 {
        return Err("fixed Look requires a complete 32 cube".into());
    }
    encode(1., 1., |r, g, b| Ok(nodes[(r * 32 + g) * 32 + b]))
}

fn encode(
    min: f64,
    max: f64,
    node: impl Fn(usize, usize, usize) -> Result<[u16; 3], String>,
) -> Result<(String, String), String> {
    let mut stream = Vec::with_capacity(196652);
    for v in [1u32, 1, 3, 32] {
        stream.extend(v.to_le_bytes())
    }
    for r in 0..32 {
        for g in 0..32 {
            for b in 0..32 {
                for (q, coord) in node(r, g, b)?.into_iter().zip([r, g, b]) {
                    let identity = ((coord * 65535 + 16) / 31) as u16;
                    stream.extend(q.wrapping_sub(identity).to_le_bytes());
                }
            }
        }
    }
    for v in [0u32, 1, 0] {
        stream.extend(v.to_le_bytes())
    }
    stream.extend(min.to_le_bytes());
    stream.extend(max.to_le_bytes());
    // Adobe's RGBTable identifier is the MD5 of the uncompressed representation.
    let id = format!("{:X}", Md5::digest(&stream));
    let mut data = (stream.len() as u32).to_le_bytes().to_vec();
    data.extend(super::deflate::compress(&stream));
    // Camera Raw needs complete Base85 words. Only pad the envelope,
    // after the zlib checksum and outside the typed table fingerprint.
    data.resize(data.len().next_multiple_of(4), 0);
    let mut text = String::with_capacity(data.len() / 4 * 5);
    for &bytes in data.as_chunks::<4>().0 {
        let mut word = u32::from_le_bytes(bytes);
        for _ in 0..5 {
            text.push(ALPHABET[(word % 85) as usize] as char);
            word /= 85
        }
    }
    // The table is the only literal attribute value in the XMP writer.
    if text.contains(['"', '<', '&', '\r', '\n', '\t']) {
        return Err("RGBTable contains unsafe XML attribute bytes".into());
    }
    Ok((id, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<u8> {
        (text.as_bytes().chunks(5))
            .flat_map(|digits| {
                let digit = |c| ALPHABET.iter().position(|&a| a == c).unwrap() as u32;
                (digits.iter().rev())
                    .fold(0, |n, &c| n * 85 + digit(c))
                    .to_le_bytes()
            })
            .collect()
    }

    /// Different axes and scales for each channel expose a swapped order.
    fn cube() -> Vec<u8> {
        let mut data = Vec::new();
        for b in 0..32 {
            for g in 0..32 {
                for r in 0..32 {
                    for v in [b as f32, r as f32 * 0.5, g as f32 * 0.25] {
                        data.extend((v / 31.).to_le_bytes())
                    }
                }
            }
        }
        data
    }

    // Ported from internal/lut/adobe_rgb_table_test.go. The sweep compares the
    // compressed text with Go. The stream itself is checked here.
    #[test]
    fn envelope_is_padded_and_named_after_the_stream() {
        let (id, text) = compress_and_encode(&cube()).unwrap();
        assert_eq!(text.len() % 5, 0);
        let data = words(&text);
        let mut stream = Vec::new();
        for v in [1u32, 1, 3, 32] {
            stream.extend(v.to_le_bytes())
        }
        for r in 0..32usize {
            for g in 0..32usize {
                for b in 0..32usize {
                    for (v, at) in [(b as f64, r), (r as f64 * 0.5, g), (g as f64 * 0.25, b)] {
                        let v = (v as f32 / 31.) as f64;
                        let q = (v * 65535. + 0.5).floor() as u16;
                        let identity = ((at * 65535 + 16) / 31) as u16;
                        stream.extend(q.wrapping_sub(identity).to_le_bytes())
                    }
                }
            }
        }
        for v in [0u32, 1, 0] {
            stream.extend(v.to_le_bytes())
        }
        stream.extend(0f64.to_le_bytes());
        stream.extend(2f64.to_le_bytes());
        assert_eq!(data[..4], (stream.len() as u32).to_le_bytes());
        assert_eq!(id, format!("{:X}", Md5::digest(&stream)));
    }

    #[test]
    fn refuse_wrong_sizes_and_samples() {
        let good = cube();
        for bad in [
            &good[..0],
            &good[..good.len() - 1],
            &[&good[..], &[0]].concat(),
        ] {
            assert!(compress_and_encode(bad).is_err())
        }
        for v in [-1., 2., f32::INFINITY, f32::NAN] {
            let mut bad = good.clone();
            // The second sample of texel (1, 1, 0) in Adobe's order.
            bad[(33 * 12 + 4)..][..4].copy_from_slice(&v.to_le_bytes());
            assert_eq!(
                compress_and_encode(&bad).unwrap_err(),
                "RGBTable sample (1,1,0) channel 1 is not finite SDR [0,1]"
            );
        }
        assert!(fixed_look(&[[0; 3]; 10]).is_err());
    }
}
