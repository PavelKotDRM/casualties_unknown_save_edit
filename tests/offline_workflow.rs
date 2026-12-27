//! Public-API workflows with synthetic data, always runnable without Unity or Steam.
use cu_save_editor::{
    model,
    save::{self, SaveError, SaveFile, SaveFormat, SaveSlots},
};
use serde_json::{Value, json};
use std::fs;

fn run() -> Value {
    json!({"character":0,"cId":238,"biome":2,"body":{"skills":{"INT":4},"bloodVolume":84.0},
        "limbs":[{"pain":12.0}],"limbComponents":[{}],
        "items":[{"id":"test-bag","slot":0,"condition":0.2},{"id":"test-item","slot":0,"condition":0.6}],
        "itemComponents":[{},{"unknown":{"durability":20}}],
        "runTime":12,"runSettings":[{"Item1":"mod","Item2":"keep"}],
        "savedRecipeData":{"saved":[{"Item1":true,"Item2":10}]},"cheatedSave":false,
        "unknown":{"label":"Тест","flags":[1,2,null]}})
}

#[test]
fn edit_copy_compare_and_restore_after_consuming_slot() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("save.sv");
    let bytes = save::encode(&run(), SaveFormat::Gzip);
    fs::write(&source, &bytes).unwrap();
    let mut list = SaveSlots::discover(Some(temp.path().to_owned()));
    assert_eq!(list.single_path(), Some(source.as_path()));
    let copy = save::duplicate_slot(&source).unwrap();
    let backup = save::create_backup(&copy).unwrap();
    let mut file = SaveFile::load(&copy).unwrap();
    assert_eq!(
        model::repair_selected(&mut file.data, |index| index == 1).unwrap(),
        1
    );
    file.data["body"]["skills"]["INT"] = 8.into();
    file.data["cheatedSave"] = true.into();
    let changes = save::changes(&run(), &file.data);
    assert_eq!(changes.len(), 3);
    let skill = changes
        .iter()
        .position(|c| c.label() == "$.body.skills.INT")
        .unwrap();
    save::revert_change(&mut file.data, &changes, skill);
    file.write().unwrap();
    assert_eq!(file.data["body"]["skills"]["INT"], 4);
    assert_eq!(file.data["items"][0]["condition"], 0.2);
    assert_eq!(file.data["items"][1]["condition"], 1.0);
    assert_eq!(file.data["unknown"], run()["unknown"]);
    list.refresh();
    assert_eq!(list.entries.len(), 2);
    assert!(
        list.entries
            .iter()
            .any(|slot| slot.summary.as_ref().unwrap().cheated)
    );
    assert_eq!(fs::read(&source).unwrap(), bytes);
    fs::remove_file(&copy).unwrap();
    assert!(matches!(file.write(), Err(SaveError::Conflict(None))));
    let (restored, previous) = save::restore_backup(&backup, &copy).unwrap();
    assert!(previous.is_none());
    assert_eq!(restored.disk_bytes, bytes);
}

#[test]
fn stale_writer_cannot_replace_the_latest_save_without_a_decision() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join(save::new_slot_name());
    fs::write(&path, save::encode(&run(), SaveFormat::Gzip)).unwrap();
    let mut left = SaveFile::load(&path).unwrap();
    let mut right = SaveFile::load(&path).unwrap();
    right.data["runTime"] = 99.into();
    right.write().unwrap();
    assert!(matches!(left.write(), Err(SaveError::Conflict(Some(_)))));
    assert_eq!(fs::read(&path).unwrap(), right.disk_bytes);
    left.data["runTime"] = 73.into();
    let backup = left
        .replace_reviewed(Some(&right.disk_bytes))
        .unwrap()
        .unwrap();
    assert_eq!(fs::read(backup).unwrap(), right.disk_bytes);
    assert_eq!(SaveFile::load(&path).unwrap().data["runTime"], 73);
}

#[test]
fn invalid_types_can_be_inspected_but_not_written_or_restored() {
    let temp = tempfile::tempdir().unwrap();
    let bad = temp.path().join("damaged.sv");
    let mut doc = run();
    doc["character"] = "wrong".into();
    doc["runSettings"] = 42.into();
    fs::write(&bad, save::encode(&doc, SaveFormat::PlainJson)).unwrap();
    let mut file = SaveFile::load(&bad).unwrap();
    assert_eq!(
        save::inspect(&file.data)
            .iter()
            .filter(|i| i.blocking)
            .count(),
        2
    );
    assert!(file.write().is_err());
    let backup = save::create_backup(&bad).unwrap();
    fs::write(&bad, save::encode(&run(), SaveFormat::Gzip)).unwrap();
    assert!(save::restore_backup(&backup, &bad).is_err());
    assert_eq!(SaveFile::load(&bad).unwrap().data, run());
}
