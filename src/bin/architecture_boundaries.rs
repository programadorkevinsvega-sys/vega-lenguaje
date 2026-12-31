mod architecture_boundaries {
    mod graph;
    mod model;
    mod parser;
    mod rules;

    use model::{Manifest, ModuleGraph};
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::PathBuf;

    fn run() -> Result<(), String> {
        let mut args = std::env::args().skip(1);
        let mut root = PathBuf::from("src");
        let mut manifest_path = PathBuf::from("tests/architecture/boundaries.json");
        while let Some(argument) = args.next() {
            match argument.as_str() {
                "--root" => root = args.next().ok_or("--root requiere una ruta")?.into(),
                "--manifest" => {
                    manifest_path = args.next().ok_or("--manifest requiere una ruta")?.into()
                }
                other => return Err(format!("argumento desconocido: {other}")),
            }
        }
        let manifest_text = fs::read_to_string(&manifest_path)
            .map_err(|error| format!("no se pudo leer {}: {error}", manifest_path.display()))?;
        let manifest: Manifest = serde_json::from_str(&manifest_text)
            .map_err(|error| format!("manifiesto inválido: {error}"))?;
        let entry = root.join("main.rs");
        let parsed = parser::parse_file(&entry)?;
        let mut graph = ModuleGraph::default();
        parser::collect_items(
            &parsed.items,
            &entry,
            &root,
            "",
            false,
            &manifest.root_layers,
            &mut graph,
        )?;
        graph::resolve_edges(&mut graph);

        let mut violations = Vec::new();
        let roots = graph
            .modules
            .keys()
            .filter(|module| !module.is_empty() && !module.contains("::"))
            .cloned()
            .collect::<BTreeSet<_>>();
        for root_module in roots.difference(&manifest.root_layers.keys().cloned().collect()) {
            violations.push(format!(
                "{}: unclassified root module: {root_module} (rule module_requires_architecture_classification)",
                graph.modules[root_module].file.display()
            ));
        }
        violations.extend(rules::check_rules(&graph, &manifest, false));
        violations.extend(rules::check_rules(&graph, &manifest, true));
        violations.extend(graph::find_boundary_cycles(&graph, false));
        violations.extend(graph::find_boundary_cycles(&graph, true));

        if !violations.is_empty() {
            for violation in violations {
                eprintln!("ARCHITECTURE ERROR: {violation}");
            }
            return Err("architectural validation failed".into());
        }
        let production_edges = graph.edges.iter().filter(|edge| !edge.test_only).count();
        let test_edges = graph.edges.len() - production_edges;
        println!(
            "architecture: {} modules, {production_edges} production imports, {test_edges} test imports, graph verified",
            graph.modules.len()
        );
        Ok(())
    }

    pub(super) fn run_and_report() {
        if let Err(error) = run() {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}

fn main() {
    architecture_boundaries::run_and_report();
}
