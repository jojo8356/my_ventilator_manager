//! Lecture du jeton d'API depuis un fichier (`--api-token-file`).
//!
//! Un secret passé en argument est visible dans `ps aux` et dans
//! `/proc/<pid>/cmdline` — lisible par **tout** utilisateur de la machine, y
//! compris par un processus non privilégié qui espionne. La variable
//! d'environnement est à peine mieux (`/proc/<pid>/environ`). Un fichier en
//! `0600` est donc la forme recommandée ; on avertit si les permissions sont
//! plus larges, sans refuser (le démon doit rester lançable, mais l'utilisateur
//! est prévenu dans le journal).

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use log::warn;

/// Longueur minimale conseillée : 128 bits en hexadécimal (16 caractères) ou
/// ~22 caractères base64. En dessous, un jeton reste devinable par force brute
/// locale en un temps raisonnable.
pub const RECOMMENDED_MIN_LEN: usize = 16;

/// Lit le jeton et retire l'espace final (`echo secret > file` ajoute `\n`).
pub fn load(path: &Path) -> Result<String> {
    let raw = fs::read_to_string(path)
        .with_context(|| format!("lecture du jeton « {} »", path.display()))?;
    let token = raw.trim().to_string();
    if token.is_empty() {
        bail!("le fichier de jeton « {} » est vide", path.display());
    }
    if let Ok(meta) = fs::metadata(path) {
        if permissions_are_loose(&meta) {
            warn!(
                "jeton « {} » lisible par d'autres utilisateurs : chmod 600 recommandé",
                path.display()
            );
        }
    }
    if token.len() < RECOMMENDED_MIN_LEN {
        warn!(
            "jeton d'API court ({} caractères, {} conseillés) : préférez `openssl rand -hex 32`",
            token.len(),
            RECOMMENDED_MIN_LEN
        );
    }
    Ok(token)
}

/// Vrai si le fichier est accessible en lecture au groupe ou aux autres.
#[cfg(unix)]
pub fn permissions_are_loose(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o077 != 0
}

/// Hors Unix, il n'y a pas de bits de permission à contrôler ici.
#[cfg(not(unix))]
pub fn permissions_are_loose(_meta: &fs::Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;

    fn temp_file(name: &str, content: &str, mode: u32) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "vm-token-{}-{}-{}",
            std::process::id(),
            name,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0)
        ));
        let mut file = fs::File::create(&path).expect("création");
        file.write_all(content.as_bytes()).expect("écriture");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(mode));
        }
        #[cfg(not(unix))]
        let _ = mode;
        path
    }

    #[test]
    fn trailing_newline_is_trimmed() {
        let path = temp_file("nl", "s3cret-0123456789\n", 0o600);
        assert_eq!(load(&path).expect("jeton"), "s3cret-0123456789");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn empty_and_missing_files_are_errors() {
        let path = temp_file("empty", "   \n\n", 0o600);
        assert!(load(&path).is_err());
        let _ = fs::remove_file(&path);
        assert!(load(Path::new("/nonexistent/vm-token")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn loose_permissions_are_detected() {
        let wide = temp_file("wide", "s3cret-0123456789\n", 0o644);
        let narrow = temp_file("narrow", "s3cret-0123456789\n", 0o600);
        assert!(permissions_are_loose(&fs::metadata(&wide).expect("meta")));
        assert!(!permissions_are_loose(
            &fs::metadata(&narrow).expect("meta")
        ));
        let _ = fs::remove_file(wide);
        let _ = fs::remove_file(narrow);
    }
}
