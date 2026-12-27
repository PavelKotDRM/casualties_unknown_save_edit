use super::FieldSpec;
use crate::game_data::runtime::RuntimeSlice;

pub const LIMB_FIELDS: RuntimeSlice<FieldSpec> = RuntimeSlice(|data| &data.limb_fields);

pub fn limb_field(key: &str) -> Option<FieldSpec> {
    LIMB_FIELDS.iter().find(|field| field.key == key)
}

/// A serialized limb slot, read from the player's body prefab.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LimbDef {
    pub object: &'static str,
    pub name: &'static str,
}

pub const LIMBS: RuntimeSlice<LimbDef> = RuntimeSlice(|data| &data.limbs);
