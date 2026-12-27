use super::*;
use serde_json::{Value, json};
use std::{fs, path::PathBuf, time::SystemTime};

fn sample() -> Value {
    json!({
        "body": {"bloodVolume": 100.0, "corpsesSeen": 12, "skills": {"STR": 13}},
        "limbs": [{"skinHealth": 88.66524}],
        "items": [{"id": "waterbottle", "wearSlot": null, "label": "Фляга"}],
        "runTime": 7348.6626
    })
}

#[test]
fn slot_discovery_includes_legacy_and_guid_runs_in_game_order() {
    let dir = tempfile::tempdir().unwrap();
    let slots = || SaveSlots::discover(Some(dir.path().to_owned()));
    assert!(slots().entries.is_empty());
    let legacy = dir.path().join(SAVE_FILE_NAME);
    let mut run = sample();
    run["cId"] = json!(123);
    let bytes = encode(&run, SaveFormat::Gzip);
    fs::write(&legacy, &bytes).unwrap();
    fs::File::options()
        .write(true)
        .open(&legacy)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(86400))
        .unwrap();
    fs::write(dir.path().join("settings.json"), &bytes).unwrap();
    fs::write(dir.path().join("interrupted.sv.tmp"), &bytes).unwrap();
    fs::create_dir(dir.path().join("folder.sv")).unwrap();
    assert_eq!(slots().single_path(), Some(legacy.as_path()));
    assert!(!backup_dir(&legacy).exists());

    let name = new_slot_name();
    let guid = uuid::Uuid::parse_str(name.strip_suffix(".sv").unwrap()).unwrap();
    assert_eq!(guid.get_version_num(), 4);
    assert_ne!(name, new_slot_name());
    let current = dir.path().join(name);
    fs::write(&current, &bytes).unwrap();
    create_backup(&legacy).unwrap();
    let snapshot = slots();
    assert!(snapshot.error.is_none());
    assert!(snapshot.single_path().is_none());
    assert_eq!(snapshot.entries.len(), 2);
    assert_eq!(snapshot.entries[0].path, current);
    assert_eq!(snapshot.entries[1].path, legacy);
    assert_eq!(
        snapshot.entries[0].summary.as_ref().unwrap().character_id,
        Some(123)
    );

    let broken = dir.path().join("broken.SV");
    fs::write(&broken, b"broken").unwrap();
    let mut snapshot = slots();
    assert_eq!(snapshot.entries.len(), 3);
    assert_eq!(
        snapshot
            .entries
            .iter()
            .filter(|s| s.summary.is_err())
            .count(),
        1
    );
    fs::write(&broken, &bytes).unwrap();
    fs::remove_file(&current).unwrap();
    snapshot.refresh();
    assert_eq!(snapshot.entries.len(), 2);
    assert!(
        snapshot
            .entries
            .iter()
            .all(|slot| slot.summary.is_ok() && slot.path != current)
    );
    assert_eq!(list_backups(&legacy).len(), 1);
}

#[test]
fn duplicate_slot_is_independent_and_preserves_original_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("save.sv");
    let bytes = encode(&sample(), SaveFormat::Gzip);
    fs::write(&source, &bytes).unwrap();
    let copy = duplicate_slot(&source).unwrap();
    assert_ne!(copy, source);
    assert_eq!(fs::read(&copy).unwrap(), bytes);
    fs::write(copy, b"other").unwrap();
    assert_eq!(fs::read(&source).unwrap(), bytes);
}

