//! fixtures/bigint.txt: Python's int for +, −, ×, //, % and str() on random big integers, and the order of the
//! sandpile group for n = 1..14. BigInt and forge::sandpile::group_order must give the same on every line.

use exactfig::bigint::BigInt;
use exactfig::forge::sandpile::group_order;
use exactfig::json::py_int_big;

fn big(s: &str) -> BigInt {
    py_int_big(s).unwrap()
}

#[test]
fn bigint_matches_python_int() {
    let (mut ops, mut orders) = (0, 0);
    for line in include_str!("fixtures/bigint.txt").lines() {
        let f: Vec<&str> = line.split(' ').collect();
        if f[0] == "order" {
            let n: usize = f[1].parse().unwrap();
            assert_eq!(group_order(n).to_string(), f[2], "order of the {n}x{n} sandpile group");
            orders += 1;
            continue;
        }
        let (a, b) = (big(f[0]), big(f[1]));
        // str() round trip
        assert_eq!(a.to_string(), f[0]);
        assert_eq!(a.add(&b).to_string(), f[2], "{} + {}", f[0], f[1]);
        assert_eq!(a.sub(&b).to_string(), f[3], "{} - {}", f[0], f[1]);
        assert_eq!(a.mul(&b).to_string(), f[4], "{} * {}", f[0], f[1]);
        let (q, r) = a.divmod_floor(&b);
        assert_eq!(q.to_string(), f[5], "{} // {}", f[0], f[1]);
        assert_eq!(r.to_string(), f[6], "{} % {}", f[0], f[1]);
        // a <=> b is the sign of a − b in Python's result
        let want = match f[3] {
            "0" => std::cmp::Ordering::Equal,
            d if d.starts_with('-') => std::cmp::Ordering::Less,
            _ => std::cmp::Ordering::Greater,
        };
        assert_eq!(a.cmp(&b), want, "{} <=> {}", f[0], f[1]);
        ops += 1;
    }
    assert_eq!((ops, orders), (2000, 14));
}

#[test]
fn ordering_and_parsing_edges() {
    assert!(big("-5") < big("3") && big("-5") < big("-4") && big("10") > big("9"));
    assert_eq!(big(" -0 ").to_string(), "0");
    assert_eq!(big("+0_0_7").to_string(), "7");
    assert_eq!(BigInt::from_i64(i64::MIN).to_string(), i64::MIN.to_string());
    assert!(py_int_big("1__0").is_err() && py_int_big("").is_err() && py_int_big("\x1c3").is_err());
}
