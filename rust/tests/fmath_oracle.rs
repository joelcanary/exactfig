//! Every line of tests/fixtures/fmath.txt (written by the Python package, see make_fmath_fixture.py) must give the
//! same bits in Rust. A NaN result only has to be a NaN: no pixel depends on a NaN's payload.

use exactfig::fmath as fm;

fn f(h: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(h, 16).expect("hex bits"))
}

#[test]
fn rust_fmath_matches_python_bit_for_bit() {
    let text = include_str!("fixtures/fmath.txt");
    let (mut cases, mut bad) = (0, Vec::new());
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let (lhs, want) = line.split_once(" -> ").expect("'->' in every line");
        let mut it = lhs.split(' ');
        let name = it.next().unwrap();
        let args: Vec<f64> = it.map(f).collect();
        let got: Result<f64, fm::DomainError> = match (name, args.as_slice()) {
            ("sin", [x]) => fm::sin(*x),
            ("cos", [x]) => fm::cos(*x),
            ("atan", [x]) => Ok(fm::atan(*x)),
            ("exp", [x]) => Ok(fm::exp(*x)),
            ("log", [x]) => fm::log(*x),
            ("log2", [x]) => fm::log2(*x),
            ("cbrt", [x]) => fm::cbrt(*x),
            ("radians", [x]) => Ok(fm::radians(*x)),
            ("atan2", [y, x]) => Ok(fm::atan2(*y, *x)),
            ("hypot", [x, y]) => Ok(fm::hypot(*x, *y)),
            ("pow", [x, y]) => fm::pow(*x, *y),
            _ => panic!("unknown case: {line}"),
        };
        cases += 1;
        let ok = match (want, &got) {
            ("error", Err(_)) => true,
            ("error", Ok(_)) | (_, Err(_)) => false,
            (w, Ok(v)) => {
                let e = f(w);
                if e.is_nan() {
                    v.is_nan()
                } else {
                    v.to_bits() == e.to_bits()
                }
            }
        };
        if !ok {
            bad.push(format!(
                "{line}   rust: {:?}",
                got.map(|v| format!("{:016x}", v.to_bits()))
            ));
        }
    }
    assert!(cases > 5000, "the fixture has {cases} cases");
    assert!(
        bad.is_empty(),
        "{} of {cases} cases differ:\n{}",
        bad.len(),
        bad[..bad.len().min(20)].join("\n")
    );
}

#[test]
fn frexp_and_scalbn_are_exact() {
    assert_eq!(fm::frexp(8.0), (0.5, 4));
    assert_eq!(fm::frexp(-0.75), (-0.75, 0));
    assert_eq!(fm::frexp(5e-324), (0.5, -1073));
    assert_eq!(fm::scalbn(1.0, -1074).to_bits(), 1); // the smallest subnormal
    assert_eq!(fm::scalbn(1.5, -1074).to_bits(), 2); // 1.5 ulp rounds to even: 2
    assert_eq!(fm::scalbn(1.0, 1024), f64::INFINITY);
    assert_eq!(fm::scalbn(0.75, 2), 3.0);
}

#[test]
fn repr_is_pythons_on_exact_ties() {
    // Each of the first seven lies exactly halfway between two shortest decimals; Python takes the even last digit.
    // Printed by Python 3.12 and 3.14; the shortest form of Rust took the odd one in the first four.
    let cases = [
        ("430e1c6d958d7b72", "1059438285926254.2"),
        ("4319ef76ac40c743", "1825041848218064.8"),
        ("431bfaf75c2083fb", "1968941170172158.8"),
        ("431efcfe7194e4e3", "2180604764698936.8"),
        ("43176c8254c66175", "1648307872045149.2"),
        ("4318f105ac35526d", "1755101526840475.2"),
        ("431fd8be43064b3d", "2241008989475535.2"),
        ("3f20624dd2f1a9fc", "0.000125"),
        ("44b52d02c7e14af6", "1e+23"),
        ("7e41eb2d66005835", "1.5e+300"),
        ("0000000000000001", "5e-324"),
        ("8000000000000000", "-0.0"),
        ("4340000000000000", "9007199254740992.0"),
    ];
    for (h, want) in cases {
        assert_eq!(fm::py_repr(f(h)), want, "{}", h);
    }
}
