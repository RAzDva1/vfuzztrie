//! Prefix index over prepared rows and search keys.
//!
//! This is not [`crate::Trie`] / `PrefixSearch`. That index stores video or
//! channel ids on a caller-built tree and scores them. [`RowSearch`] owns tree
//! build, postings, bytes, and ranking for text rows. A row is found through
//! any of its `keys`. Search takes a caller-chosen edit distance.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use bincode::{Decode, Encode};

const STORED_TOP_K: usize = 25;
const TREE_NODE_LIMIT: usize = 128;

/// Prepared row stored in [`RowSearch`].
///
/// `keys` are the strings that should find this row. The library does not
/// derive keys from `text`. Callers must pass rows already sorted for ranking:
/// a lower row position wins after distance.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct Row {
    pub uuid: String,
    pub content_id: String,
    pub text: String,
    pub counter: i64,
    pub keys: Vec<String>,
}

/// Ranked hit returned by [`RowSearch::search`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub uuid: String,
    pub content_id: String,
    pub text: String,
    pub counter: i64,
}

#[derive(Debug, Clone, Encode, Decode)]
struct RowTrie {
    shifts: Vec<u32>,
    letters: Vec<char>,
    payloads: Vec<Option<u32>>,
    child_ids: Vec<u32>,
}

/// Prefix index: tree, postings, serialization, and ranked row search.
///
/// Unlike [`crate::Trie`], callers do not pack arrays. [`RowSearch::from_rows`]
/// builds the tree from `keys`, keeps the top 25 unique `content_id` values on
/// each node, and [`RowSearch::to_bytes`] writes the whole index.
#[derive(Debug, Clone, Encode, Decode)]
pub struct RowSearch {
    rows: Vec<StoredRow>,
    trie: RowTrie,
    offsets: Vec<u64>,
    postings: Vec<u32>,
}

#[derive(Debug, Clone, Encode, Decode)]
struct StoredRow {
    uuid: String,
    content_id: String,
    text: String,
    counter: i64,
}

struct BuildNode {
    kids: BTreeMap<char, usize>,
    rows: Vec<usize>,
}

impl BuildNode {
    fn new() -> Self {
        Self {
            kids: BTreeMap::new(),
            rows: Vec::new(),
        }
    }
}

impl RowSearch {
    /// Builds an index from prepared rows.
    ///
    /// # Errors
    ///
    /// Returns a message when the corpus is empty, a required field is empty,
    /// a row has no keys, or `uuid` values are not unique.
    pub fn from_rows(rows: Vec<Row>) -> Result<Self, String> {
        if rows.is_empty() {
            return Err("row search corpus is empty".to_string());
        }

        let mut seen = HashSet::new();
        let mut stored = Vec::with_capacity(rows.len());
        let mut pairs: Vec<(String, usize)> = Vec::new();

        for (row_id, row) in rows.into_iter().enumerate() {
            if row.uuid.is_empty() || row.content_id.is_empty() || row.text.is_empty() {
                return Err("row fields uuid/content_id/text must be non-empty".to_string());
            }
            if !seen.insert(row.uuid.clone()) {
                return Err("row search uuid values must be unique".to_string());
            }
            let mut keys: Vec<String> =
                row.keys.into_iter().filter(|key| !key.is_empty()).collect();
            if keys.is_empty() {
                return Err("row keys must be non-empty".to_string());
            }
            keys.sort();
            keys.dedup();
            for key in keys {
                pairs.push((key, row_id));
            }
            stored.push(StoredRow {
                uuid: row.uuid,
                content_id: row.content_id,
                text: row.text,
                counter: row.counter,
            });
        }

        pairs.sort();
        pairs.dedup();
        let (trie, offsets, postings) = build_tree(&stored, &pairs);
        Ok(Self {
            rows: stored,
            trie,
            offsets,
            postings,
        })
    }

