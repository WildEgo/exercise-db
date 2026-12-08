use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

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
}

/// A ready-to-run program a client can copy into its own plan tables.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ProgramResponse {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub days: Vec<ProgramDay>,
}
