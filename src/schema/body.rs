use super::{FieldGroup, FieldSpec};
use crate::game_data::runtime::RuntimeSlice;

/// Serialized scalar body fields discovered from `[JsonProperty]` metadata.
/// Unknown bounds are deliberately unbounded, not guessed from an old build.
pub const BODY_GROUPS: RuntimeSlice<FieldGroup> = RuntimeSlice(|data| &data.body_groups);

pub fn body_field(key: &str) -> Option<FieldSpec> {
    BODY_GROUPS
        .into_iter()
        .find_map(|group| group.fields.iter().find(|field| field.key == key).copied())
}
