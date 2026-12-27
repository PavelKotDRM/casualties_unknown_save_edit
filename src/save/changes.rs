//! Reversible field edits. Array length changes keep that array together.
use crate::json::{PathSeg, get_path_mut, path_to_string};
use serde_json::Value;

#[derive(Debug)]
pub struct Change {
    pub path: Vec<PathSeg>,
    pub before: Option<Value>,
    pub after: Option<Value>,
    position: usize,
}

impl Change {
    pub fn label(&self) -> String {
        path_to_string(&self.path)
    }
    pub fn apply(&self, doc: &mut Value, forward: bool) {
        let value = if forward { &self.after } else { &self.before };
        if let Some((PathSeg::Key(key), parents)) = self.path.split_last()
            && let Some(map) = get_path_mut(doc, parents).and_then(Value::as_object_mut)
        {
            match value {
                Some(v) if !map.contains_key(key) => {
                    map.shift_insert(self.position.min(map.len()), key.clone(), v.clone());
                }
                Some(v) => {
                    map.insert(key.clone(), v.clone());
                }
                None => {
                    map.shift_remove(key);
                }
            }
        } else if let (Some(slot), Some(v)) = (get_path_mut(doc, &self.path), value) {
            slot.clone_from(v);
        }
    }
    fn root_key(&self) -> &str {
        match self.path.first() {
            Some(PathSeg::Key(s)) => s,
            _ => "",
        }
    }
}

/// Keep parallel lists synchronized when selectively reverting structural edits.
pub fn revert_change(doc: &mut Value, changes: &[Change], index: usize) {
    let chosen = &changes[index];
    let pair = match chosen.root_key() {
        "items" | "itemComponents" => Some(["items", "itemComponents"]),
        "limbs" | "limbComponents" => Some(["limbs", "limbComponents"]),
        _ => None,
    };
    if let Some(keys) = pair
        && changes.iter().any(|c| {
            keys.contains(&c.root_key())
                && (c.path.len() == 1
                    || matches!(c.path.last(),Some(PathSeg::Key(key)) if key=="id"))
        })
    {
        for c in changes
            .iter()
            .rev()
            .filter(|c| keys.contains(&c.root_key()))
        {
            c.apply(doc, false);
        }
    } else {
        chosen.apply(doc, false);
    }
}

pub fn changes(old: &Value, new: &Value) -> Vec<Change> {
    let mut list = Vec::new();
    walk(Some(old), Some(new), &mut Vec::new(), 0, &mut list);
    list
}
fn walk(
    old: Option<&Value>,
    new: Option<&Value>,
    path: &mut Vec<PathSeg>,
    position: usize,
    out: &mut Vec<Change>,
) {
    if old == new {
        return;
    }
    match (old, new) {
        (Some(Value::Object(a)), Some(Value::Object(b))) => {
            // Delete from right to left so undo restores insertion order.
            for (i, (key, val)) in a.iter().enumerate().rev() {
                path.push(PathSeg::Key(key.clone()));
                walk(Some(val), b.get(key), path, i, out);
                path.pop();
            }
            for (i, (key, val)) in b.iter().enumerate() {
                if !a.contains_key(key) {
                    path.push(PathSeg::Key(key.clone()));
                    walk(None, Some(val), path, i, out);
                    path.pop();
                }
            }
        }
        (Some(Value::Array(a)), Some(Value::Array(b))) if a.len() == b.len() => {
            for (i, (left, right)) in a.iter().zip(b).enumerate() {
                path.push(PathSeg::Index(i));
                walk(Some(left), Some(right), path, i, out);
                path.pop();
            }
        }
        _ => out.push(Change {
            path: path.clone(),
            before: old.cloned(),
            after: new.cloned(),
            position,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn reverses_keys_arrays_null_and_nested_edits() {
        let old = json!({"a":1,"b":null,"c":{"k":2},"d":[1,2],"e":[0,1]});
        let new = json!({"c":{"k":3},"f":0,"d":[2,1],"e":[0,1,2]});
        let patches = changes(&old, &new);
        let mut data = old.clone();
        for p in &patches {
            p.apply(&mut data, true);
        }
        assert_eq!(data.to_string(), new.to_string());
        for p in patches.iter().rev() {
            p.apply(&mut data, false);
        }
        assert_eq!(data.to_string(), old.to_string());
    }
    #[test]
    fn reverting_a_removed_item_restores_its_components_only() {
        let old = json!({"items":[{"id":"a"}],"itemComponents":[{"x":1}],"layer":1});
        let mut new = json!({"items":[],"itemComponents":[],"layer":2});
        let patches = changes(&old, &new);
        let idx = patches
            .iter()
            .position(|p| p.root_key() == "items")
            .unwrap();
        revert_change(&mut new, &patches, idx);
        assert_eq!(new["items"], old["items"]);
        assert_eq!(new["itemComponents"], old["itemComponents"]);
        assert_eq!(new["layer"], 2);
    }
}
