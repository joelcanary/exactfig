//! Standard MIDI File writer, as `exactfig/music/smf.py` writes it: type 1, a conductor track and one track per
//! instrument, no timestamps and no host data, so the same notes always give the same bytes. Every track ends exactly
//! on the loop tick, so a player repeats the file without a seam.

/// Ticks per quarter note.
pub const TPB: u16 = 480;

/// One instrument: `notes` are `(tick, duration, note, velocity)`; `program` is `None` on the drum channel.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub name: String,
    pub channel: i64,
    pub program: Option<i64>,
    pub volume: i64,
    pub pan: i64,
    pub notes: Vec<(i64, i64, i64, i64)>,
}

fn varlen(v: i64) -> Vec<u8> {
    assert!(v >= 0, "MIDI delta time below zero");
    let mut v = v as u64;
    let mut out = vec![(v & 0x7F) as u8];
    v >>= 7;
    while v != 0 {
        out.push(((v & 0x7F) | 0x80) as u8);
        v >>= 7;
    }
    out.reverse();
    out
}

fn meta(kind: u8, data: &[u8]) -> Vec<u8> {
    let mut out = vec![0xFF, kind];
    out.extend(varlen(data.len() as i64));
    out.extend_from_slice(data);
    out
}

/// One byte per character, `?` for every character the encoding lacks (`str.encode(…, "replace")`).
fn encode_replace(text: &str, max: u32) -> Vec<u8> {
    text.chars()
        .map(|c| if (c as u32) <= max { c as u8 } else { b'?' })
        .collect()
}

fn track(mut events: Vec<(i64, i64, Vec<u8>)>, end_tick: i64) -> Vec<u8> {
    events.sort_by_key(|e| (e.0, e.1)); // stable, as Python's sorted
    let (mut out, mut last) = (Vec::new(), 0i64);
    for (tick, _, data) in &events {
        out.extend(varlen(tick - last));
        out.extend_from_slice(data);
        last = *tick;
    }
    out.extend(varlen((end_tick - last).max(0)));
    out.extend_from_slice(&[0xFF, 0x2F, 0x00]);
    let mut chunk = b"MTrk".to_vec();
    chunk.extend_from_slice(&(out.len() as u32).to_be_bytes());
    chunk.extend(out);
    chunk
}

/// Python's `round()` of a float to an integer: halves go to the even neighbour.
fn round_half_even(x: f64) -> i64 {
    let f = x.floor();
    let d = x - f;
    let r = if d > 0.5 || (d == 0.5 && (f as i64) % 2 != 0) {
        f + 1.0
    } else {
        f
    };
    r as i64
}

/// The file: one tempo and one time signature (a seamless loop). `copyright` empty = no copyright meta.
#[allow(clippy::too_many_arguments)]
pub fn encode(
    title: &str,
    text: &str,
    bpm: i64,
    beats_per_bar: i64,
    beat_unit: i64,
    length_ticks: i64,
    tracks: &[Track],
    copyright: &str,
) -> Result<Vec<u8>, String> {
    let us = round_half_even(60_000_000.0 / bpm as f64);
    if !(0..1 << 24).contains(&us) {
        return Err("int too big to convert".into());
    }
    let denom_pow: u8 = match beat_unit {
        2 => 1,
        4 => 2,
        8 => 3,
        _ => return Err(format!("beat unit {beat_unit}")),
    };
    let mut cond = Vec::new();
    if !copyright.is_empty() {
        cond.push((0, -1, meta(0x02, &encode_replace(copyright, 0xFF))));
    }
    cond.push((0, 0, meta(0x03, &encode_replace(title, 0x7F))));
    cond.push((0, 0, meta(0x01, &encode_replace(text, 0x7F))));
    cond.push((0, 1, meta(0x58, &[beats_per_bar as u8, denom_pow, 24, 8])));
    cond.push((0, 2, meta(0x51, &(us as u32).to_be_bytes()[1..])));
    let mut chunks = vec![track(cond, length_ticks)];
    for t in tracks {
        let ch = (t.channel & 15) as u8;
        let mut ev = vec![
            (0, 0, meta(0x03, &encode_replace(&t.name, 0x7F))),
            (0, 1, vec![0xB0 | ch, 7, t.volume.clamp(0, 127) as u8]),
            (0, 1, vec![0xB0 | ch, 10, t.pan.clamp(0, 127) as u8]),
        ];
        if let Some(p) = t.program {
            ev.push((0, 2, vec![0xC0 | ch, (p & 127) as u8]));
        }
        for &(tick, dur, note, vel) in &t.notes {
            let end = length_ticks.min(tick + dur.max(1));
            if tick >= length_ticks || end <= tick {
                continue;
            }
            ev.push((tick, 4, vec![0x90 | ch, (note & 127) as u8, vel.clamp(1, 127) as u8]));
            ev.push((end, 3, vec![0x80 | ch, (note & 127) as u8, 0]));
        }
        chunks.push(track(ev, length_ticks));
    }
    let mut out = b"MThd".to_vec();
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&(chunks.len() as u16).to_be_bytes());
    out.extend_from_slice(&TPB.to_be_bytes());
    for c in chunks {
        out.extend(c);
    }
    Ok(out)
}
