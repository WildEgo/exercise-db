use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use std::collections::BTreeMap;

use super::{LocalizedText, PaginationMeta, TranslationMode};

/// Whether the movement trains several joints or a single one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Mechanic {
    Compound,
    Isolation,
}

impl Mechanic {
    pub fn as_str(self) -> &'static str {
        match self {
            Mechanic::Compound => "compound",
            Mechanic::Isolation => "isolation",
        }
    }
}

impl std::fmt::Display for Mechanic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The fixed primary-muscle vocabulary accepted by the API. The order is also
/// the order used when returning secondary muscles.
pub const MUSCLE_VALUES: &[&str] = &[
    "chest",
    "back",
    "shoulders",
    "biceps",
    "triceps",
    "quads",
    "hamstrings",
    "glutes",
    "calves",
    "abs",
];

/// Equipment vocabulary accepted by the API.
pub const EQUIPMENT_VALUES: &[&str] = &[
    "barbell",
    "smith-machine",
    "dumbbell",
    "kettlebell",
    "machine",
    "cable",
    "band",
    "bodyweight",
];

/// Accepted provenance labels. `curated` marks rows written for this
/// catalogue; the others let a client flag a user-contributed row.
pub const DATA_QUALITY_VALUES: &[&str] = &[
    "curated",
    "verified",
    "estimated",
    "unverified",
    "low_confidence",
];

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ExerciseSummary {
    pub id: i64,
    pub name: String,
    /// Primary muscle, one of [`MUSCLE_VALUES`].
    pub muscle: String,
    pub equipment: String,
    pub mechanic: String,
    /// Whether the movement can be performed one side at a time.
    pub can_unilateral: bool,
    pub joint_tier: i64,
    pub aliases: Vec<String>,
    /// Every stored name by locale, present only with `?translations=all`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translations: Option<BTreeMap<String, String>>,
}

/// Lightweight link to another exercise, used for alternatives.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ExerciseReference {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ExerciseDetail {
    pub id: i64,
    pub name: String,
    /// Primary muscle, one of [`MUSCLE_VALUES`].
    pub muscle: String,
    pub equipment: String,
    pub mechanic: String,
    /// Whether the movement can be performed one side at a time.
    pub can_unilateral: bool,
    pub joint_tier: i64,
    pub form_cue: String,
    pub data_quality: String,
    pub aliases: Vec<String>,
    /// Secondary muscles, as values of [`MUSCLE_VALUES`].
    pub secondary_muscles: Vec<String>,
    pub alternatives: Vec<ExerciseReference>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PaginatedExercises {
    pub data: Vec<ExerciseSummary>,
    pub pagination: PaginationMeta,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ExerciseQueryParams {
    /// Free-form search across localized names and aliases.
    pub search: Option<String>,
    /// Primary muscle, e.g. `chest`.
    pub muscle: Option<String>,
    /// Equipment vocabulary value, e.g. `cable`.
    pub equipment: Option<String>,
    pub mechanic: Option<Mechanic>,
    /// `true` keeps only movements that can be done one side at a time.
    pub can_unilateral: Option<bool>,
    /// Exact joint-safety tier (1 = machine/cable, 3 = free weight).
    pub joint_tier: Option<i64>,
    /// Includes every tier at or below this value, e.g. `1` for machine-only.
    pub max_joint_tier: Option<i64>,
    pub page: Option<i64>,
    pub limit: Option<i64>,
    pub sort: Option<ExerciseSortField>,
    pub order: Option<SortOrder>,
    /// Set to `all` to embed every stored name in each item.
    pub translations: Option<TranslationMode>,
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ExerciseSortField {
    Id,
    Name,
    Muscle,
    Equipment,
    #[serde(rename = "joint_tier")]
    JointTier,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum SortOrder {
    #[default]
    Asc,
    Desc,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ExerciseCreateRequest {
    /// Primary muscle, one of [`MUSCLE_VALUES`].
    pub muscle: String,
    /// Localized name. A plain string is stored in the request language; use
    /// `{"i18n_key": "pt", "translation": "…"}` to target another locale.
    pub name: LocalizedText,
    /// Synonyms and gym slang; the full list is searchable.
    pub aliases: Option<Vec<String>>,
    /// One of [`EQUIPMENT_VALUES`].
    pub equipment: String,
    /// Defaults to `compound`.
    pub mechanic: Option<Mechanic>,
    /// Defaults to `false`.
    pub can_unilateral: Option<bool>,
    /// Joint-safety tier from 1 to 3; defaults to 2.
    pub joint_tier: Option<i64>,
    /// Coaching cue shown while the set is performed, at most 500 characters.
    pub form_cue: Option<String>,
    /// Secondary muscles, as values of [`MUSCLE_VALUES`].
    pub secondary_muscles: Option<Vec<String>>,
    /// Ids of exercises that can replace this one.
    pub alternatives: Option<Vec<i64>>,
}

/// All fields are optional; omitted fields keep their current value.
/// `aliases`, `secondary_muscles` and `alternatives` replace their previous set.
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ExerciseUpdateRequest {
    pub muscle: Option<String>,
    /// Updates the name in the request language, or in `i18n_key` when the
    /// object form is used.
    pub name: Option<LocalizedText>,
    pub aliases: Option<Vec<String>>,
    pub equipment: Option<String>,
    pub mechanic: Option<Mechanic>,
    pub can_unilateral: Option<bool>,
    pub joint_tier: Option<i64>,
    /// An empty string clears the cue. At most 500 characters.
    pub form_cue: Option<String>,
    pub data_quality: Option<String>,
    pub secondary_muscles: Option<Vec<String>>,
    pub alternatives: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EquipmentResponse {
    pub name: String,
    pub exercise_count: i64,
}
