use std::collections::{BTreeMap, HashMap, HashSet};

use sea_orm::{
    ConnectionTrait, DatabaseBackend, DatabaseConnection, DbErr, FromQueryResult, Statement,
    TransactionTrait, Value,
};

use crate::{
    models::{
        LocalizedText, Translations,
        program::{
            ProgramCreateRequest, ProgramDay, ProgramDayInput, ProgramExercise,
            ProgramExerciseInput, ProgramListParams, ProgramResponse, ProgramUpdateRequest,
        },
    },
    services::MutationError,
    utils::validate_name,
};

const MAX_DESCRIPTION: usize = 2000;

/// Keeps multi-row writes under SQLite's bind-variable limit.
const MAX_WRITE_PARAMS: usize = 900;

const PROGRAM_NAME_SQL: &str = "COALESCE(
    (
        SELECT pl.name
        FROM program_locales pl
        WHERE pl.program_id = p.id
        ORDER BY CASE WHEN pl.locale = $1 THEN 0 ELSE 1 END, pl.id ASC
        LIMIT 1
    ),
    ''
)";
const PROGRAM_DESCRIPTION_SQL: &str = "COALESCE(
    (
        SELECT pl.description
        FROM program_locales pl
        WHERE pl.program_id = p.id
        ORDER BY CASE WHEN pl.locale = $1 THEN 0 ELSE 1 END, pl.id ASC
        LIMIT 1
    ),
    ''
)";
const DAY_TITLE_SQL: &str = "COALESCE(
    (
        SELECT dl.name
        FROM program_day_locales dl
        WHERE dl.day_id = d.id
        ORDER BY CASE WHEN dl.locale = $1 THEN 0 ELSE 1 END, dl.id ASC
        LIMIT 1
    ),
    ''
)";
const DAY_DESCRIPTION_SQL: &str = "COALESCE(
    (
        SELECT dl.description
        FROM program_day_locales dl
        WHERE dl.day_id = d.id
        ORDER BY CASE WHEN dl.locale = $1 THEN 0 ELSE 1 END, dl.id ASC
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
    program_id: i64,
    id: i64,
    day_index: i64,
    title: String,
    description: String,
}

#[derive(Debug, FromQueryResult)]
struct EntryRow {
    day_id: i64,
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

pub async fn list(
    db: &DatabaseConnection,
    locale: &str,
    params: ProgramListParams,
) -> Result<Vec<ProgramResponse>, DbErr> {
    let sql = format!(
        "SELECT p.id, {PROGRAM_NAME_SQL} AS name, {PROGRAM_DESCRIPTION_SQL} AS description
         FROM programs p
         ORDER BY p.id ASC"
    );

    let rows = db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            [locale.into()],
        ))
        .await?;

    let mut programs = Vec::with_capacity(rows.len());
    for row in rows {
        programs.push(ProgramRow::from_query_result(&row, "")?);
    }

    let mut result = load_many(db, locale, programs).await?;
    if params.translations.is_some() {
        attach_translations(db, &mut result).await?;
    }
    Ok(result)
}

