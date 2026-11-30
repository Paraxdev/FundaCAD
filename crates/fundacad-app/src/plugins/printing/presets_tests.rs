use super::*;

/// A fake Orca datadir, removed when dropped.
struct Datadir(PathBuf);

impl Drop for Datadir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Datadir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc2-presets-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Datadir(dir)
    }

    fn write(&self, rel: &str, text: &str) {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

fn orca(name: &str) -> Datadir {
    let d = Datadir::new(name);
    d.write("OrcaSlicer.conf", r##"{"presets": {"machine": "My Printer", "process": "ignored"}}"##);

    d.write(
        "system/Acme/machine/fdm_machine_common.json",
        r##"{"name": "fdm_machine_common", "from": "system", "nozzle_diameter": ["0.4"], "printer_model": "", "bed_shape": "base"}"##,
    );
    d.write(
        "system/Acme/machine/Acme X1 0.4 nozzle.json",
        r##"{"name": "Acme X1 0.4 nozzle", "inherits": "fdm_machine_common", "setting_id": "GM1", "printer_model": "Acme X1", "version": "1.0"}"##,
    );
    d.write(
        "user/default/machine/My Printer.json",
        r##"{"name": "My Printer", "inherits": "Acme X1 0.4 nozzle", "from": "User", "nozzle_diameter": ["0.6"], "is_custom_defined": "0"}"##,
    );

    d.write(
        "system/Acme/process/fdm_process_common.json",
        r##"{"name": "fdm_process_common", "layer_height": "0.2", "wall_loops": "2"}"##,
    );
    d.write(
        "system/Acme/process/0.20mm Standard @Acme X1.json",
        r##"{"name": "0.20mm Standard @Acme X1", "inherits": "fdm_process_common", "compatible_printers": ["Acme X1 0.4 nozzle"], "wall_loops": "3"}"##,
    );
    d.write(
        "system/Acme/process/fine/0.12mm Fine @Acme X1.json",
        r##"{"name": "0.12mm Fine @Acme X1", "inherits": "fdm_process_common", "compatible_printers": ["Acme X1 0.4 nozzle"], "layer_height": "0.12"}"##,
    );
    d.write(
        "system/Other/process/0.20mm Standard @Other.json",
        r##"{"name": "0.20mm Standard @Other", "compatible_printers": ["Other P1"], "layer_height": "0.2"}"##,
    );

    d.write(
        "system/Acme/filament/fdm_filament_common.json",
        r##"{"name": "fdm_filament_common", "filament_density": ["1.24"], "filament_cost": "20"}"##,
    );
    d.write(
        "system/Acme/filament/Acme Generic PETG.json",
        r##"{"name": "Acme Generic PETG", "inherits": "fdm_filament_common", "compatible_printers": ["Acme X1 0.4 nozzle"], "filament_type": ["PETG"]}"##,
    );
    d.write(
        "system/Acme/filament/Acme Generic PLA.json",
        r##"{"name": "Acme Generic PLA", "inherits": "fdm_filament_common", "filament_id": "GFL99", "compatible_printers": ["Acme X1 0.4 nozzle"], "filament_type": ["PLA"], "nozzle_temperature": ["220", "215"], "filament_colour": ["#FF0000"]}"##,
    );
    d.write(
        "system/Other/filament/Other PLA.json",
        r##"{"name": "Other PLA", "compatible_printers": ["Other P1"], "filament_type": ["PLA"]}"##,
    );
    d
}

fn get<'a>(cfg: &'a [(String, Value)], k: &str) -> Option<&'a Value> {
    cfg.iter().find(|(n, _)| n == k).map(|(_, v)| v)
}

fn keys(cfg: &[(String, Value)]) -> Vec<&str> {
    cfg.iter().map(|(k, _)| k.as_str()).collect()
}

#[test]
fn the_machine_flattens_along_its_inherits_chain_without_meta_keys() {
    let d = orca("chain");
    let cfg = project_settings(&d.0, 1).unwrap();
    assert_eq!(get(&cfg, "nozzle_diameter"), Some(&serde_json::json!(["0.6"])));
    assert_eq!(get(&cfg, "printer_model"), Some(&serde_json::json!("Acme X1")));
    assert_eq!(get(&cfg, "bed_shape"), Some(&serde_json::json!("base")));
    for k in META_KEYS {
        assert!(get(&cfg, k).is_none(), "{k} left in");
    }
    assert!(get(&cfg, "compatible_printers").is_none());
    assert!(get(&cfg, "filament_colour").is_none());
    assert_eq!(get(&cfg, "printer_settings_id"), Some(&serde_json::json!("My Printer")));
}

#[test]
fn keys_keep_the_order_a_python_dict_would_give() {
    let d = orca("order");
    let cfg = project_settings(&d.0, 1).unwrap();
    assert_eq!(
        keys(&cfg),
        [
            "nozzle_diameter",
            "printer_model",
            "bed_shape",
            "layer_height",
            "wall_loops",
            "print_settings_id",
            "filament_density",
            "filament_cost",
            "filament_type",
            "nozzle_temperature",
            "filament_settings_id",
            "printer_settings_id",
        ]
    );
}

