//! Run order for a validated workflow, and the next step to run, so a stopped run resumes at the node that
//! failed instead of from the start (finished steps, including paid Teks AI calls, are not repeated).

use super::Workflow;
use std::collections::{BTreeSet, HashMap};

/// `before` runs once; `each` then runs its body once per item of the list.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub before: Vec<String>,
    pub each: Option<Each>,
}

/// The Untuk tiap butir node and the nodes downstream of its `butir` output, in run order.
#[derive(Debug, Clone, PartialEq)]
pub struct Each {
    pub node: String,
    pub body: Vec<String>,
}

/// A node id, and the item number (from 0) for a node in the loop body.
pub type Step = (String, Option<usize>);

/// Kahn's order over the wires; ties go by canvas position (top first, then left, then id) so the order is
/// stable and matches what the user sees.
fn topological(w: &Workflow) -> Vec<String> {
    let mut indegree: HashMap<&str, usize> = w.nodes.iter().map(|n| (n.id.as_str(), 0)).collect();
    let ids: BTreeSet<&str> = indegree.keys().copied().collect();
    for e in w.edges.iter().filter(|e| ids.contains(e.from.as_str())) {
        if let Some(d) = indegree.get_mut(e.to.as_str()) {
            *d += 1;
        }
    }
    let mut ready: Vec<_> = w.nodes.iter().filter(|n| indegree[n.id.as_str()] == 0).collect();
    let mut order = Vec::with_capacity(w.nodes.len());
    while !ready.is_empty() {
        let at = (0..ready.len())
            .min_by(|&a, &b| {
                let (a, b) = (ready[a], ready[b]);
                a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)).then_with(|| a.id.cmp(&b.id))
            })
            .unwrap_or(0);
        let node = ready.swap_remove(at);
        order.push(node.id.clone());
        for e in w.edges.iter().filter(|e| e.from == node.id) {
            if let Some(d) = indegree.get_mut(e.to.as_str()) {
                *d -= 1;
                if *d == 0 {
                    ready.extend(w.nodes.iter().find(|n| n.id == e.to));
                }
            }
        }
    }
    order
}

pub fn plan(w: &Workflow) -> Plan {
    let order = topological(w);
    let Some(each) = w.nodes.iter().find(|n| n.kind == "tiap_butir") else {
        return Plan { before: order, each: None };
    };
    // Everything downstream of `butir` is the body: a node fed by the item must run once per item.
    let mut body: BTreeSet<&str> = BTreeSet::new();
    let mut queue: Vec<&str> = w.edges.iter().filter(|e| e.from == each.id && e.from_port == "butir").map(|e| e.to.as_str()).collect();
    while let Some(id) = queue.pop() {
        if body.insert(id) {
            queue.extend(w.edges.iter().filter(|e| e.from == id).map(|e| e.to.as_str()));
        }
    }
    let (inside, before): (Vec<String>, Vec<String>) = order.into_iter().partition(|id| body.contains(id.as_str()));
    Plan { before, each: Some(Each { node: each.id.clone(), body: inside }) }
}

/// The next step not in `done`. `items`: how many items the list has, None until the loop node has run.
pub fn next(plan: &Plan, done: &BTreeSet<Step>, items: Option<usize>) -> Option<Step> {
    if let Some(id) = plan.before.iter().find(|id| !done.contains(&((*id).clone(), None))) {
        return Some((id.clone(), None));
    }
    let each = plan.each.as_ref()?;
    (0..items?).find_map(|i| each.body.iter().find(|id| !done.contains(&((*id).clone(), Some(i)))).map(|id| (id.clone(), Some(i))))
}