    /// Serializes the index with bincode standard encoding.
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        bincode::encode_to_vec(self, bincode::config::standard())
            .map_err(|err| format!("encode error: {err}"))
    }

    /// Restores an index from [`Self::to_bytes`] output.
    ///
    /// # Errors
    ///
    /// Returns a message when bytes are truncated, invalid, or have trailing data.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let (index, consumed): (Self, usize) =
            bincode::decode_from_slice(bytes, bincode::config::standard())
                .map_err(|err| format!("decode error: {err}"))?;
        if consumed != bytes.len() {
            return Err("row search bytes have trailing data".to_string());
        }
        Ok(index)
    }

    /// Searches an already sanitized prefix and returns ranked hits.
    ///
    /// A query shorter than two characters matches exactly. Longer queries
    /// allow up to `max_dist` edits. Hits are unique by `content_id` and
    /// capped at 25.
    pub fn search(&self, query: &str, limit: usize, max_dist: u32) -> Vec<Hit> {
        let capped = limit.min(STORED_TOP_K);
        if capped == 0 || query.is_empty() {
            return Vec::new();
        }

        let prefix_chars: Vec<char> = query.chars().collect();
        let matches = if prefix_chars.len() >= 2 && max_dist > 0 {
            self.match_edits(&prefix_chars, max_dist, TREE_NODE_LIMIT)
        } else {
            self.exact_nodes(&prefix_chars)
        };
        self.rank(&matches, capped)
    }

    fn children(&self, node_id: usize) -> Vec<(char, usize)> {
        let start = self.trie.shifts[node_id] as usize;
        let end = if node_id + 1 < self.trie.shifts.len() {
            self.trie.shifts[node_id + 1] as usize
        } else {
            self.trie.child_ids.len()
        };
        self.trie.child_ids[start..end]
            .iter()
            .map(|&child| (self.trie.letters[child as usize], child as usize))
            .collect()
    }

    fn exact_match(&self, prefix: &[char]) -> Option<u32> {
        if prefix.is_empty() {
            return None;
        }
        let mut node_id = 0usize;
        for &letter in prefix {
            node_id = self
                .children(node_id)
                .into_iter()
                .find(|(label, _)| *label == letter)
                .map(|(_, child)| child)?;
        }
        self.trie.payloads[node_id]
    }

    fn exact_nodes(&self, prefix: &[char]) -> Vec<(u32, u32)> {
        match self.exact_match(prefix) {
            Some(payload) => vec![(payload, 0)],
            None => Vec::new(),
        }
    }

    fn match_edits(&self, query: &[char], max_dist: u32, limit: usize) -> Vec<(u32, u32)> {
        let query_len = query.len();
        let max_depth = query_len + max_dist as usize + 1;
        let mut rows: Vec<Vec<u32>> = (0..=max_depth).map(|_| vec![0; query_len + 1]).collect();
        for (j, cell) in rows[0].iter_mut().enumerate() {
            *cell = j as u32;
        }

        let mut paths: Vec<(usize, Vec<char>, u32)> = Vec::new();
        let mut prefix_buf = Vec::new();
        self.collect_matches(
            0,
            0,
            query,
            max_dist,
            &mut rows,
            &mut prefix_buf,
            &mut paths,
        );

        paths.sort_by(|left, right| {
            path_order(query, query_len, &left.1).cmp(&path_order(query, query_len, &right.1))
        });

        let mut out = Vec::new();
        for (node_id, _prefix, distance) in paths {
            let Some(payload) = self.trie.payloads[node_id] else {
                continue;
            };
            out.push((payload, distance));
            if out.len() == limit {
                break;
            }
        }
        out
    }

    fn collect_matches(
        &self,
        node_id: usize,
        depth: usize,
        query: &[char],
        max_dist: u32,
        rows: &mut [Vec<u32>],
        prefix_buf: &mut Vec<char>,
        paths: &mut Vec<(usize, Vec<char>, u32)>,
    ) {
        for (letter, child) in self.children(node_id) {
            let next_depth = depth + 1;
            if next_depth >= rows.len() {
                continue;
            }

            let (left, right) = rows.split_at_mut(next_depth);
            let prev = &left[depth];
            let cur = &mut right[0];
            cur[0] = next_depth as u32;
            let mut min_val = cur[0];
            for j in 1..=query.len() {
                let insert_cost = cur[j - 1] + 1;
                let delete_cost = prev[j] + 1;
                let replace_cost = prev[j - 1] + u32::from(query[j - 1] != letter);
                let value = insert_cost.min(delete_cost).min(replace_cost);
                cur[j] = value;
                if value < min_val {
                    min_val = value;
                }
            }

            if min_val > max_dist {
                continue;
            }

            prefix_buf.push(letter);
            let distance = cur[query.len()];
            if distance <= max_dist {
                paths.push((child, prefix_buf.clone(), distance));
            }
            self.collect_matches(child, next_depth, query, max_dist, rows, prefix_buf, paths);
            prefix_buf.pop();
        }
    }

    fn rank(&self, matches: &[(u32, u32)], limit: usize) -> Vec<Hit> {
        let mut ranked: Vec<(u32, u32, u32)> = Vec::new();
        for (source_rank, (payload, distance)) in matches.iter().enumerate() {
            let start = self.offsets[*payload as usize] as usize;
            let end = self.offsets[*payload as usize + 1] as usize;
            for &row_id in &self.postings[start..end] {
                ranked.push((*distance, row_id, source_rank as u32 + 1));
            }
        }
        ranked.sort_unstable();

        let mut hits = Vec::new();
        let mut seen = HashSet::new();
        for (_distance, row_id, _source_rank) in ranked {
            let row = &self.rows[row_id as usize];
            if !seen.insert(row.content_id.as_str()) {
                continue;
            }
            hits.push(Hit {
                uuid: row.uuid.clone(),
                content_id: row.content_id.clone(),
                text: row.text.clone(),
                counter: row.counter,
            });
            if hits.len() == limit {
                break;
            }
        }
        hits
    }
}

