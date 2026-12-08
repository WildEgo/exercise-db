use sea_orm::{
    ConnectionTrait, DatabaseBackend, DatabaseConnection, DbErr, FromQueryResult, Statement,
};

use crate::models::program::{ProgramDay, ProgramExercise, ProgramResponse};

const PROGRAM_NAME_SQL: &str = "COALESCE(
    (
        SELECT pl.name
        FROM program_locales pl
        WHERE pl.program_id = p.id
        ORDER BY CASE WHEN pl.locale = ?1 THEN 0 ELSE 1 END, pl.id ASC
        LIMIT 1
    ),
    ''
)";
const PROGRAM_DESCRIPTION_SQL: &str = "COALESCE(
    (
        SELECT pl.description
        FROM program_locales pl
        WHERE pl.program_id = p.id
        ORDER BY CASE WHEN pl.locale = ?1 THEN 0 ELSE 1 END, pl.id ASC
        LIMIT 1
    ),
    ''
)";
const DAY_TITLE_SQL: &str = "COALESCE(
    (
        SELECT dl.name
        FROM program_day_locales dl
        WHERE dl.day_id = d.id
        ORDER BY CASE WHEN dl.locale = ?1 THEN 0 ELSE 1 END, dl.id ASC
        LIMIT 1
    ),
    ''
)";
const DAY_DESCRIPTION_SQL: &str = "COALESCE(
    (
        SELECT dl.description
        FROM program_day_locales dl
        WHERE dl.day_id = d.id
        ORDER BY CASE WHEN dl.locale = ?1 THEN 0 ELSE 1 END, dl.id ASC
        LIMIT 1
    ),
    ''
)";

#[derive(Debug, FromQueryResult)]
struct ProgramRow {
    id: i64,
    name: String,
    description: String,
}

#[derive(Debug, FromQueryResult)]
struct DayRow {
    id: i64,
    day_index: i64,
    title: String,
    description: String,
}

#[derive(Debug, FromQueryResult)]
struct EntryRow {
    exercise_id: i64,
    name: String,
    muscle: String,
    form_cue: String,
    target_sets: i64,
    target_reps_min: i64,
    target_reps_max: i64,
    default_rir: i64,
    exercise_order: i64,
}

pub async fn list(db: &DatabaseConnection, locale: &str) -> Result<Vec<ProgramResponse>, DbErr> {
    let sql = format!(
        "SELECT p.id, {PROGRAM_NAME_SQL} AS name, {PROGRAM_DESCRIPTION_SQL} AS description
         FROM programs p
         ORDER BY p.id ASC"
    );

    let rows = db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            sql,
            [locale.into()],
        ))
        .await?;

    let mut programs = Vec::with_capacity(rows.len());
    for row in rows {
        programs.push(ProgramRow::from_query_result(&row, "")?);
    }

    let mut result = Vec::with_capacity(programs.len());
    for program in programs {
        result.push(load(db, locale, program).await?);
    }
    Ok(result)
}

pub async fn get(
    db: &DatabaseConnection,
    locale: &str,
    id: i64,
) -> Result<Option<ProgramResponse>, DbErr> {
    let sql = format!(
        "SELECT p.id, {PROGRAM_NAME_SQL} AS name, {PROGRAM_DESCRIPTION_SQL} AS description
         FROM programs p
         WHERE p.id = ?2
         LIMIT 1"
    );

    let row = db
        .query_one_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            sql,
            [locale.into(), id.into()],
        ))
        .await?;

    let Some(row) = row else {
        return Ok(None);
    };
    let program = ProgramRow::from_query_result(&row, "")?;
    Ok(Some(load(db, locale, program).await?))
}

async fn load(
    db: &DatabaseConnection,
    locale: &str,
    program: ProgramRow,
) -> Result<ProgramResponse, DbErr> {
    let days_sql = format!(
        "SELECT
            d.id,
            d.day_index,
            {DAY_TITLE_SQL} AS title,
            {DAY_DESCRIPTION_SQL} AS description
         FROM program_days d
         WHERE d.program_id = ?2
         ORDER BY d.day_index ASC"
    );

    let day_rows = db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            days_sql,
            [locale.into(), program.id.into()],
        ))
        .await?;

    let mut days = Vec::with_capacity(day_rows.len());
    for day_row in day_rows {
        let day = DayRow::from_query_result(&day_row, "")?;
        let exercises = load_exercises(db, locale, day.id).await?;
        days.push(ProgramDay {
            day_index: day.day_index,
            title: day.title,
            description: day.description,
            exercises,
        });
    }

    Ok(ProgramResponse {
        id: program.id,
        name: program.name,
        description: program.description,
        days,
    })
}

async fn load_exercises(
    db: &DatabaseConnection,
    locale: &str,
    day_id: i64,
) -> Result<Vec<ProgramExercise>, DbErr> {
    let sql = r#"
        SELECT
            pe.exercise_id,
            COALESCE(loc.name, en.name, '') AS name,
            e.muscle,
            e.form_cue,
            pe.target_sets,
            pe.target_reps_min,
            pe.target_reps_max,
            pe.default_rir,
            pe.exercise_order
        FROM program_exercises pe
        JOIN exercises e ON e.id = pe.exercise_id
        LEFT JOIN (
            SELECT exercise_id, name FROM exercise_locales WHERE locale = ?1
        ) loc ON loc.exercise_id = e.id
        LEFT JOIN (
            SELECT exercise_id, name FROM exercise_locales WHERE locale = 'en'
        ) en ON en.exercise_id = e.id
        WHERE pe.day_id = ?2
        ORDER BY pe.exercise_order ASC
    "#;

    let rows = db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            sql,
            [locale.into(), day_id.into()],
        ))
        .await?;

    let mut exercises = Vec::with_capacity(rows.len());
    for row in rows {
        let entry = EntryRow::from_query_result(&row, "")?;
        exercises.push(ProgramExercise {
            exercise_id: entry.exercise_id,
            name: entry.name,
            muscle: entry.muscle,
            form_cue: entry.form_cue,
            target_sets: entry.target_sets,
            target_reps_min: entry.target_reps_min,
            target_reps_max: entry.target_reps_max,
            default_rir: entry.default_rir,
            exercise_order: entry.exercise_order,
        });
    }
    Ok(exercises)
}
