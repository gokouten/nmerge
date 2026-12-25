//! 二进制比较和按块存放的字节。

use nmerge_core::{ByteComparison, Bytes, Odd, Side};
use proptest::prelude::*;

fn compare(all: &[&[u8]]) -> ByteComparison {
    let all: Vec<Bytes> = all.iter().map(|b| Bytes::from(*b)).collect();
    ByteComparison::new(&all.iter().collect::<Vec<_>>())
}

#[test]
fn neighbouring_bytes_make_one_difference() {
    let c = compare(&[b"abcdefgh", b"aXYdefgZ!"]);
    assert_eq!(c.ranges, [1..3, 7..9]);
    assert_eq!((c.within(0..1), c.within(2..8), c.within(9..20)), (0..0, 0..2, 2..2));
}

#[test]
fn three_way_names_the_odd_one() {
    // 左、右、中。
    let c = compare(&[b"Xbc_e_1", b"abY_e_2", b"abc_Z_3"]);
    assert_eq!(c.odds, [Odd::One(Side::Left), Odd::One(Side::Right), Odd::One(Side::Middle), Odd::All]);
}

#[test]
fn finds_both_ways() {
    let b = Bytes::from(&b"abcabc"[..]);
    assert_eq!([b.find(b"bc", 0, true), b.find(b"bc", 2, true), b.find(b"bc", 4, false), b.find(b"x", 0, true)], [Some(1), Some(4), Some(1), None]);
}

/// 长到跨过几块的内容，只有少数几处不同。
fn long() -> impl Strategy<Value = Vec<u8>> {
    (0..200_000_usize, prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 0..6)).prop_map(|(len, marks)| {
        let mut all: Vec<u8> = (0..len).map(|i| (i / 7) as u8).collect();
        for (at, byte) in marks {
            if len > 0 {
                all[at.index(len)] = byte;
            }
        }
        all
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn splicing_matches_a_vec(old in long(), new in prop::collection::vec(any::<u8>(), 0..70_000), a in any::<prop::sample::Index>(), b in any::<prop::sample::Index>()) {
        let (a, b) = (a.index(old.len() + 1), b.index(old.len() + 1));
        let range = a.min(b)..a.max(b);
        let mut bytes = Bytes::from(&old[..]);
        bytes.splice(range.clone(), &new);
        let mut wanted = old;
        wanted.splice(range, new);
        prop_assert_eq!(&bytes, &Bytes::from(&wanted[..]));
        prop_assert_eq!(bytes.slice(0..usize::MAX), wanted);
    }

    #[test]
    fn copying_everything_makes_them_equal(left in long(), right in long()) {
        let (l, r) = (Bytes::from(&left[..]), Bytes::from(&right[..]));
        let c = ByteComparison::new(&[&l, &r]);
        let all: Vec<usize> = (0..c.ranges.len()).collect();
        prop_assert_eq!(c.copy(&all, &l, &r), l.clone());
        prop_assert_eq!(c.copy(&all, &r, &l), r);
    }
}
