use super::model::{path_parts, ImportEdge, ModuleGraph};
use std::collections::{BTreeMap, BTreeSet};

fn candidate_paths(import: &str, source: &str) -> Vec<Vec<String>> {
    let mut parts = path_parts(import);
    let mut base = Vec::new();
    match parts.first().copied() {
        Some("crate") => {
            parts.remove(0);
            base.extend(parts.into_iter().map(str::to_string));
            vec![base]
        }
        Some("self") => {
            parts.remove(0);
            base.extend(path_parts(source).into_iter().map(str::to_string));
            base.extend(parts.into_iter().map(str::to_string));
            vec![base]
        }
        Some("super") => {
            base.extend(path_parts(source).into_iter().map(str::to_string));
            while parts.first() == Some(&"super") {
                parts.remove(0);
                base.pop();
            }
            base.extend(parts.into_iter().map(str::to_string));
            vec![base]
        }
        _ => {
            let mut local = path_parts(source)
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>();
            local.extend(parts.iter().map(|part| (*part).to_string()));
            vec![local, parts.into_iter().map(str::to_string).collect()]
        }
    }
}

fn destination_module(import: &str, source: &str, known: &BTreeSet<String>) -> Option<String> {
    candidate_paths(import, source)
        .into_iter()
        .find_map(|parts| {
            (1..=parts.len())
                .rev()
                .map(|length| parts[..length].join("::"))
                .find(|candidate| known.contains(candidate))
        })
}

pub(super) fn resolve_edges(graph: &mut ModuleGraph) {
    let known = graph.modules.keys().cloned().collect::<BTreeSet<_>>();
    for edge in &mut graph.edges {
        if let Some(destination) = destination_module(&edge.import, &edge.from, &known) {
            edge.to = destination;
        }
    }
    graph.edges.retain(|edge| !edge.to.is_empty());
}

fn boundary_adjacency(graph: &ModuleGraph, test_only: bool) -> BTreeMap<String, Vec<ImportEdge>> {
    let mut adjacency: BTreeMap<String, Vec<ImportEdge>> = BTreeMap::new();
    for edge in graph
        .edges
        .iter()
        .filter(|edge| edge.test_only == test_only)
    {
        let source_layer = graph.modules[&edge.from].layer.as_deref();
        let destination_layer = graph.modules[&edge.to].layer.as_deref();
        if source_layer.is_none() || source_layer == destination_layer {
            continue;
        }
        adjacency
            .entry(edge.from.clone())
            .or_default()
            .push(edge.clone());
    }
    for edges in adjacency.values_mut() {
        edges.sort_by(|left, right| (&left.to, &left.import).cmp(&(&right.to, &right.import)));
    }
    adjacency
}

fn visit_cycle(
    node: &str,
    adjacency: &BTreeMap<String, Vec<ImportEdge>>,
    colors: &mut BTreeMap<String, u8>,
    stack: &mut Vec<String>,
    imports: &mut Vec<String>,
    found: &mut BTreeMap<String, String>,
    scope: &str,
) {
    colors.insert(node.to_string(), 1);
    stack.push(node.to_string());
    if let Some(edges) = adjacency.get(node) {
        for edge in edges {
            match colors.get(&edge.to).copied().unwrap_or(0) {
                0 => {
                    imports.push(edge.import.clone());
                    visit_cycle(&edge.to, adjacency, colors, stack, imports, found, scope);
                    imports.pop();
                }
                1 => {
                    let start = stack.iter().position(|part| part == &edge.to).unwrap_or(0);
                    let mut route = stack[start..].to_vec();
                    route.push(edge.to.clone());
                    let mut dependencies = imports[start..].to_vec();
                    dependencies.push(edge.import.clone());
                    let route = route.join(" -> ");
                    let diagnostic = format!(
                        "{scope} dependency cycle: {route} (imports: {})",
                        dependencies.join(" ; ")
                    );
                    found.entry(route).or_insert(diagnostic);
                }
                _ => {}
            }
        }
    }
    stack.pop();
    colors.insert(node.to_string(), 2);
}

pub(super) fn find_boundary_cycles(graph: &ModuleGraph, test_only: bool) -> Vec<String> {
    let scope = if test_only { "test" } else { "production" };
    let adjacency = boundary_adjacency(graph, test_only);
    let mut colors = BTreeMap::new();
    let mut found = BTreeMap::new();
    for node in adjacency.keys() {
        if colors.get(node).copied().unwrap_or(0) == 0 {
            visit_cycle(
                node,
                &adjacency,
                &mut colors,
                &mut Vec::new(),
                &mut Vec::new(),
                &mut found,
                scope,
            );
        }
    }
    found.into_values().collect()
}
