use std::collections::{HashMap, HashSet};

use crate::model::{AuditEvent, WaterfallNode};

/// Reconstruct an O(N) depth-ordered causal execution waterfall for a single trace.
/// Orphan events (whose `parent_event_id` is absent from the trace) and cycles are
/// handled deterministically without panicking or recursing unboundedly.
pub fn build_waterfall(events: &[AuditEvent]) -> Vec<WaterfallNode> {
    if events.is_empty() {
        return Vec::new();
    }

    let mut by_id: HashMap<&str, usize> = HashMap::with_capacity(events.len());
    for (idx, ev) in events.iter().enumerate() {
        by_id.insert(ev.event_id.as_str(), idx);
    }

    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut roots: Vec<(usize, bool)> = Vec::new();

    for (idx, ev) in events.iter().enumerate() {
        match ev.parent_event_id.as_deref() {
            None => roots.push((idx, false)),
            Some(pid) => match by_id.get(pid) {
                Some(&parent_idx) if parent_idx != idx => {
                    children.entry(parent_idx).or_default().push(idx);
                }
                _ => roots.push((idx, true)),
            },
        }
    }

    let mut out = Vec::with_capacity(events.len());
    let mut visited: HashSet<usize> = HashSet::with_capacity(events.len());

    // Iterative DFS stack: (event_index, depth, is_orphan)
    let mut stack: Vec<(usize, usize, bool)> = Vec::with_capacity(events.len());
    for &(root_idx, is_orphan) in roots.iter().rev() {
        stack.push((root_idx, 0, is_orphan));
    }

    while let Some((idx, depth, is_orphan)) = stack.pop() {
        if !visited.insert(idx) {
            continue;
        }
        if let Some(ev) = events.get(idx) {
            out.push(WaterfallNode {
                depth,
                is_orphan,
                event: ev.clone(),
            });
        }
        if let Some(kids) = children.get(&idx) {
            for &kid in kids.iter().rev() {
                if !visited.contains(&kid) {
                    stack.push((kid, depth.saturating_add(1), false));
                }
            }
        }
    }

    // Any remaining unvisited nodes were part of a closed cycle; emit them at depth 0 as orphans.
    for (idx, ev) in events.iter().enumerate() {
        if visited.insert(idx) {
            out.push(WaterfallNode {
                depth: 0,
                is_orphan: true,
                event: ev.clone(),
            });
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DataOrigin, ProviderType};

    fn mk_event(seq: i64, id: &str, parent: Option<&str>) -> AuditEvent {
        AuditEvent {
            seq,
            event_id: id.to_string(),
            trace_id: "t-dag".to_string(),
            parent_event_id: parent.map(ToString::to_string),
            timestamp_ms: 1_700_000_000_000 + seq,
            source_agent: "agent".to_string(),
            provider_type: ProviderType::System,
            tool_name: "step".to_string(),
            payload_json: "{}".to_string(),
            blake3_fp: "fp".to_string(),
            chain_hash: "ch".to_string(),
            latency_ms: 1,
            tokens_in: 0,
            tokens_out: 0,
            cost_micro_usd: 0,
            is_flagged: false,
            flag_reason: None,
            data_origin: DataOrigin::Live,
        }
    }

    #[test]
    fn empty_trace_produces_empty_waterfall() {
        assert!(build_waterfall(&[]).is_empty());
    }

    #[test]
    fn self_cycle_and_two_node_cycle_terminate_safely() {
        let events = vec![
            mk_event(1, "a", Some("b")),
            mk_event(2, "b", Some("a")),
            mk_event(3, "c", Some("c")),
        ];
        let wf = build_waterfall(&events);
        assert_eq!(wf.len(), 3);
        assert!(wf.iter().all(|n| n.is_orphan && n.depth == 0));
    }

    #[test]
    fn deep_chain_handles_2000_events_iteratively() {
        let mut events = Vec::with_capacity(2000);
        for i in 0..2000i64 {
            let parent = if i == 0 {
                None
            } else {
                Some(format!("e-{}", i - 1))
            };
            events.push(mk_event(i + 1, &format!("e-{i}"), parent.as_deref()));
        }
        let wf = build_waterfall(&events);
        assert_eq!(wf.len(), 2000);
        assert_eq!(wf.first().map(|n| n.depth), Some(0));
        assert_eq!(wf.last().map(|n| n.depth), Some(1999));
    }

    #[test]
    fn branching_order_preserves_insertion_order() {
        let events = vec![
            mk_event(1, "root", None),
            mk_event(2, "c1", Some("root")),
            mk_event(3, "c2", Some("root")),
            mk_event(4, "c1a", Some("c1")),
        ];
        let wf = build_waterfall(&events);
        let ids: Vec<&str> = wf.iter().map(|n| n.event.event_id.as_str()).collect();
        assert_eq!(ids, vec!["root", "c1", "c1a", "c2"]);
    }
}