/// Embeds every stored program and day text in the listed programs.
async fn attach_translations(
    db: &DatabaseConnection,
    programs: &mut [ProgramResponse],
) -> Result<(), DbErr> {
    let ids = programs
        .iter()
        .map(|program| program.id)
        .collect::<Vec<_>>();
    if ids.is_empty() {
        return Ok(());
    }

    let placeholders = (1..=ids.len())
        .map(|index| format!("${index}"))
        .collect::<Vec<_>>()
        .join(", ");
    let values = ids.iter().map(|id| Value::from(*id)).collect::<Vec<_>>();

    let program_sql = format!(
        "SELECT program_id, locale, name, description FROM program_locales \
         WHERE program_id IN ({placeholders})"
    );
    let mut program_texts: BTreeMap<i64, Translations> = BTreeMap::new();
    for row in db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            program_sql,
            values.clone(),
        ))
        .await?
    {
        let id: i64 = row.try_get("", "program_id")?;
        let locale: String = row.try_get("", "locale")?;
        let name: String = row.try_get("", "name")?;
        let description: String = row.try_get("", "description")?;
        let fields = program_texts.entry(id).or_default();
        fields
            .entry("name".to_owned())
            .or_default()
            .insert(locale.clone(), name);
        fields
            .entry("description".to_owned())
            .or_default()
            .insert(locale, description);
    }

    let day_sql = format!(
        "SELECT pd.program_id, pd.day_index, dl.locale, dl.name, dl.description \
         FROM program_day_locales dl \
         JOIN program_days pd ON pd.id = dl.day_id \
         WHERE pd.program_id IN ({placeholders})"
    );
    let mut day_texts: BTreeMap<(i64, i64), Translations> = BTreeMap::new();
    for row in db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            day_sql,
            values,
        ))
        .await?
    {
        let program_id: i64 = row.try_get("", "program_id")?;
        let day_index: i64 = row.try_get("", "day_index")?;
        let locale: String = row.try_get("", "locale")?;
        let title: String = row.try_get("", "name")?;
        let description: String = row.try_get("", "description")?;
        let fields = day_texts.entry((program_id, day_index)).or_default();
        fields
            .entry("title".to_owned())
            .or_default()
            .insert(locale.clone(), title);
        fields
            .entry("description".to_owned())
            .or_default()
            .insert(locale, description);
    }

    for program in programs.iter_mut() {
        program.translations = program_texts.remove(&program.id);
        for day in &mut program.days {
            day.translations = day_texts.remove(&(program.id, day.day_index));
        }
    }

    Ok(())
}

pub async fn get(
    db: &DatabaseConnection,
    locale: &str,
    id: i64,
) -> Result<Option<ProgramResponse>, DbErr> {
    let sql = format!(
        "SELECT p.id, {PROGRAM_NAME_SQL} AS name, {PROGRAM_DESCRIPTION_SQL} AS description
         FROM programs p
         WHERE p.id = $2
         LIMIT 1"
    );

    let row = db
        .query_one_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            [locale.into(), id.into()],
        ))
        .await?;

    let Some(row) = row else {
        return Ok(None);
    };
    let program = ProgramRow::from_query_result(&row, "")?;
    Ok(load_many(db, locale, vec![program]).await?.pop())
}

