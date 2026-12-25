use vfuzztrie::{Row, RowSearch};

fn row(uuid: &str, content_id: &str, text: &str, counter: i64, keys: &[&str]) -> Row {
    Row {
        uuid: uuid.to_string(),
        content_id: content_id.to_string(),
        text: text.to_string(),
        counter,
        keys: keys.iter().map(|key| (*key).to_string()).collect(),
    }
}

fn index(rows: Vec<Row>) -> RowSearch {
    RowSearch::from_rows(rows).expect("prepared rows")
}

#[test]
fn exact_prefix_returns_the_row() {
    let hits = index(vec![row("u1", "c1", "беременна", 10, &["беременна"])]).search("бере", 10, 1);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].content_id, "c1");
    assert_eq!(hits[0].text, "беременна");
    assert_eq!(hits[0].counter, 10);
}

#[test]
fn second_key_finds_the_same_row() {
    let hits = index(vec![row("u1", "c1", "hello", 7, &["hello", "руддщ"])]).search("рудд", 10, 1);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].content_id, "c1");
    assert_eq!(hits[0].text, "hello");
}

#[test]
fn higher_counter_ranks_first() {
    let hits = index(vec![
        row("u-high", "c-high", "мама мыла", 50, &["мама мыла"]),
        row("u-low", "c-low", "мама мыла", 1, &["мама мыла"]),
    ])
    .search("мама", 10, 1);
    assert_eq!(
        hits.iter()
            .map(|hit| hit.content_id.as_str())
            .collect::<Vec<_>>(),
        vec!["c-high", "c-low"]
    );
}

#[test]
fn one_edit_finds_near_prefix() {
    let hits =
        index(vec![row("u1", "c1", "беременна", 10, &["беременна"])]).search("беремена", 10, 1);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].content_id, "c1");
}

#[test]
fn zero_distance_rejects_near_prefix() {
    let hits =
        index(vec![row("u1", "c1", "беременна", 10, &["беременна"])]).search("беремена", 10, 0);
    assert!(hits.is_empty());
}

#[test]
fn two_edits_find_farther_prefix() {
    let hits =
        index(vec![row("u1", "c1", "беременна", 10, &["беременна"])]).search("бермена", 10, 1);
    assert!(hits.is_empty());
    let hits =
        index(vec![row("u1", "c1", "беременна", 10, &["беременна"])]).search("бермена", 10, 2);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].content_id, "c1");
}

#[test]
fn short_prefix_uses_exact_match_only() {
    let hits = index(vec![row("u1", "c1", "мама", 10, &["мама"])]).search("н", 10, 2);
    assert!(hits.is_empty());
}

#[test]
fn bytes_round_trip_keeps_hits() {
    let built = index(vec![
        row("u1", "c1", "беременна", 10, &["беременна"]),
        row("u2", "c2", "hello", 7, &["hello", "руддщ"]),
    ]);
    let restored = RowSearch::from_bytes(&built.to_bytes().expect("encode")).expect("decode");
    for query in ["бере", "рудд"] {
        assert_eq!(
            restored
                .search(query, 10, 1)
                .iter()
                .map(|hit| (&hit.uuid, &hit.content_id, &hit.text, hit.counter))
                .collect::<Vec<_>>(),
            built
                .search(query, 10, 1)
                .iter()
                .map(|hit| (&hit.uuid, &hit.content_id, &hit.text, hit.counter))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn empty_corpus_is_rejected() {
    let err = RowSearch::from_rows(Vec::new()).expect_err("empty corpus");
    assert!(err.contains("empty"), "{err}");
}

#[test]
fn empty_text_is_rejected() {
    let err = RowSearch::from_rows(vec![row("u1", "c1", "", 1, &["мама"])]).expect_err("empty text");
    assert!(err.contains("empty"), "{err}");
}

#[test]
fn empty_keys_are_rejected() {
    let err = RowSearch::from_rows(vec![row("u1", "c1", "мама", 1, &[])]).expect_err("empty keys");
    assert!(err.contains("keys"), "{err}");
}

#[test]
fn duplicate_uuid_is_rejected() {
    let err = RowSearch::from_rows(vec![
        row("same", "c1", "мама", 1, &["мама"]),
        row("same", "c2", "папа", 2, &["папа"]),
    ])
    .expect_err("duplicate uuid");
    assert!(err.contains("uuid"), "{err}");
}

#[test]
fn truncated_bytes_are_rejected() {
    let bytes = index(vec![row("u1", "c1", "мама", 1, &["мама"])])
        .to_bytes()
        .expect("encode");
    let err = RowSearch::from_bytes(&bytes[..bytes.len() / 2]).expect_err("truncated");
    assert!(!err.is_empty());
}

#[test]
fn trailing_bytes_are_rejected() {
    let mut bytes = index(vec![row("u1", "c1", "мама", 1, &["мама"])])
        .to_bytes()
        .expect("encode");
    bytes.push(0);
    let err = RowSearch::from_bytes(&bytes).expect_err("trailing");
    assert!(err.contains("trailing"), "{err}");
}