#[test]
fn save_as_preserves_exact_source_bytes_and_backs_up_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.sv");
    let target = dir.path().join("other.sv");
    let mut gzip = encode(&sample(), SaveFormat::Gzip);
    gzip[4..8].copy_from_slice(&12345678_u32.to_le_bytes());
    let mut plain = b"\xef\xbb\xbf".to_vec();
    plain.extend(to_pretty_json(&sample()).as_bytes());
    for (bytes, format) in [(gzip, SaveFormat::Gzip), (plain, SaveFormat::PlainJson)] {
        fs::write(&source, &bytes).unwrap();
        fs::write(&target, b"old slot").unwrap();
        let mut file = SaveFile::load(&source).unwrap();
        let before = fs::metadata(&source).unwrap().modified().unwrap();
        assert_eq!(file.write().unwrap(), None);
        assert_eq!(fs::metadata(&source).unwrap().modified().unwrap(), before);
        let backup = file.write_as(&target, format).unwrap().unwrap();
        assert_eq!(backup_source(&backup).unwrap(), target);
        assert_eq!(fs::read(backup).unwrap(), b"old slot");
        assert_eq!(fs::read(&source).unwrap(), bytes);
        assert_eq!(fs::read(&target).unwrap(), bytes);
        assert_eq!(file.path, target);
        assert!(!file.changed_on_disk());
    }
}

#[test]
fn json_export_cannot_overwrite_a_slot_or_the_open_json() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("input.json");
    let slot = dir.path().join("other.SV");
    let export = dir.path().join("copy.json");
    let original = encode(&sample(), SaveFormat::PlainJson);
    fs::write(&source, &original).unwrap();
    fs::write(&slot, b"another run").unwrap();
    let mut file = SaveFile::load(&source).unwrap();
    file.data["runTime"] = json!(44);
    assert!(file.export_json(&source).is_err());
    assert!(file.export_json(&slot).is_err());
    file.export_json(&export).unwrap();
    assert_eq!(fs::read(slot).unwrap(), b"another run");
    assert_eq!(fs::read(source).unwrap(), original);
    assert_eq!(
        fs::read_to_string(export).unwrap(),
        to_pretty_json(&file.data)
    );
    assert!(!file.changed_on_disk());
}

#[test]
fn unsafe_edits_and_colliding_temporary_files_cannot_replace_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("slot.sv");
    let bytes = encode(&sample(), SaveFormat::Gzip);
    fs::write(&path, &bytes).unwrap();
    let mut file = SaveFile::load(&path).unwrap();
    file.data["itemComponents"] = json!([]);
    assert!(matches!(file.write(), Err(SaveError::NotASave(_))));
    file.data["itemComponents"] = json!([{}]);
    let temp = dir.path().join("slot.sv.tmp");
    fs::write(&temp, b"another writer").unwrap();
    assert!(file.write().is_err());
    assert_eq!(fs::read(temp).unwrap(), b"another writer");
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(file.disk_bytes, bytes);
}

#[test]
fn unrelated_files_in_a_backup_folder_are_not_cleanup_candidates() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("run_2026-02-13_part_2.sv");
    fs::write(&path, b"original").unwrap();
    let backup = create_backup(&path).unwrap();
    assert_eq!(backup_source(&backup).unwrap(), path);
    for name in [
        "notes.txt",
        "a_2026-02-13_extra.sv",
        "b_2026-23-32_18-30-02.sv",
    ] {
        let extra = backup_dir(&path).join(name);
        fs::write(&extra, b"unrelated").unwrap();
        assert_eq!(backup_source(&extra), None);
        assert!(delete_backup(&extra).is_err());
        assert!(extra.exists());
    }
    assert_eq!(list_backups(&path).len(), 1);
}

#[test]
fn new_game_generation_does_not_fabricate_game_defaults() {
    assert!(!can_create_new_game());
    assert!(try_new_game_data().is_err());
}

#[test]
fn gzip_round_trip_preserves_document_and_order() {
    let value = sample();
    let bytes = encode(&value, SaveFormat::Gzip);
    assert_eq!(&bytes[..2], &[0x1f, 0x8b]);
    let (decoded, format) = decode(&bytes).unwrap();
    assert_eq!(format, SaveFormat::Gzip);
    assert_eq!(decoded, value);
    let keys: Vec<_> = decoded.as_object().unwrap().keys().cloned().collect();
    assert_eq!(keys, ["body", "limbs", "items", "runTime"]);
    let text = crate::json::to_ascii_json(&decoded);
    assert!(text.contains("\"skinHealth\":88.66524"));
    assert!(text.contains("\"bloodVolume\":100.0"));
}

