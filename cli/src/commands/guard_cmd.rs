//! `moor guard <path>` / `moor guard --off`: mark or unmark the clone on
//! this Mac that a project's code came from (see `host_clone`).

use crate::{host_clone, manifest::Manifest, paths};
use anyhow::{Context, Result};
use std::path::Path;

pub fn run(name: &str, path: Option<&Path>, off: bool) -> Result<()> {
    let manifest_path = paths::manifest_path(name)?;
    let mut m = Manifest::load(&manifest_path)?;
    if off {
        match host_clone::unguard(&mut m)? {
            Some(clone) => println!(
                "{} no longer refuses commits for '{name}'.",
                clone.display()
            ),
            None => println!("'{name}' has no guarded clone."),
        }
        return m.save(&manifest_path);
    }
    let Some(path) = path else {
        anyhow::bail!("usage: moor guard <path to the clone>   (or --off to remove moor's hooks)");
    };
    let clone = path
        .canonicalize()
        .with_context(|| format!("'{}' does not exist", path.display()))?;
    let skipped = host_clone::guard(&mut m, &clone)?;
    m.save(&manifest_path)?;
    println!(
        "{} now refuses commits and pushes; '{name}' is built in its sandbox.",
        clone.display()
    );
    for line in host_clone::describe_skipped(&skipped) {
        println!("  note: {line}");
    }
    Ok(())
}