#[test]
fn a_compatible_process_carrying_the_hint_is_picked() {
    let d = orca("process");
    let cfg = project_settings(&d.0, 1).unwrap();
    assert_eq!(get(&cfg, "print_settings_id"), Some(&serde_json::json!("0.20mm Standard @Acme X1")));
    assert_eq!(get(&cfg, "layer_height"), Some(&serde_json::json!("0.2")));
    assert_eq!(get(&cfg, "wall_loops"), Some(&serde_json::json!("3")));
}

#[test]
fn without_the_hint_the_first_compatible_process_alphabetically_wins() {
    let d = orca("process-alpha");
    std::fs::remove_file(d.0.join("system/Acme/process/0.20mm Standard @Acme X1.json")).unwrap();
    let cfg = project_settings(&d.0, 1).unwrap();
    assert_eq!(get(&cfg, "print_settings_id"), Some(&serde_json::json!("0.12mm Fine @Acme X1")));
    assert_eq!(get(&cfg, "layer_height"), Some(&serde_json::json!("0.12")));
}

#[test]
fn the_pla_filament_is_repeated_once_per_filament() {
    let d = orca("filament");
    let cfg = project_settings(&d.0, 3).unwrap();
    let fil = serde_json::json!(["Acme Generic PLA", "Acme Generic PLA", "Acme Generic PLA"]);
    assert_eq!(get(&cfg, "filament_settings_id"), Some(&fil));
    assert_eq!(get(&cfg, "nozzle_temperature"), Some(&serde_json::json!(["220", "220", "220"])));
    assert_eq!(get(&cfg, "filament_cost"), Some(&serde_json::json!(["20", "20", "20"])));
    assert_eq!(get(&cfg, "filament_type"), Some(&serde_json::json!(["PLA", "PLA", "PLA"])));
}

#[test]
fn a_filament_count_of_zero_counts_as_one() {
    let d = orca("filament-zero");
    let cfg = project_settings(&d.0, 0).unwrap();
    assert_eq!(get(&cfg, "filament_settings_id"), Some(&serde_json::json!(["Acme Generic PLA"])));
    assert_eq!(get(&cfg, "filament_density"), Some(&serde_json::json!(["1.24"])));
}

#[test]
fn a_compatible_user_filament_beats_a_system_one_carrying_the_hint() {
    let d = orca("filament-user");
    d.write(
        "user/default/filament/My PETG.json",
        r##"{"name": "My PETG", "inherits": "Acme Generic PETG", "nozzle_temperature": ["240"]}"##,
    );
    let cfg = project_settings(&d.0, 1).unwrap();
    assert_eq!(get(&cfg, "filament_settings_id"), Some(&serde_json::json!(["My PETG"])));
    assert_eq!(get(&cfg, "nozzle_temperature"), Some(&serde_json::json!(["240"])));
}

#[test]
fn a_user_preset_shadows_a_system_one_of_the_same_name() {
    let d = orca("shadow");
    d.write(
        "user/default/process/0.20mm Standard @Acme X1.json",
        r##"{"name": "0.20mm Standard @Acme X1", "inherits": "fdm_process_common", "compatible_printers": ["My Printer"], "wall_loops": "5"}"##,
    );
    let cfg = project_settings(&d.0, 1).unwrap();
    assert_eq!(get(&cfg, "wall_loops"), Some(&serde_json::json!("5")));
}

#[test]
fn only_user_default_is_indexed_not_a_cloud_user_folder() {
    let d = orca("user-id");
    std::fs::remove_file(d.0.join("user/default/machine/My Printer.json")).unwrap();
    d.write("user/1234567/machine/My Printer.json", r##"{"name": "My Printer", "inherits": "Acme X1 0.4 nozzle"}"##);
    assert_eq!(project_settings(&d.0, 1).unwrap_err(), "preset not found: My Printer");
}

#[test]
fn a_missing_datadir_is_an_error() {
    let d = Datadir::new("missing");
    let gone = d.0.join("OrcaSlicer");
    assert_eq!(project_settings(&gone, 1).unwrap_err(), format!("Orca datadir not found: {}", gone.display()));
}

#[test]
fn a_conf_without_a_machine_is_an_error() {
    let d = Datadir::new("no-machine");
    d.write("OrcaSlicer.conf", r##"{"presets": {"machine": ""}}"##);
    assert_eq!(project_settings(&d.0, 1).unwrap_err(), "no active machine preset in OrcaSlicer.conf");
}

#[test]
fn a_missing_conf_reads_as_python_s_os_error() {
    let d = Datadir::new("no-conf");
    let conf = d.0.join("OrcaSlicer.conf");
    assert_eq!(
        project_settings(&d.0, 1).unwrap_err(),
        format!("[Errno 2] No such file or directory: {}", repr_str(&conf.to_string_lossy()))
    );
}