/// Loads programs, their days and prescriptions in three queries regardless of
/// how many programs or days are requested.
async fn load_many(
    db: &DatabaseConnection,
    locale: &str,
    programs: Vec<ProgramRow>,
) -> Result<Vec<ProgramResponse>, DbErr> {
    if programs.is_empty() {
        return Ok(Vec::new());
    }

    let program_ids = programs
        .iter()
        .map(|program| program.id)
        .collect::<Vec<_>>();
    let placeholders = (2..=program_ids.len() + 1)
        .map(|index| format!("${index}"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut values = Vec::with_capacity(program_ids.len() + 1);
    values.push(Value::from(locale));
    values.extend(program_ids.iter().map(|id| Value::from(*id)));

    let days_sql = format!(
        "SELECT
            d.program_id,
            d.id,
            d.day_index,
            {DAY_TITLE_SQL} AS title,
            {DAY_DESCRIPTION_SQL} AS description
         FROM program_days d
         WHERE d.program_id IN ({placeholders})
         ORDER BY d.program_id ASC, d.day_index ASC"
    );

    let day_rows = db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            days_sql,
            values,
        ))
        .await?;

    let mut days = Vec::with_capacity(day_rows.len());
    for day_row in day_rows {
        days.push(DayRow::from_query_result(&day_row, "")?);
    }

    let day_ids = days.iter().map(|day| day.id).collect::<Vec<_>>();
    let mut exercises_by_day: HashMap<i64, Vec<ProgramExercise>> = HashMap::new();
    if !day_ids.is_empty() {
        let placeholders = (2..=day_ids.len() + 1)
            .map(|index| format!("${index}"))
            .collect::<Vec<_>>()
            .join(", ");
        let mut values = Vec::with_capacity(day_ids.len() + 1);
        values.push(Value::from(locale));
        values.extend(day_ids.iter().map(|id| Value::from(*id)));

        let sql = format!(
            "SELECT
                pe.day_id,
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
                SELECT exercise_id, name FROM exercise_locales WHERE locale = $1
            ) loc ON loc.exercise_id = e.id
            LEFT JOIN (
                SELECT exercise_id, name FROM exercise_locales WHERE locale = 'en'
            ) en ON en.exercise_id = e.id
            WHERE pe.day_id IN ({placeholders})
            ORDER BY pe.day_id ASC, pe.exercise_order ASC"
        );

        for row in db
            .query_all_raw(Statement::from_sql_and_values(
                DatabaseBackend::Postgres,
                sql,
                values,
            ))
            .await?
        {
            let entry = EntryRow::from_query_result(&row, "")?;
            exercises_by_day
                .entry(entry.day_id)
                .or_default()
                .push(ProgramExercise {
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
    }

    let mut days_by_program: HashMap<i64, Vec<ProgramDay>> = HashMap::new();
    for day in days {
        let exercises = exercises_by_day.remove(&day.id).unwrap_or_default();
        days_by_program
            .entry(day.program_id)
            .or_default()
            .push(ProgramDay {
                day_index: day.day_index,
                title: day.title,
                description: day.description,
                exercises,
                translations: None,
            });
    }

    Ok(programs
        .into_iter()
        .map(|program| ProgramResponse {
            id: program.id,
            name: program.name,
            description: program.description,
            days: days_by_program.remove(&program.id).unwrap_or_default(),
            translations: None,
        })
        .collect())
}

struct ProgramExerciseRow {
    day_id: i64,
    exercise_id: i64,
    target_sets: i64,
    target_reps_min: i64,
    target_reps_max: i64,
    default_rir: i64,
    exercise_order: i64,
}

struct ValidatedExercise {
    exercise_id: i64,
    target_sets: i64,
    target_reps_min: i64,
    target_reps_max: i64,
    default_rir: i64,
}

/// A validated text plus the locale it must be written to.
struct LocalizedValue {
    locale: String,
    text: String,
}

struct ValidatedDay {
    titles: Vec<LocalizedValue>,
    descriptions: Vec<LocalizedValue>,
    exercises: Vec<ValidatedExercise>,
}

fn validate_description(raw: &str, field: &str) -> Result<String, MutationError> {
    let description = raw.trim();
    if description.chars().count() > MAX_DESCRIPTION {
        return Err(MutationError::Invalid(format!(
            "{field} must be at most {MAX_DESCRIPTION} characters"
        )));
    }
    Ok(description.to_string())
}

fn validate_localized_names(
    value: &LocalizedText,
    request_locale: &str,
    field: &str,
) -> Result<Vec<LocalizedValue>, MutationError> {
    value
        .resolve_all(request_locale)
        .map_err(MutationError::Invalid)?
        .into_iter()
        .map(|(locale, text)| {
            let text = validate_name(text, field).map_err(MutationError::Invalid)?;
            Ok(LocalizedValue { locale, text })
        })
        .collect()
}

fn validate_localized_descriptions(
    value: &LocalizedText,
    request_locale: &str,
    field: &str,
) -> Result<Vec<LocalizedValue>, MutationError> {
    value
        .resolve_all(request_locale)
        .map_err(MutationError::Invalid)?
        .into_iter()
        .map(|(locale, text)| {
            let text = validate_description(text, field)?;
            Ok(LocalizedValue { locale, text })
        })
        .collect()
}

fn validate_targets(
    exercise: &ProgramExerciseInput,
    position: usize,
) -> Result<ValidatedExercise, MutationError> {
    let target_sets = exercise.target_sets.unwrap_or(3);
    if !(1..=20).contains(&target_sets) {
        return Err(MutationError::Invalid(format!(
            "exercise {position}: target_sets must be between 1 and 20"
        )));
    }

    let target_reps_min = exercise.target_reps_min.unwrap_or(6);
    let target_reps_max = exercise.target_reps_max.unwrap_or(12);
    if !(1..=100).contains(&target_reps_min)
        || !(1..=100).contains(&target_reps_max)
        || target_reps_min > target_reps_max
    {
        return Err(MutationError::Invalid(format!(
            "exercise {position}: reps must satisfy 1 <= min <= max <= 100"
        )));
    }

    let default_rir = exercise.default_rir.unwrap_or(1);
    if !(0..=5).contains(&default_rir) {
        return Err(MutationError::Invalid(format!(
            "exercise {position}: default_rir must be between 0 and 5"
        )));
    }

    Ok(ValidatedExercise {
        exercise_id: exercise.exercise_id,
        target_sets,
        target_reps_min,
        target_reps_max,
        default_rir,
    })
}

fn validate_days(
    days: &[ProgramDayInput],
    request_locale: &str,
) -> Result<Vec<ValidatedDay>, MutationError> {
    if days.is_empty() {
        return Err(MutationError::Invalid(
            "a program needs at least one day".into(),
        ));
    }

    let mut result = Vec::with_capacity(days.len());
    for (index, day) in days.iter().enumerate() {
        let titles =
            validate_localized_names(&day.title, request_locale, &format!("days[{index}].title"))?;
        let descriptions = match &day.description {
            Some(value) => validate_localized_descriptions(
                value,
                request_locale,
                &format!("days[{index}].description"),
            )?,
            None => Vec::new(),
        };

        if day.exercises.is_empty() {
            return Err(MutationError::Invalid(format!(
                "day {} needs at least one exercise",
                index + 1
            )));
        }

        let mut seen = HashSet::new();
        let mut exercises = Vec::with_capacity(day.exercises.len());
        for (position, exercise) in day.exercises.iter().enumerate() {
            if !seen.insert(exercise.exercise_id) {
                return Err(MutationError::Invalid(format!(
                    "exercise {} is listed twice in day {}",
                    exercise.exercise_id,
                    index + 1
                )));
            }
            exercises.push(validate_targets(exercise, position + 1)?);
        }

        result.push(ValidatedDay {
            titles,
            descriptions,
            exercises,
        });
    }

    Ok(result)
}

pub async fn create(
    db: &DatabaseConnection,
    locale: &str,
    req: ProgramCreateRequest,
) -> Result<ProgramResponse, MutationError> {
    let names = validate_localized_names(&req.name, locale, "name")?;
    let descriptions = match &req.description {
        Some(value) => validate_localized_descriptions(value, locale, "description")?,
        None => Vec::new(),
    };
    let days = validate_days(&req.days, locale)?;

    let tx = db.begin().await?;

    let inserted = tx
        .query_one_raw(Statement::from_string(
            DatabaseBackend::Postgres,
            "INSERT INTO programs DEFAULT VALUES RETURNING id".to_owned(),
        ))
        .await?
        .ok_or_else(|| DbErr::Custom("INSERT programs did not return id".into()))?;
    let id: i64 = inserted.try_get("", "id")?;

    upsert_program_names(&tx, id, &names).await?;
    upsert_program_descriptions(&tx, id, &descriptions).await?;
    insert_days(&tx, id, &days).await?;

    tx.commit().await?;

    get(db, locale, id)
        .await?
        .ok_or_else(|| MutationError::NotFound(format!("Program {id} not found")))
}

pub async fn update(
    db: &DatabaseConnection,
    locale: &str,
    id: i64,
    req: ProgramUpdateRequest,
) -> Result<ProgramResponse, MutationError> {
    let exists = db
        .query_one_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "SELECT id FROM programs WHERE id = $1",
            [id.into()],
        ))
        .await?
        .is_some();
    if !exists {
        return Err(MutationError::NotFound(format!("Program {id} not found")));
    }

    let names = match &req.name {
        Some(value) => validate_localized_names(value, locale, "name")?,
        None => Vec::new(),
    };
    let descriptions = match &req.description {
        Some(value) => validate_localized_descriptions(value, locale, "description")?,
        None => Vec::new(),
    };
    let days = match &req.days {
        Some(days) => Some(validate_days(days, locale)?),
        None => None,
    };

    let tx = db.begin().await?;

    upsert_program_names(&tx, id, &names).await?;
    upsert_program_descriptions(&tx, id, &descriptions).await?;
    if let Some(days) = &days {
        tx.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "DELETE FROM program_days WHERE program_id = $1",
            [id.into()],
        ))
        .await?;
        insert_days(&tx, id, days).await?;
    }

    tx.commit().await?;

    get(db, locale, id)
        .await?
        .ok_or_else(|| MutationError::NotFound(format!("Program {id} not found")))
}