#[test]
fn plain_json_with_bom_is_accepted() {
    let mut bytes = b"\xEF\xBB\xBF".to_vec();
    bytes.extend(serde_json::to_vec(&sample()).unwrap());
    assert_eq!(decode(&bytes).unwrap().1, SaveFormat::PlainJson);
}

#[test]
fn non_save_json_is_rejected() {
    assert!(matches!(decode(b"{\"a\":1}"), Err(SaveError::NotASave(_))));
    assert!(matches!(decode(b"not json"), Err(SaveError::Json(_))));
}

#[test]
fn write_backs_up_externally_modified_file() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SAVE_FILE_NAME);
    fs::write(&path, encode(&sample(), SaveFormat::Gzip)).unwrap();
    let first = create_backup(&path).unwrap();
    assert!(first.starts_with(backup_dir(&path)));
    let mut save = SaveFile::load(&path).unwrap();
    save.data["runTime"] = json!(1.0);
    assert_eq!(save.write().unwrap(), None);
    fs::write(&path, encode(&sample(), SaveFormat::Gzip)).unwrap();
    let SaveError::Conflict(Some(reviewed)) = save.write().unwrap_err() else {
        panic!("missed conflict")
    };
    assert_eq!(fs::read(&path).unwrap(), reviewed);
    fs::write(&path, b"changed again").unwrap();
    assert!(matches!(
        save.replace_reviewed(Some(&reviewed)),
        Err(SaveError::Conflict(_))
    ));
    assert_eq!(fs::read(&path).unwrap(), b"changed again");
    let backup = save
        .replace_reviewed(Some(b"changed again"))
        .unwrap()
        .unwrap();
    assert_eq!(fs::read(backup).unwrap(), b"changed again");
    assert_eq!(SaveFile::load(&path).unwrap().data["runTime"], json!(1.0));
    assert_eq!(list_backups(&path).len(), 2);
}

#[test]
fn backups_can_only_be_edited_as_an_independent_copy() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(new_slot_name());
    let bytes = encode(&sample(), SaveFormat::Gzip);
    fs::write(&path, &bytes).unwrap();
    let backup = create_backup(&path).unwrap();
    let mut file = SaveFile::load(&backup).unwrap();
    file.data["runTime"] = json!(44);
    assert!(matches!(file.write(), Err(SaveError::ProtectedBackup)));
    file.write_as(&dir.path().join(new_slot_name()), SaveFormat::Gzip)
        .unwrap();
    assert_eq!(fs::read(backup).unwrap(), bytes);
}

#[test]
fn backups_know_their_save_and_only_backups_can_be_deleted() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("my_run.sv");
    // Backup management is independent of the save format.
    fs::write(&path, b"backup source").unwrap();
    let first = create_backup(&path).unwrap();
    let second = create_backup(&path).unwrap();
    assert_ne!(first, second);
    assert_eq!(backup_source(&first), Some(path.clone()));
    assert_eq!(backup_source(&second), Some(path.clone()));
    assert_eq!(backup_source(&path), None);
    assert!(delete_backup(&path).is_err());
    assert!(path.exists());
    delete_backup(&first).unwrap();
    assert_eq!(list_backups(&path).len(), 1);
}

