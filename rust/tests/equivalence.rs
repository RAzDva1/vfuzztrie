//! Equivalence check: the pure-Rust core produces the same results as the
//! Python binding on the same serialized trie (bincode produced by Python's
//! `PrefixSearch.to_bytes()`).

use vfuzztrie::{fuzzy_match, fuzzy_match_video, Trie};

const UUID_BYTES_HEX: &str = "170001020405070808090a0a0b0d0e0e0f101112131415161700d18dd0b4d0b5d181d0bed0bdd181d0bed0bdd0b8d181d0bed0bdd181d0bed0bd20d0bfd0b5d180d0b5d1861601020a030407050608090b0e0c0d0f10111213141516170123050002030104050a080705050123050002030104050a080705050123050002030104050a080705050111030301040307050501110303010403070505010501010105010501010105010c020304020705010c0203040207050107010301070112020002020a080112020002020a08010a0100010a010a0100010a01080102010801080102010801080102010801080102010801080102010801080102010801080102010801080102010801080102010805123e4567e89b12d3a456426614174000123e4567e89b12d3a456426614174001123e4567e89b12d3a456426614174002123e4567e89b12d3a456426614174003123e4567e89b12d3a4564266141740040000170000000000000100010100000001000000000000000001";

fn decode_hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn trie() -> Trie {
    let bytes = decode_hex(UUID_BYTES_HEX);
    let (trie, _): (Trie, usize) =
        bincode::decode_from_slice(&bytes, bincode::config::standard()).unwrap();
    trie
}

fn sorted_video(v: Vec<(String, f64)>) -> Vec<(String, f64)> {
    let mut v = v;
    v.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.partial_cmp(&b.1).unwrap()));
    v
}

#[test]
fn rust_matches_python_video_edesson() {
    let t = trie();
    let got = sorted_video(fuzzy_match_video(&t, "эдессон", 1, None, None, None));
    let expected = vec![
        ("123e4567-e89b-12d3-a456-426614174001".to_string(), 0.02772643253234751),
        ("123e4567-e89b-12d3-a456-426614174003".to_string(), 0.944547134935305),
        ("123e4567-e89b-12d3-a456-426614174004".to_string(), 0.02772643253234751),
    ];
    assert_eq!(got, expected);
}

#[test]
fn rust_matches_python_video_edison() {
    let t = trie();
    let got = sorted_video(fuzzy_match_video(&t, "эдисон", 1, None, None, None));
    let expected = vec![
        ("123e4567-e89b-12d3-a456-426614174000".to_string(), 0.9795918367346939),
        ("123e4567-e89b-12d3-a456-426614174001".to_string(), 0.020408163265306124),
    ];
    assert_eq!(got, expected);
}

#[test]
fn rust_matches_python_video_idison() {
    let t = trie();
    let got = sorted_video(fuzzy_match_video(&t, "идисон", 1, None, None, None));
    let expected = vec![("123e4567-e89b-12d3-a456-426614174000".to_string(), 1.0)];
    assert_eq!(got, expected);
}

#[test]
fn rust_matches_python_fuzzy() {
    let t = trie();
    let matches = fuzzy_match(&t, "эдессон", 1, None);
    let mut got: Vec<(String, i32, u32)> = matches
        .into_iter()
        .map(|m| (m.prefix, t.terminals[m.node_id] as i32, m.distance))
        .collect();
    got.sort();
    let expected = vec![
        ("эдесон".to_string(), 1, 1),
        ("эдессо".to_string(), 1, 1),
        ("эдессон".to_string(), 1, 0),
    ];
    assert_eq!(got, expected);
}
