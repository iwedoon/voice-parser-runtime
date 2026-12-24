//! WAV reading and cutting of long recordings.
use std::ops::Range;

pub const RATE: usize = 16000;

/// Longest piece given to tinyasr. The library itself cuts at 20 s and may lose words when it decodes the rest again.
const MAX_PIECE: usize = 15 * RATE;
/// A piece is not cut before this point: very short pieces are recognised worse.
const MIN_PIECE: usize = 6 * RATE;
/// Length of the quiet window looked for when choosing a cut.
const QUIET: usize = 3 * RATE / 10;
const STEP: usize = RATE / 100;
/// Silence added around a piece: without it the VAD loses the first and last sounds.
const PAD_BEFORE: usize = 3 * RATE / 10;
const PAD_AFTER: usize = 6 * RATE / 10;

/// 16 kHz mono WAV (PCM 16 bit or float 32 bit) to samples in [-1, 1].
pub fn read_wav(b: &[u8]) -> Result<Vec<f32>, String> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let u16_at = |p: &[u8], i: usize| u16::from_le_bytes([p[i], p[i + 1]]);
    let u32_at = |p: &[u8], i: usize| u32::from_le_bytes([p[i], p[i + 1], p[i + 2], p[i + 3]]);
    let mut at = 12;
    let mut format = None;
    while at + 8 <= b.len() {
        let id = &b[at..at + 4];
        let len = u32_at(b, at + 4) as usize;
        let body = &b[at + 8..(at + 8).saturating_add(len).min(b.len())];
        if id == b"fmt " {
            if body.len() < 16 {
                return Err("broken WAV header".into());
            }
            let mut tag = u16_at(body, 0);
            if tag == 0xFFFE && body.len() >= 26 {
                tag = u16_at(body, 24);
            }
            format = Some((tag, u16_at(body, 2), u32_at(body, 4), u16_at(body, 14)));
        } else if id == b"data" {
            return match format {
                Some((1, 1, 16000, 16)) => {
                    Ok(body.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect())
                }
                Some((3, 1, 16000, 32)) => {
                    Ok(body.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
                }
                Some(f) => Err(format!("unsupported WAV format {f:?}, need 16 kHz mono, PCM 16 bit or float 32 bit")),
                None => Err("broken WAV: no fmt chunk".into()),
            };
        }
        at = at.saturating_add(8).saturating_add(len).saturating_add(len & 1);
    }
    Err("broken WAV: no data chunk".into())
}

/// Middle of the quietest window that lies within `range`.
fn quietest(pcm: &[f32], range: Range<usize>) -> usize {
    let mut best = (f64::MAX, range.end);
    let mut at = range.start;
    while at + QUIET <= range.end {
        let energy: f64 = pcm[at..at + QUIET].iter().map(|&x| (x as f64) * (x as f64)).sum();
        if energy < best.0 {
            best = (energy, at + QUIET / 2);
        }
        at += STEP;
    }
    best.1
}

/// Pieces of at most 15 s, one after another without gaps, cut at the quietest place.
pub fn pieces(pcm: &[f32]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = 0;
    while pcm.len() - start > MAX_PIECE {
        let cut = quietest(pcm, start + MIN_PIECE..start + MAX_PIECE);
        out.push(start..cut);
        start = cut;
    }
    if start < pcm.len() {
        out.push(start..pcm.len());
    }
    out
}

pub fn padded(pcm: &[f32]) -> Vec<f32> {
    let mut out = vec![0.0; PAD_BEFORE + pcm.len() + PAD_AFTER];
    out[PAD_BEFORE..PAD_BEFORE + pcm.len()].copy_from_slice(pcm);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(tag: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        b.extend(16u32.to_le_bytes());
        b.extend(tag.to_le_bytes());
        b.extend(channels.to_le_bytes());
        b.extend(rate.to_le_bytes());
        b.extend([0; 6]);
        b.extend(bits.to_le_bytes());
        b.extend(b"data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        b
    }

    #[test]
    fn reads_pcm16() {
        assert_eq!(read_wav(&wav(1, 1, 16000, 16, &[0, 0, 0, 0x40, 0, 0x80])).unwrap(), [0.0, 0.5, -1.0]);
    }

    #[test]
    fn rejects_other_formats_and_garbage() {
        assert!(read_wav(&wav(1, 2, 16000, 16, &[0; 4])).is_err());
        assert!(read_wav(&wav(1, 1, 44100, 16, &[0; 4])).is_err());
        assert!(read_wav(b"RIFF").is_err());
        assert!(read_wav(b"RIFF\0\0\0\0WAVEfmt \xff\xff\xff\xff").is_err());
    }

    #[test]
    fn short_recording_is_one_piece() {
        assert_eq!(pieces(&vec![0.1; MAX_PIECE]), [0..MAX_PIECE]);
        assert!(pieces(&[]).is_empty());
    }

    #[test]
    fn long_recording_is_cut_in_the_pause_without_gaps() {
        let mut pcm = vec![0.3; 40 * RATE];
        pcm[10 * RATE..10 * RATE + RATE / 2].fill(0.0);
        let p = pieces(&pcm);
        assert!((10 * RATE..10 * RATE + RATE / 2).contains(&p[0].end));
        assert_eq!(p[0].start, 0);
        assert_eq!(p.last().unwrap().end, pcm.len());
        assert!(p.windows(2).all(|w| w[0].end == w[1].start));
        assert!(p.iter().all(|r| r.len() <= MAX_PIECE));
    }
}