pub async fn delete(db: &DatabaseConnection, id: i64) -> Result<(), MutationError> {
    let deleted = db
        .execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "DELETE FROM programs WHERE id = $1",
            [id.into()],
        ))
        .await?;
    if deleted.rows_affected() == 0 {
        return Err(MutationError::NotFound(format!("Program {id} not found")));
    }
    Ok(())
}

async fn insert_days<C: ConnectionTrait>(
    conn: &C,
    program_id: i64,
    days: &[ValidatedDay],
) -> Result<(), MutationError> {
    // Validate every referenced exercise in one query, then write the schedule.
    let mut exercise_ids: Vec<i64> = Vec::new();
    for day in days {
        for exercise in &day.exercises {
            if !exercise_ids.contains(&exercise.exercise_id) {
                exercise_ids.push(exercise.exercise_id);
            }
        }
    }
    if !exercise_ids.is_empty() {
        let placeholders = (1..=exercise_ids.len())
            .map(|index| format!("${index}"))
            .collect::<Vec<_>>()
            .join(", ");
        let values = exercise_ids
            .iter()
            .map(|id| Value::from(*id))
            .collect::<Vec<_>>();
        let sql = format!("SELECT id FROM exercises WHERE id IN ({placeholders})");
        let found: HashSet<i64> = conn
            .query_all_raw(Statement::from_sql_and_values(
                DatabaseBackend::Postgres,
                sql,
                values,
            ))
            .await?
            .into_iter()
            .map(|row| row.try_get("", "id"))
            .collect::<Result<_, _>>()?;

        if let Some(missing) = exercise_ids.iter().find(|id| !found.contains(id)) {
            return Err(MutationError::Invalid(format!(
                "exercise {missing} not found"
            )));
        }
    }

    let mut day_names = Vec::new();
    let mut day_descriptions = Vec::new();
    let mut exercises = Vec::new();

    for (index, day) in days.iter().enumerate() {
        let day_index = index as i64 + 1;

        let inserted = conn
            .query_one_raw(Statement::from_sql_and_values(
                DatabaseBackend::Postgres,
                "INSERT INTO program_days (program_id, day_index) VALUES ($1, $2) RETURNING id",
                [program_id.into(), day_index.into()],
            ))
            .await?
            .ok_or_else(|| DbErr::Custom("INSERT program_days did not return id".into()))?;
        let day_id: i64 = inserted.try_get("", "id")?;

        for title in &day.titles {
            day_names.push((day_id, title.locale.clone(), title.text.clone()));
        }
        for description in &day.descriptions {
            day_descriptions.push((day_id, description.locale.clone(), description.text.clone()));
        }

        for (position, exercise) in day.exercises.iter().enumerate() {
            exercises.push(ProgramExerciseRow {
                day_id,
                exercise_id: exercise.exercise_id,
                target_sets: exercise.target_sets,
                target_reps_min: exercise.target_reps_min,
                target_reps_max: exercise.target_reps_max,
                default_rir: exercise.default_rir,
                exercise_order: position as i64 + 1,
            });
        }
    }

    upsert_day_names(conn, &day_names).await?;
    upsert_day_descriptions(conn, &day_descriptions).await?;
    insert_program_exercises(conn, &exercises).await?;

    Ok(())
}

