//! The generators against Python: every recipe in the render fixtures (written by make_render_fixture.py and
//! make_open_fixture.py) must give the content hash of the pixels, or of the piece, that Python gave, or Python's message:
//! the checks of the data (witnesses, certificates, circuits, proofs, claims) included. The recipes read fixtures/data,
//! pinned by SHA-256. One test per fixture, so that they run at the same time.

mod common;

use exactfig::bigint::BigInt;
use exactfig::forge::descent::selmer_bound;

/// `name: fixture, recipes, those that draw at least, [what some of these must hold, how many]…`
macro_rules! fixtures {
    ($($test:ident: $file:literal, $count:literal, $least:literal $(, [$any:expr, $some:literal])*;)*) => {
        $(#[test]
        fn $test() {
            let drew = common::recipes_match(include_str!(concat!("fixtures/", $file)), $count);
            assert!(drew.len() >= $least, "only {} recipes drew", drew.len());
            $(let some = drew.iter().filter(|r| $any.iter().any(|s: &&str| r.contains(s))).count();
            assert!(some >= $some, "only {some} with {:?}", $any);)*
        })*
    };
}

fixtures! {
    boards: "render_boards.txt", 400, 70;
    bounds: "render_bounds.txt", 300, 40;
    circuits: "render_circuit.txt", 300, 85;
    circuit_refutations: "render_circuit_refutation.txt", 300, 60;
    grids_and_points: "render_data.txt", 140, 70;
    enclosures: "render_enclosures.txt", 300, 30;
    images: "render_image.txt", 300, 150;
    instances: "render_instances.txt", 300, 90;
    layers: "render_layers.txt", 320, 200;
    pieces: "render_music.txt", 401, 200;
    ranks: "render_rank.txt", 600, 50, [["e-two", "e-gal"], 15];
    refutations: "render_refutation.txt", 300, 60;
    sequences: "render_seq.txt", 400, 70, [["\"data.bits\""], 15];
    triangles_and_colorings: "render_tricol.txt", 400, 60, [["\"data.triangle\""], 20];
    tables_and_bytes: "render_table.txt", 406, 170, [["\"data.table\""], 100], [["\"data.bytes\""], 50],
        [["\"exact\":true"], 4], [["\"data.field\""], 12];
}

#[test]
fn descent_bounds() {
    let mut n = 0;
    for line in include_str!("fixtures/descent.txt").lines() {
        let (v, want) = line.split_once(' ').unwrap();
        let got = match selmer_bound(&BigInt::from_i64(v.parse().unwrap())) {
            Ok(b) => b.to_string(),
            Err(e) => format!("err:{e}"),
        };
        assert_eq!(got, want, "n = {v}");
        n += 1;
    }
    assert_eq!(n, 3061);
}
