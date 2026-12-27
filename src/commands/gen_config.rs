//! `gen-config` : écrit une configuration commentée prête à l'emploi.
use super::*;
use anyhow::{Context, Result, bail};
use clap::{CommandFactory, Parser};
use std::path::PathBuf;

pub(crate) fn cmd_gen_config(path: Option<PathBuf>, force: bool) -> Result<std::process::ExitCode> {
    let target =
        util::expand_tilde(path.unwrap_or_else(|| PathBuf::from(crate::config::SYSTEM_CONFIG)));
    if target.exists() && !force {
        bail!(
            "{} existe déjà : utilisez --force pour l'écraser",
            target.display()
        );
    }
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("création de {}", parent.display()))?;
        }
    }
    std::fs::write(&target, crate::config::BUILTIN_TOML)
        .with_context(|| format!("écriture de {}", target.display()))?;
    println!("configuration écrite dans {}", target.display());
    Ok(std::process::ExitCode::SUCCESS)
}
