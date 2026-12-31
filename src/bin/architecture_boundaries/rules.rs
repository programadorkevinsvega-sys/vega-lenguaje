use super::model::{Manifest, ModuleGraph};

fn within_boundary(module: &str, boundary: &str) -> bool {
    module == boundary || module.starts_with(&format!("{boundary}::"))
}

pub(super) fn check_rules(
    graph: &ModuleGraph,
    manifest: &Manifest,
    test_only: bool,
) -> Vec<String> {
    let scope = if test_only { "test" } else { "production" };
    graph
        .edges
        .iter()
        .filter(|edge| edge.test_only == test_only)
        .flat_map(|edge| {
            let from_layer = graph.modules[&edge.from].layer.as_deref();
            let to_layer = graph.modules[&edge.to].layer.as_deref();
            let mut issues = Vec::new();
            for rule in &manifest.forbidden_dependencies {
                if rule.scope == scope
                    && from_layer == Some(rule.from.as_str())
                    && to_layer == Some(rule.to.as_str())
                {
                    issues.push(format!(
                        "{}: {} -> {}: {} (use {})",
                        graph.modules[&edge.from].file.display(),
                        edge.from,
                        edge.to,
                        rule.rule,
                        edge.import
                    ));
                }
            }
            for rule in &manifest.forbidden_edges {
                if rule.scope == scope
                    && within_boundary(&edge.from, &rule.from)
                    && within_boundary(&edge.to, &rule.to)
                {
                    issues.push(format!(
                        "{}: {} -> {}: {} (use {})",
                        graph.modules[&edge.from].file.display(),
                        edge.from,
                        edge.to,
                        rule.rule,
                        edge.import
                    ));
                }
            }
            issues
        })
        .collect()
}