#[test]
fn restore_preserves_existing_save_and_original_backup_bytes() {
    for format in [SaveFormat::Gzip, SaveFormat::PlainJson] {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("my_run.sv");
        let original = encode(&sample(), format);
        fs::write(&path, &original).unwrap();
        let backup = create_backup(&path).unwrap();
        let mut newer = sample();
        newer["runTime"] = json!(1);
        let current = encode(&newer, format);
        fs::write(&path, &current).unwrap();

        let (file, previous) = restore_backup(&backup, &path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(fs::read(previous.unwrap()).unwrap(), current);
        assert_eq!(fs::read(&backup).unwrap(), original);
        assert_eq!(file.path, path);
        assert_eq!(file.data, sample());
        assert!(!file.changed_on_disk());

        fs::remove_file(&path).unwrap();
        let (_, previous) = restore_backup(&backup, &path).unwrap();
        assert!(previous.is_none());
        assert_eq!(fs::read(&path).unwrap(), original);
    }
}

#[test]
fn restore_rejects_bad_or_non_backup_files_without_touching_target() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("save.sv");
    let other = directory.path().join("other.sv");
    let current = encode(&sample(), SaveFormat::Gzip);
    fs::write(&path, &current).unwrap();
    fs::write(&other, &current).unwrap();
    let other_backup = create_backup(&other).unwrap();
    let bad = create_backup(&path).unwrap();
    fs::write(&bad, b"not a save").unwrap();

    let unrelated = backup_dir(&path).join("unrelated.sv");
    fs::write(&unrelated, &current).unwrap();
    assert!(restore_backup(&unrelated, &path).is_err());
    assert!(restore_backup(&other, &path).is_err());
    assert!(restore_backup(&bad, &path).is_err());
    assert_eq!(fs::read(&path).unwrap(), current);
    assert_eq!(list_backups(&path).len(), 2);
    restore_backup(&other_backup, &path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), current);
}

#[test]
fn extensionless_saves_have_restorable_backups() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("save");
    fs::write(&path, encode(&sample(), SaveFormat::PlainJson)).unwrap();
    let backup = create_backup(&path).unwrap();
    assert_eq!(list_backups(&path).len(), 1);
    fs::remove_file(&path).unwrap();
    restore_backup(&backup, &path).unwrap();
    assert_eq!(SaveFile::load(&path).unwrap().data, sample());
}

#[test]
fn restore_write_failure_preserves_current_save_and_its_backup() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("save.sv");
    let original = encode(&sample(), SaveFormat::Gzip);
    fs::write(&path, &original).unwrap();
    let backup = create_backup(&path).unwrap();
    let mut newer = sample();
    newer["runTime"] = json!(123);
    let current = encode(&newer, SaveFormat::Gzip);
    fs::write(&path, &current).unwrap();
    fs::create_dir(directory.path().join("save.sv.tmp")).unwrap();

    assert!(restore_backup(&backup, &path).is_err());
    assert_eq!(fs::read(&path).unwrap(), current);
    assert!(
        list_backups(&path)
            .iter()
            .any(|entry| { entry.path != backup && fs::read(&entry.path).unwrap() == current })
    );
}

#[test]
fn summary_reads_the_run_overview() {
    let summary = SaveSummary::of(&sample());
    assert_eq!(summary.items, 1);
    assert_eq!(summary.run_time, Some(7348.6626));
    assert_eq!(summary.blood, Some(100.0));
    assert_eq!(summary.skills.len(), crate::schema::SKILLS.len());
    assert_eq!(summary.biome, None);
}

#[test]
fn cleanup_rules_pick_the_old_backups() {
    let now = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(100 * 86_400);
    let day = |days: u64| Some(now - std::time::Duration::from_secs(days * 86_400));
    let list: Vec<_> = [day(0), day(2), day(10), None]
        .into_iter()
        .enumerate()
        .map(|(index, modified)| BackupInfo {
            path: PathBuf::from(format!("b{index}")),
            modified,
            size: 0,
        })
        .collect();
    let names = |paths: Vec<PathBuf>| {
        paths
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(old_backups(&list, Cleanup::KeepNewest(2), now)),
        ["b2", "b3"]
    );
    assert!(old_backups(&list, Cleanup::KeepNewest(9), now).is_empty());
    assert_eq!(
        names(old_backups(&list, Cleanup::OlderThanDays(1), now)),
        ["b1", "b2"]
    );
    assert_eq!(
        names(old_backups(&list, Cleanup::OlderThanDays(0), now)),
        ["b1", "b2"]
    );
}
