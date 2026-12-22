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
                return Err("invalid SDR sample".into());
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
