use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::ast::Mode;

pub(super) fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Read => "read",
        Mode::Mut => "mut",
        Mode::Own => "own",
    }
}

pub(super) fn package_tree_sha256(root: &Path) -> Result<String, String> {
    let mut pending = vec![root.to_path_buf()];
    let mut files = Vec::new();
    while let Some(directory) = pending.pop() {
        let entries = fs::read_dir(&directory).map_err(|error| {
            format!(
                "no se pudo recorrer el crate Rust local {}: {}",
                directory.display(),
                error
            )
        })?;
        for entry in entries {
            let entry = entry
                .map_err(|error| format!("entrada de crate Rust local inválida: {}", error))?;
            let path = entry.path();
            let file_type = entry.file_type().map_err(|error| {
                format!("no se pudo inspeccionar {}: {}", path.display(), error)
            })?;
            if file_type.is_dir() {
                let name = entry.file_name();
                if name == "target" || name == ".git" {
                    continue;
                }
                pending.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();

    let mut digest = Sha256::new();
    for path in files {
        let relative = path
            .strip_prefix(root)
            .map_err(|error| format!("ruta de crate Rust local fuera de su raíz: {}", error))?;
        digest.update(relative.to_string_lossy().as_bytes());
        digest.update([0]);
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| format!("no se pudo inspeccionar {}: {}", path.display(), error))?;
        if metadata.file_type().is_symlink() {
            let target = fs::read_link(&path).map_err(|error| {
                format!("no se pudo leer el enlace {}: {}", path.display(), error)
            })?;
            digest.update(b"symlink:");
            digest.update(target.to_string_lossy().as_bytes());
        } else {
            let bytes = fs::read(&path).map_err(|error| {
                format!(
                    "no se pudo leer fuente del crate Rust local {}: {}",
                    path.display(),
                    error
                )
            })?;
            digest.update((bytes.len() as u64).to_le_bytes());
            digest.update(bytes);
        }
        digest.update([0xff]);
    }
    let bytes = digest.finalize();
    Ok(bytes.iter().map(|byte| format!("{:02x}", byte)).collect())
}

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{:02x}", byte)).collect()
}
