use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{LocalizedText, TranslationMode, Translations};

/// One prescribed exercise inside a program day.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ProgramExercise {
    /// Id of the exercise in this catalogue.
    pub exercise_id: i64,
    pub name: String,
    pub muscle: String,
    pub form_cue: String,
    pub target_sets: i64,
    pub target_reps_min: i64,
    pub target_reps_max: i64,
    pub default_rir: i64,
    /// 1-based position inside the day.
    pub exercise_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ProgramDay {
    /// 1-based position of the day inside the program.
    pub day_index: i64,
    pub title: String,
    pub description: String,
    pub exercises: Vec<ProgramExercise>,
    /// Every stored title and description by locale, present only with
    /// `?translations=all`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translations: Option<Translations>,
}

/// A ready-to-run program a client can copy into its own plan tables.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ProgramResponse {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub days: Vec<ProgramDay>,
    /// Every stored name and description by locale, present only with
    /// `?translations=all`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translations: Option<Translations>,
}

/// `GET /programs` query parameters.
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ProgramListParams {
    /// Set to `all` to embed every stored translation in each program and day.
    pub translations: Option<TranslationMode>,
}

/// One exercise prescription inside a day being written.
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ProgramExerciseInput {
    /// Id of an exercise in this catalogue.
    pub exercise_id: i64,
    /// Defaults to 3.
    pub target_sets: Option<i64>,
    /// Defaults to 6.
    pub target_reps_min: Option<i64>,
    /// Defaults to 12.
    pub target_reps_max: Option<i64>,
    /// Defaults to 1.
    pub default_rir: Option<i64>,
}

/// One training day being written. Its position in `days` becomes `day_index`.
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ProgramDayInput {
    /// Localized day title. A plain string is stored in the request language.
    pub title: LocalizedText,
    #[serde(default)]
    pub description: Option<LocalizedText>,
    pub exercises: Vec<ProgramExerciseInput>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ProgramCreateRequest {
    /// Localized program name. A plain string is stored in the request language.
    pub name: LocalizedText,
    #[serde(default)]
    pub description: Option<LocalizedText>,
    /// Training days, in order.
    pub days: Vec<ProgramDayInput>,
}

/// All fields are optional; omitted fields keep their current value.
/// `days` replaces the whole schedule (titles, descriptions and prescriptions).
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ProgramUpdateRequest {
    /// Updates the name in the request language, or in `i18n_key` when the
    /// object form is used.
    pub name: Option<LocalizedText>,
    /// Updates the description in the request language, or in `i18n_key`.
    pub description: Option<LocalizedText>,
    pub days: Option<Vec<ProgramDayInput>>,
}
