//! Tests de découverte et de sélection des capteurs.
use super::*;
use std::path::PathBuf;

fn fake(id: &str, chip: &str, label: &str) -> TempSensor {
    TempSensor {
        id: id.to_string(),
        chip: chip.to_string(),
        label: label.to_string(),
        path: PathBuf::from("/nonexistent"),
        mock: None,
    }
}

#[test]
fn resolve_alias_matches_chip() {
    let set = SensorSet::from_list(vec![
        fake("coretemp:temp1", "coretemp", "Package id 0"),
        fake("coretemp:temp2", "coretemp", "Core 0"),
        fake("nvme:temp1", "nvme", "Composite"),
    ]);
    let (idxs, missing) = set.resolve(&["cpu".to_string()]);
    assert_eq!(idxs, vec![0, 1]);
    assert!(missing.is_empty());

    let (idxs, _) = set.resolve(&["ssd".to_string()]);
    assert_eq!(idxs, vec![2]);

    let (idxs, missing) = set.resolve(&["inexistant".to_string()]);
    assert!(idxs.is_empty());
    assert_eq!(missing, vec!["inexistant".to_string()]);
}

#[test]
fn resolve_dedups_multiple_patterns() {
    let set = SensorSet::from_list(vec![
        fake("coretemp:temp1", "coretemp", "Package id 0"),
        fake("thinkpad:temp1", "thinkpad", "CPU"),
    ]);
    let patterns = vec!["coretemp".to_string(), "cpu".to_string()];
    let (idxs, _) = set.resolve(&patterns);
    assert_eq!(idxs, vec![0, 1]);
}

#[test]
fn missing_sensor_reads_none() {
    let set = SensorSet::from_list(vec![fake("x:temp1", "x", "")]);
    assert_eq!(set.read_all(), vec![None]);
}

/// Garde-fou : les capteurs simulés doivent satisfaire les motifs de la
/// configuration embarquée, sinon `--simulate` retombe sur la sélection par
/// défaut et affiche des avertissements qui ressemblent à une erreur de config.
#[test]
fn les_capteurs_simules_resolvent_les_motifs_de_la_configuration() {
    let config = crate::config::Config::builtin().expect("configuration embarquée");
    let resolved = config.resolve().expect("résolution de la configuration");
    let set = SensorSet::mock();
    for fan in &resolved {
        let (indices, missing) = set.resolve(&fan.cfg.sensors);
        assert!(
            missing.is_empty(),
            "fan « {} » : motif(s) sans correspondance : {missing:?}",
            fan.cfg.name
        );
        assert!(
            !indices.is_empty(),
            "fan « {} » : aucun capteur",
            fan.cfg.name
        );
    }
}