// Name and description are written separately because each can target a
// different locale, and a partial update must not blank the other column.
async fn upsert_program_names<C: ConnectionTrait>(
    conn: &C,
    program_id: i64,
    names: &[LocalizedValue],
) -> Result<(), DbErr> {
    for chunk in names.chunks(MAX_WRITE_PARAMS / 3) {
        let mut values = Vec::with_capacity(chunk.len() * 3);
        let mut tuples = Vec::with_capacity(chunk.len());

        for name in chunk {
            let start = values.len() + 1;
            tuples.push(format!("(${start}, ${}, ${}, '')", start + 1, start + 2));
            values.push(program_id.into());
            values.push(name.locale.as_str().into());
            values.push(name.text.as_str().into());
        }

        let sql = format!(
            "INSERT INTO program_locales (program_id, locale, name, description)
             VALUES {}
             ON CONFLICT(program_id, locale) DO UPDATE SET name = excluded.name",
            tuples.join(", ")
        );
        conn.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            values,
        ))
        .await?;
    }
    Ok(())
}

async fn upsert_program_descriptions<C: ConnectionTrait>(
    conn: &C,
    program_id: i64,
    descriptions: &[LocalizedValue],
) -> Result<(), DbErr> {
    for chunk in descriptions.chunks(MAX_WRITE_PARAMS / 3) {
        let mut values = Vec::with_capacity(chunk.len() * 3);
        let mut tuples = Vec::with_capacity(chunk.len());

        for description in chunk {
            let start = values.len() + 1;
            tuples.push(format!("(${start}, ${}, '', ${})", start + 1, start + 2));
            values.push(program_id.into());
            values.push(description.locale.as_str().into());
            values.push(description.text.as_str().into());
        }

        let sql = format!(
            "INSERT INTO program_locales (program_id, locale, name, description)
             VALUES {}
             ON CONFLICT(program_id, locale) DO UPDATE SET description = excluded.description",
            tuples.join(", ")
        );
        conn.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            values,
        ))
        .await?;
    }
    Ok(())
}