fn path_order(query: &[char], query_len: usize, prefix: &[char]) -> Vec<(bool, char)> {
    prefix
        .iter()
        .enumerate()
        .map(|(index, &letter)| {
            let mismatch = index >= query_len || letter != query[index];
            (mismatch, letter)
        })
        .collect()
}

fn build_tree(rows: &[StoredRow], keys: &[(String, usize)]) -> (RowTrie, Vec<u64>, Vec<u32>) {
    let mut nodes = vec![BuildNode::new()];
    for (key, row_id) in keys {
        let mut node_id = 0usize;
        nodes[node_id].rows.push(*row_id);
        for letter in key.chars() {
            let child_id = if let Some(&existing) = nodes[node_id].kids.get(&letter) {
                existing
            } else {
                let new_id = nodes.len();
                nodes.push(BuildNode::new());
                nodes[node_id].kids.insert(letter, new_id);
                new_id
            };
            node_id = child_id;
            nodes[node_id].rows.push(*row_id);
        }
    }

    let mut shifts = Vec::new();
    let mut letters = vec!['\0'];
    let mut payloads = vec![None];
    let mut child_ids = Vec::new();
    let mut offsets = vec![0];
    let mut postings = Vec::new();
    let mut queue = VecDeque::new();
    queue.push_back(0usize);
    let mut node_id = 0usize;

    while let Some(build_id) = queue.pop_front() {
        shifts.push(child_ids.len() as u32);
        if node_id > 0 {
            let mut best_by_content: HashMap<&str, usize> = HashMap::new();
            for &row_id in &nodes[build_id].rows {
                let content_id = rows[row_id].content_id.as_str();
                match best_by_content.get(content_id) {
                    Some(&previous) if previous <= row_id => {}
                    _ => {
                        best_by_content.insert(content_id, row_id);
                    }
                }
            }
            let mut best: Vec<usize> = best_by_content.into_values().collect();
            best.sort_unstable();
            best.truncate(STORED_TOP_K);
            postings.extend(best.into_iter().map(|row_id| row_id as u32));
            offsets.push(postings.len() as u64);
        }
        let kids: Vec<(char, usize)> = nodes[build_id]
            .kids
            .iter()
            .map(|(&letter, &child)| (letter, child))
            .collect();
        for (letter, child) in kids {
            let child_id = letters.len();
            child_ids.push(child_id as u32);
            letters.push(letter);
            payloads.push(Some((child_id - 1) as u32));
            queue.push_back(child);
        }
        node_id += 1;
    }

    (
        RowTrie {
            shifts,
            letters,
            payloads,
            child_ids,
        },
        offsets,
        postings,
    )
}
