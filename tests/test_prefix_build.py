from vfuzztrie import PrefixSearch

VIDEO_HIGH = bytes.fromhex("22222222222222222222222222222222")
VIDEO_LOW = bytes.fromhex("11111111111111111111111111111111")


def _search() -> PrefixSearch:
    return PrefixSearch.from_rows(
        [
            ("кот", VIDEO_LOW, 1),
            ("кот", VIDEO_HIGH, 9),
        ]
    )


def test_from_rows_ranks_higher_count_first() -> None:
    hits = _search().fuzzy_match_video("кот", 1, None)
    assert hits[0][0] == "22222222-2222-2222-2222-222222222222"
    assert hits[1][0] == "11111111-1111-1111-1111-111111111111"


def test_bytes_round_trip_keeps_search() -> None:
    built = _search()
    restored = PrefixSearch.from_bytes(built.to_bytes())
    assert restored.fuzzy_match_video("кот", 1, None) == built.fuzzy_match_video("кот", 1, None)


def test_from_keys_finds_prepared_payload() -> None:
    search = PrefixSearch.from_keys([("ко", 13, [VIDEO_HIGH], [10])])
    hits = search.fuzzy_match_video("ко", 1, None)
    assert hits[0][0] == "22222222-2222-2222-2222-222222222222"
    assert hits[0][1] == 10 / 13


def test_empty_rows_are_rejected() -> None:
    try:
        PrefixSearch.from_rows([])
    except ValueError as err:
        assert "empty" in str(err)
    else:
        raise AssertionError("empty rows must fail")
