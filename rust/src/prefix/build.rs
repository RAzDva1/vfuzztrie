use std::collections::{BTreeMap, HashMap, VecDeque};

use crate::payload::Payload;
use crate::prefix::trie::Trie;
use crate::trie_from_internal_data;

/// `(query, id, count)` row accepted by [`trie_from_rows`].
pub type PrefixRow = (String, Vec<u8>, u32);

/// `(query, prefix_size, ids, counts)` key accepted by [`trie_from_keys`].
pub type PrefixKey = (String, u32, Vec<Vec<u8>>, Vec<u32>);

struct BuildNode {
    kids: BTreeMap<char, usize>,
    payload: Option<Payload>,
}

impl BuildNode {
    fn new() -> Self {
        Self {
            kids: BTreeMap::new(),
            payload: None,
        }
    }
}

/// Builds a [`Trie`] from `(query, id, count)` rows.
///
/// Ids are indexed in first-seen order. Counts for the same query and id are
/// summed. `prefix_size` is the sum of counts on that query.
pub fn trie_from_rows(rows: Vec<PrefixRow>, top_n: usize) -> Result<Trie, String> {
    if rows.is_empty() {
        return Err("prefix rows are empty".to_string());
    }

    let mut id_index: Vec<Vec<u8>> = Vec::new();
    let mut reverse_id: HashMap<Vec<u8>, u32> = HashMap::new();
    let mut query_order: Vec<String> = Vec::new();
    let mut seen_query: HashMap<String, usize> = HashMap::new();
    let mut bags: Vec<(u32, Vec<u32>, HashMap<u32, u32>)> = Vec::new();
    let mut id_width: Option<usize> = None;

    for (query, id, count) in rows {
        if query.is_empty() {
            return Err("prefix query must be non-empty".to_string());
        }
        check_id_width(&id, &mut id_width)?;
        let vid = if let Some(&vid) = reverse_id.get(&id) {
            vid
        } else {
            let vid = id_index.len() as u32;
            reverse_id.insert(id.clone(), vid);
            id_index.push(id);
            vid
        };
        let bag_idx = if let Some(&idx) = seen_query.get(&query) {
            idx
        } else {
            let idx = bags.len();
            seen_query.insert(query.clone(), idx);
            query_order.push(query);
            bags.push((0, Vec::new(), HashMap::new()));
            idx
        };
        let bag = &mut bags[bag_idx];
        bag.0 = bag.0.saturating_add(count);
        match bag.2.get_mut(&vid) {
            Some(current) => *current = current.saturating_add(count),
            None => {
                bag.2.insert(vid, count);
                bag.1.push(vid);
            }
        }
    }

    let keys = query_order
        .into_iter()
        .zip(bags)
        .map(|(query, (prefix_size, order, counts))| {
            let ids = order
                .iter()
                .map(|vid| id_index[*vid as usize].clone())
                .collect();
            let id_counts = order.iter().map(|vid| counts[vid]).collect();
            (query, prefix_size, ids, id_counts)
        })
        .collect();
    trie_from_keys(keys, top_n)
}

/// Builds a [`Trie`] from prepared query payloads.
///
/// Each key is `(query, prefix_size, ids, counts)`. The caller keeps ranking
/// and any `prefix_size` that is not the sum of counts.
pub fn trie_from_keys(keys: Vec<PrefixKey>, top_n: usize) -> Result<Trie, String> {
    if keys.is_empty() {
        return Err("prefix keys are empty".to_string());
    }

    let mut id_index: Vec<Vec<u8>> = Vec::new();
    let mut reverse_id: HashMap<Vec<u8>, u32> = HashMap::new();
    let mut nodes = vec![BuildNode::new()];
    let mut id_width: Option<usize> = None;
    let mut seen_query: HashMap<String, ()> = HashMap::new();

    for (query, prefix_size, ids, counts) in keys {
        if query.is_empty() {
            return Err("prefix query must be non-empty".to_string());
        }
        if seen_query.insert(query.clone(), ()).is_some() {
            return Err("prefix keys must be unique".to_string());
        }
        if ids.len() != counts.len() {
            return Err("prefix key ids and counts length mismatch".to_string());
        }
        let mut video_ids = Vec::with_capacity(ids.len());
        for id in ids {
            check_id_width(&id, &mut id_width)?;
            let vid = if let Some(&vid) = reverse_id.get(&id) {
                vid
            } else {
                let vid = id_index.len() as u32;
                reverse_id.insert(id.clone(), vid);
                id_index.push(id);
                vid
            };
            video_ids.push(vid);
        }
        let mut node = 0usize;
        for letter in query.chars() {
            node = if let Some(&child) = nodes[node].kids.get(&letter) {
                child
            } else {
                let child = nodes.len();
                nodes[node].kids.insert(letter, child);
                nodes.push(BuildNode::new());
                child
            };
        }
        nodes[node].payload = Some(Payload {
            prefix_size,
            video_ids,
            video_counts: counts,
        });
    }

    let mut node_shifts = Vec::new();
    let mut child_labels = vec![String::new()];
    let mut payloads = Vec::new();
    let mut child_transitions = Vec::new();
    let mut queue = VecDeque::from([0usize]);
    let mut next_id = 1u32;
    while let Some(node_id) = queue.pop_front() {
        node_shifts.push(child_transitions.len() as u32);
        payloads.push(nodes[node_id].payload.clone());
        for (letter, child) in &nodes[node_id].kids {
            child_labels.push(letter.to_string());
            child_transitions.push(next_id);
            queue.push_back(*child);
            next_id += 1;
        }
    }

    trie_from_internal_data(
        node_shifts,
        child_labels,
        payloads,
        child_transitions,
        id_index,
        top_n,
    )
}

impl Trie {
    /// Builds a tree from `(query, id, count)` rows and keeps `top_n` ids on each node.
    pub fn from_rows(
        rows: Vec<crate::prefix::build::PrefixRow>,
        top_n: usize,
    ) -> Result<Self, String> {
        trie_from_rows(rows, top_n)
    }

    /// Builds a tree from prepared `(query, prefix_size, ids, counts)` keys.
    pub fn from_keys(
        keys: Vec<crate::prefix::build::PrefixKey>,
        top_n: usize,
    ) -> Result<Self, String> {
        trie_from_keys(keys, top_n)
    }

    /// Serializes the packed tree with the same bincode layout as Python `PrefixSearch.to_bytes`.
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        bincode::encode_to_vec(self, bincode::config::standard())
            .map_err(|err| format!("encode error: {err}"))
    }

    /// Restores a tree from [`Trie::to_bytes`].
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let (trie, consumed): (Self, usize) =
            bincode::decode_from_slice(bytes, bincode::config::standard())
                .map_err(|err| format!("decode error: {err}"))?;
        if consumed != bytes.len() {
            return Err("trie bytes have trailing data".to_string());
        }
        Ok(trie)
    }
}

fn check_id_width(id: &[u8], id_width: &mut Option<usize>) -> Result<(), String> {
    if id.len() != 16 && id.len() != 4 {
        return Err("prefix id must be 16 bytes or 4 bytes".to_string());
    }
    match id_width {
        None => {
            *id_width = Some(id.len());
            Ok(())
        }
        Some(width) if *width == id.len() => Ok(()),
        Some(_) => Err("prefix ids must be all 16 bytes or all 4 bytes".to_string()),
    }
}
