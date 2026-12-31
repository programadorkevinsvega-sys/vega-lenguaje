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

fn cycle_adjacency(graph: &ModuleGraph, test_only: bool) -> BTreeMap<String, Vec<ImportEdge>> {
    let mut adjacency: BTreeMap<String, Vec<ImportEdge>> = BTreeMap::new();
    for edge in graph
        .edges
        .iter()
        .filter(|edge| edge.test_only == test_only)
    {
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

struct CycleSearch<'a> {
    graph: &'a ModuleGraph,
    adjacency: &'a BTreeMap<String, Vec<ImportEdge>>,
    scope: &'static str,
    colors: BTreeMap<String, u8>,
    stack: Vec<String>,
    imports: Vec<String>,
    found: BTreeMap<String, String>,
}

impl CycleSearch<'_> {
    fn visit(&mut self, node: &str) {
        self.colors.insert(node.to_string(), 1);
        self.stack.push(node.to_string());
        let edges = self.adjacency.get(node).cloned().unwrap_or_default();
        for edge in edges {
            match self.colors.get(&edge.to).copied().unwrap_or(0) {
                0 => {
                    self.imports.push(edge.import.clone());
                    self.visit(&edge.to);
                    self.imports.pop();
                }
                1 => {
                    let start = self
                        .stack
                        .iter()
                        .position(|part| part == &edge.to)
                        .unwrap_or(0);
                    let mut route = self.stack[start..].to_vec();
                    route.push(edge.to.clone());
                    let layers = self.stack[start..]
                        .iter()
                        .filter_map(|module| self.graph.modules[module].layer.as_ref())
                        .collect::<BTreeSet<_>>();
                    if layers.len() < 2 {
                        continue;
                    }
                    let mut dependencies = self.imports[start..].to_vec();
                    dependencies.push(edge.import.clone());
                    let route = route.join(" -> ");
                    let diagnostic = format!(
                        "{} dependency cycle: {route} (imports: {})",
                        self.scope,
                        dependencies.join(" ; ")
                    );
                    self.found.entry(route).or_insert(diagnostic);
                }
                _ => {}
            }
        }
        self.stack.pop();
        self.colors.insert(node.to_string(), 2);
    }
}

pub(super) fn find_boundary_cycles(graph: &ModuleGraph, test_only: bool) -> Vec<String> {
    let scope = if test_only { "test" } else { "production" };
    let adjacency = cycle_adjacency(graph, test_only);
    let mut search = CycleSearch {
        graph,
        adjacency: &adjacency,
        scope,
        colors: BTreeMap::new(),
        stack: Vec::new(),
        imports: Vec::new(),
        found: BTreeMap::new(),
    };
    for node in search.adjacency.keys().cloned().collect::<Vec<_>>() {
        if search.colors.get(&node).copied().unwrap_or(0) == 0 {
            search.visit(&node);
        }
    }
    search.found.into_values().collect()
}
