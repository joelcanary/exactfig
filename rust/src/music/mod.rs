//! music.piece: from a mathematical sequence to a looping piece as Standard MIDI bytes, as `exactfig/music/` does it:
//! [`sources`] give the structural notes, [`theory`] harmonises them and leads the voices, [`composer`] writes the
//! layers, [`smf`] the file.

pub mod composer;
pub mod smf;
pub mod sources;
pub mod theory;

use crate::json::py_str_repr;
use crate::registry::Params;

/// The generator music.piece (`music/generator.py`): compose from the chosen sequence and return the file's bytes.
pub fn piece(seed: &str, params: &Params) -> Result<Vec<u8>, String> {
    let kind = params.str("kind");
    let ens = params.str("ensemble");
    if kind == "night" && composer::ensemble(ens).is_some_and(|e| e.night.is_none()) {
        return Err(format!(
            "ensemble {} has no night voicing: use kind 'day' or 'combat'",
            py_str_repr(ens)
        ));
    }
    let source = params.str("source");
    let args = sources::check_args(source, params.get("args"))?;
    let text = params.str("text");
    let spec = composer::Spec {
        seed: seed.to_string(),
        title: params.str("title").to_string(),
        math: if text.is_empty() {
            format!("{source} (exactfig)")
        } else {
            text.to_string()
        },
        source: source.to_string(),
        args,
        mode: params.str("mode").to_string(),
        tonic: params.int("tonic"),
        bpm: params.int("bpm"),
        meter: params.str("meter").to_string(),
        bars: params.int("bars") as usize,
        ensemble: ens.to_string(),
        density: params.str("density").to_string(),
        lush: params.bool("lush"),
        perc: params.str("perc").to_string(),
    };
    let c = composer::compose(&spec, kind)?;
    smf::encode(
        &c.title,
        &c.text,
        c.bpm,
        c.beats_per_bar,
        c.beat_unit,
        c.length_ticks,
        &c.tracks,
        params.str("copyright"),
    )
}
