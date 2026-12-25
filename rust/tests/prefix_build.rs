use vfuzztrie::{fuzzy_match_video, Trie};

const VIDEO_HIGH: [u8; 16] = [
    0x22, 0x22, 0x22, 0x22, 0x22, 0x22, 0x22, 0x22, 0x22, 0x22, 0x22, 0x22, 0x22, 0x22, 0x22, 0x22,
];
const VIDEO_LOW: [u8; 16] = [
    0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
];

fn rows() -> Vec<(String, Vec<u8>, u32)> {
    vec![
        ("кот".to_string(), VIDEO_LOW.to_vec(), 1),
        ("кот".to_string(), VIDEO_HIGH.to_vec(), 9),
    ]
}

#[test]
fn from_rows_ranks_higher_count_first() {
    let trie = Trie::from_rows(rows(), 25).expect("rows");
    let hits = fuzzy_match_video(&trie, "кот", 1, None, None, None);
    assert_eq!(hits[0].0, "22222222-2222-2222-2222-222222222222");
    assert_eq!(hits[1].0, "11111111-1111-1111-1111-111111111111");
}

#[test]
fn bytes_round_trip_keeps_search() {
    let built = Trie::from_rows(rows(), 25).expect("rows");
    let restored = Trie::from_bytes(&built.to_bytes().expect("encode")).expect("decode");
    assert_eq!(
        fuzzy_match_video(&restored, "кот", 1, None, None, None),
        fuzzy_match_video(&built, "кот", 1, None, None, None)
    );
}

#[test]
fn from_keys_keeps_custom_prefix_size() {
    let trie = Trie::from_keys(
        vec![("ко".to_string(), 13, vec![VIDEO_HIGH.to_vec()], vec![10])],
        25,
    )
    .expect("keys");
    let hits = fuzzy_match_video(&trie, "ко", 1, None, None, None);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].0, "22222222-2222-2222-2222-222222222222");
}

#[test]
fn empty_rows_are_rejected() {
    let err = Trie::from_rows(Vec::new(), 25).expect_err("empty");
    assert!(err.contains("empty"));
}

#[test]
fn mixed_id_widths_are_rejected() {
    let err = Trie::from_rows(
        vec![
            ("кот".to_string(), VIDEO_LOW.to_vec(), 1),
            ("кот".to_string(), vec![1, 2, 3, 4], 1),
        ],
        25,
    )
    .expect_err("mixed ids");
    assert!(err.contains("16 bytes") || err.contains("4 bytes"));
}

#[test]
fn trailing_bytes_are_rejected() {
    let mut bytes = Trie::from_rows(rows(), 25)
        .expect("rows")
        .to_bytes()
        .expect("encode");
    bytes.push(0);
    let err = Trie::from_bytes(&bytes).expect_err("trailing");
    assert!(err.contains("trailing"));
}
