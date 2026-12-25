from vfuzztrie import RowSearch


def _index() -> RowSearch:
    return RowSearch.from_rows(
        [
            ("u-high", "c-high", "мама мыла", 50, ["мама мыла"]),
            ("u-low", "c-low", "мама мыла", 1, ["мама мыла"]),
            ("u-hello", "c-hello", "hello", 7, ["hello", "руддщ"]),
        ]
    )


def test_search_ranks_higher_counter_first() -> None:
    hits = _index().search("мама", 10)
    assert [hit[1] for hit in hits] == ["c-high", "c-low"]


def test_second_key_finds_the_same_row() -> None:
    hits = _index().search("рудд", 10)
    assert hits == [("u-hello", "c-hello", "hello", 7)]


def test_max_dist_two_finds_farther_prefix() -> None:
    index = RowSearch.from_rows([("u1", "c1", "беременна", 10, ["беременна"])])
    assert index.search("бермена", 10, 1) == []
    assert index.search("бермена", 10, 2) == [("u1", "c1", "беременна", 10)]


def test_bytes_round_trip_keeps_hits() -> None:
    built = _index()
    restored = RowSearch.from_bytes(built.to_bytes())
    assert restored.search("мама", 10) == built.search("мама", 10)
    assert restored.search("рудд", 10) == built.search("рудд", 10)


def test_duplicate_uuid_is_rejected() -> None:
    try:
        RowSearch.from_rows(
            [
                ("same", "c1", "мама", 1, ["мама"]),
                ("same", "c2", "папа", 2, ["папа"]),
            ]
        )
    except ValueError as err:
        assert "uuid" in str(err)
    else:
        raise AssertionError("duplicate uuid must fail")
