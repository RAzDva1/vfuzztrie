# vfuzztrie

Fuzzy prefix search for Rust and Python. The crate has two searches.

## PrefixSearch

`PrefixSearch` (Rust: `Trie`) searches video and channel ids.

The caller builds the tree and packs arrays: node shifts, child labels,
payloads, transitions, and an id table. A payload is a prefix size plus the
top video or channel ids and their counts. The library does not build this
tree from raw titles.

Search walks the packed tree with a configurable edit distance. `fuzzy_match`
returns matching prefixes. `fuzzy_match_video` scores ids from the payloads
and returns `(id, score)`. `to_bytes` / `from_bytes` serialize the packed
`Trie`.

Use this index when the result is a scored video or channel id.

## RowSearch

`RowSearch` searches prepared text rows.

Each row has `uuid`, `content_id`, `text`, `counter`, and `keys`. The library
builds the tree from `keys`, so one row can be found by several strings.
Callers pass rows already sorted: after edit distance, a lower row position
ranks first. The library does not sort by `counter`.

Search takes an already sanitized prefix and `max_dist`. A query shorter than
two characters matches exactly. A longer query allows up to `max_dist` edits.
Hits are unique by `content_id`, at most 25. `from_rows` builds the index;
`to_bytes` / `from_bytes` serialize the whole index, including rows and
postings.

Use this index when the result is a ranked text row, not a video id.

## Difference

| | PrefixSearch | RowSearch |
|---|---|---|
| Input | packed tree arrays | prepared rows and keys |
| Result | prefixes or scored ids | ranked rows |
| Distance | caller-chosen `max_dist` | caller-chosen `max_dist` |
| Bytes | packed `Trie` | whole index |