async fn upsert_day_names<C: ConnectionTrait>(
    conn: &C,
    rows: &[(i64, String, String)],
) -> Result<(), DbErr> {
    for chunk in rows.chunks(MAX_WRITE_PARAMS / 3) {
        let mut values = Vec::with_capacity(chunk.len() * 3);
        let mut tuples = Vec::with_capacity(chunk.len());

        for (day_id, locale, name) in chunk {
            let start = values.len() + 1;
            tuples.push(format!("(${start}, ${}, ${}, '')", start + 1, start + 2));
            values.push((*day_id).into());
            values.push(locale.as_str().into());
            values.push(name.as_str().into());
        }

        let sql = format!(
            "INSERT INTO program_day_locales (day_id, locale, name, description)
             VALUES {}
             ON CONFLICT(day_id, locale) DO UPDATE SET name = excluded.name",
            tuples.join(", ")
        );
        conn.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            values,
        ))
        .await?;
    }
    Ok(())
}

async fn upsert_day_descriptions<C: ConnectionTrait>(
    conn: &C,
    rows: &[(i64, String, String)],
) -> Result<(), DbErr> {
    for chunk in rows.chunks(MAX_WRITE_PARAMS / 3) {
        let mut values = Vec::with_capacity(chunk.len() * 3);
        let mut tuples = Vec::with_capacity(chunk.len());

        for (day_id, locale, description) in chunk {
            let start = values.len() + 1;
            tuples.push(format!("(${start}, ${}, '', ${})", start + 1, start + 2));
            values.push((*day_id).into());
            values.push(locale.as_str().into());
            values.push(description.as_str().into());
        }

        let sql = format!(
            "INSERT INTO program_day_locales (day_id, locale, name, description)
             VALUES {}
             ON CONFLICT(day_id, locale) DO UPDATE SET description = excluded.description",
            tuples.join(", ")
        );
        conn.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            values,
        ))
        .await?;
    }
    Ok(())
}

async fn insert_program_exercises<C: ConnectionTrait>(
    conn: &C,
    rows: &[ProgramExerciseRow],
) -> Result<(), DbErr> {
    for chunk in rows.chunks(MAX_WRITE_PARAMS / 7) {
        let mut values = Vec::with_capacity(chunk.len() * 7);
        let mut tuples = Vec::with_capacity(chunk.len());

        for row in chunk {
            let start = values.len() + 1;
            tuples.push(format!(
                "(${start}, ${}, ${}, ${}, ${}, ${}, ${})",
                start + 1,
                start + 2,
                start + 3,
                start + 4,
                start + 5,
                start + 6
            ));
            values.push(row.day_id.into());
            values.push(row.exercise_id.into());
            values.push(row.target_sets.into());
            values.push(row.target_reps_min.into());
            values.push(row.target_reps_max.into());
            values.push(row.default_rir.into());
            values.push(row.exercise_order.into());
        }

        let sql = format!(
            "INSERT INTO program_exercises
                (day_id, exercise_id, target_sets, target_reps_min, target_reps_max,
                 default_rir, exercise_order)
             VALUES {}",
            tuples.join(", ")
        );
        conn.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            values,
        ))
        .await?;
    }
    Ok(())
}
