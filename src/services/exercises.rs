use std::collections::{BTreeMap, HashMap, HashSet};

use sea_orm::{
    ConnectionTrait, DatabaseBackend, DatabaseConnection, DbErr, FromQueryResult, Statement,
    TransactionTrait, Value,
};

use crate::{
    models::{
        PaginationMeta,
        exercise::{
            DATA_QUALITY_VALUES, EQUIPMENT_VALUES, ExerciseDetail, ExerciseQueryParams,
            ExerciseReference, ExerciseSortField, ExerciseSummary, ExerciseUpdateRequest,
            MUSCLE_VALUES, Mechanic, PaginatedExercises, SortOrder,
        },
    },
    services::MutationError,
    utils::{fts_query, validate_name},
};

/// Localized name of the exercise, falling back to whatever locale exists.
const NAME_SQL: &str = "COALESCE(
    (
        SELECT el.name
        FROM exercise_locales el
        WHERE el.exercise_id = e.id
        ORDER BY CASE WHEN el.locale = ?1 THEN 0 ELSE 1 END, el.id ASC
        LIMIT 1
    ),
    ''
)";

#[derive(Debug, FromQueryResult)]
struct ExerciseRow {
    id: i64,
    name: String,
    muscle: String,
    equipment: String,
    mechanic: String,
    can_unilateral: i64,
    joint_tier: i64,
}

#[derive(Debug, FromQueryResult)]
struct DetailRow {
    id: i64,
    name: String,
    muscle: String,
    equipment: String,
    mechanic: String,
    can_unilateral: i64,
    joint_tier: i64,
    form_cue: String,
    data_quality: String,
}

#[derive(Debug, FromQueryResult)]
struct AliasRow {
    exercise_id: i64,
    alias: String,
}

const MAX_FORM_CUE: usize = 500;

/// Keeps batched `IN (...)` lists well below SQLite's bind-variable limit.
const ID_BATCH: usize = 500;

/// Keeps multi-row writes under the same bind-variable limit.
const MAX_WRITE_PARAMS: usize = 900;

#[derive(Debug, FromQueryResult)]
struct ReferenceRow {
    id: i64,
    name: String,
}

#[derive(Debug, FromQueryResult)]
struct AlternativeRow {
    exercise_id: i64,
    id: i64,
    name: String,
}

#[derive(Debug, FromQueryResult)]
struct MuscleRow {
    muscle: String,
}

#[derive(Debug, FromQueryResult)]
struct SecondaryRow {
    exercise_id: i64,
    muscle: String,
}

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

pub async fn list(
    db: &DatabaseConnection,
    locale: &str,
    params: ExerciseQueryParams,
) -> Result<PaginatedExercises, MutationError> {
    let page = params.page.unwrap_or(1).max(1);
    let limit = params.limit.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * limit;

    let fts_match = params.search.as_deref().and_then(fts_query);

    let mut filters = String::new();

    if let Some(muscle) = params.muscle.as_deref() {
        let muscle = validate_muscle(muscle)?;
        filters.push_str(&format!(" AND e.muscle = {}", quote(&muscle)));
    }

    if let Some(equipment) = params.equipment.as_deref() {
        let equipment = validate_equipment(equipment)?;
        filters.push_str(&format!(" AND e.equipment = {}", quote(&equipment)));
    }

    if let Some(mechanic) = params.mechanic {
        filters.push_str(&format!(" AND e.mechanic = '{}'", mechanic.as_str()));
    }

    if let Some(can_unilateral) = params.can_unilateral {
        let value = i64::from(can_unilateral);
        filters.push_str(&format!(" AND e.can_unilateral = {value}"));
    }

    if let Some(tier) = params.joint_tier {
        validate_joint_tier(tier)?;
        filters.push_str(&format!(" AND e.joint_tier = {tier}"));
    }

    if let Some(tier) = params.max_joint_tier {
        validate_joint_tier(tier)?;
        filters.push_str(&format!(" AND e.joint_tier <= {tier}"));
    }

    let order_sql = match (
        params.sort.unwrap_or(ExerciseSortField::Id),
        params.order.unwrap_or_default(),
    ) {
        (ExerciseSortField::Id, SortOrder::Asc) => "e.id ASC",
        (ExerciseSortField::Id, SortOrder::Desc) => "e.id DESC",
        (ExerciseSortField::Name, SortOrder::Asc) => "name ASC, e.id ASC",
        (ExerciseSortField::Name, SortOrder::Desc) => "name DESC, e.id ASC",
        (ExerciseSortField::Muscle, SortOrder::Asc) => "e.muscle ASC, name ASC",
        (ExerciseSortField::Muscle, SortOrder::Desc) => "e.muscle DESC, name ASC",
        (ExerciseSortField::Equipment, SortOrder::Asc) => "e.equipment ASC, name ASC",
        (ExerciseSortField::Equipment, SortOrder::Desc) => "e.equipment DESC, name ASC",
        (ExerciseSortField::JointTier, SortOrder::Asc) => "e.joint_tier ASC, name ASC",
        (ExerciseSortField::JointTier, SortOrder::Desc) => "e.joint_tier DESC, name ASC",
    };

    let match_join = match fts_match {
        Some(expr) => {
            let expr = quote(&expr);
            format!(
                "JOIN (
                    SELECT exercise_id FROM exercise_locales el
                    JOIN exercise_locales_fts fts ON fts.rowid = el.id
                    WHERE exercise_locales_fts MATCH {expr}
                    UNION
                    SELECT exercise_id FROM exercise_aliases ea
                    JOIN exercise_aliases_fts fts ON fts.rowid = ea.id
                    WHERE exercise_aliases_fts MATCH {expr}
                ) matched ON matched.exercise_id = e.id"
            )
        }
        None => String::new(),
    };

    let count_sql = format!(
        "SELECT COUNT(DISTINCT e.id) AS total
         FROM exercises e
         {match_join}
         WHERE 1=1 {filters}"
    );

    let count_row = db
        .query_one_raw(Statement::from_string(DatabaseBackend::Sqlite, count_sql))
        .await?
        .ok_or_else(|| DbErr::Custom("count query returned no row".into()))?;
    let total: i64 = count_row.try_get("", "total")?;

    let select_sql = format!(
        "SELECT
            e.id,
            {NAME_SQL} AS name,
            e.muscle,
            e.equipment,
            e.mechanic,
            e.can_unilateral,
            e.joint_tier
        FROM exercises e
        {match_join}
        WHERE 1=1 {filters}
        ORDER BY {order_sql}
        LIMIT ?2 OFFSET ?3"
    );

    let rows = db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            select_sql,
            [locale.into(), limit.into(), offset.into()],
        ))
        .await?;

    let mut ids = Vec::new();
    let mut exercises = Vec::new();
    for row in rows {
        let exercise = ExerciseRow::from_query_result(&row, "")?;
        ids.push(exercise.id);
        exercises.push(exercise);
    }

    let mut aliases = aliases_for(db, &ids).await?;
    let mut translations = if params.translations.is_some() {
        name_translations(db, &ids).await?
    } else {
        BTreeMap::new()
    };

    let data = exercises
        .into_iter()
        .map(|exercise| ExerciseSummary {
            id: exercise.id,
            name: exercise.name,
            muscle: exercise.muscle,
            equipment: exercise.equipment,
            mechanic: exercise.mechanic,
            can_unilateral: exercise.can_unilateral != 0,
            joint_tier: exercise.joint_tier,
            aliases: aliases.remove(&exercise.id).unwrap_or_default(),
            translations: translations.remove(&exercise.id),
        })
        .collect();

    Ok(PaginatedExercises {
        data,
        pagination: PaginationMeta::new(total, page, limit),
    })
}

pub async fn get_by_id(
    db: &DatabaseConnection,
    locale: &str,
    id: i64,
) -> Result<Option<ExerciseDetail>, DbErr> {
    let where_clause = format!("e.id = {id}");

    let sql = format!(
        "SELECT
            e.id,
            {NAME_SQL} AS name,
            e.muscle,
            e.equipment,
            e.mechanic,
            e.can_unilateral,
            e.joint_tier,
            e.form_cue,
            e.data_quality
        FROM exercises e
        WHERE {where_clause}
        LIMIT 1"
    );

    let row = db
        .query_one_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            sql,
            [locale.into()],
        ))
        .await?;

    let Some(row) = row else {
        return Ok(None);
    };
    let detail = DetailRow::from_query_result(&row, "")?;

    let mut aliases = aliases_for(db, &[detail.id]).await?;

    let secondary_sql = r#"
        SELECT muscle
        FROM exercise_secondary_muscles
        WHERE exercise_id = ?1
        ORDER BY CASE muscle
            WHEN 'chest' THEN 0
            WHEN 'back' THEN 1
            WHEN 'shoulders' THEN 2
            WHEN 'biceps' THEN 3
            WHEN 'triceps' THEN 4
            WHEN 'quads' THEN 5
            WHEN 'hamstrings' THEN 6
            WHEN 'glutes' THEN 7
            WHEN 'calves' THEN 8
            WHEN 'abs' THEN 9
            ELSE 10
        END
    "#;
    let secondary_rows = db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            secondary_sql,
            [detail.id.into()],
        ))
        .await?;
    let secondary_muscles = secondary_rows
        .into_iter()
        .map(|row| MuscleRow::from_query_result(&row, "").map(|r| r.muscle))
        .collect::<Result<Vec<_>, _>>()?;

    let alternatives_sql = "SELECT
            alt.id,
            COALESCE(alt_loc.name, alt_en.name, '') AS name
        FROM exercise_alternatives a
        JOIN exercises alt ON alt.id = a.alternative_id
        LEFT JOIN (
            SELECT exercise_id, name FROM exercise_locales
            WHERE locale = ?1
        ) alt_loc ON alt_loc.exercise_id = alt.id
        LEFT JOIN (
            SELECT exercise_id, name FROM exercise_locales
            WHERE locale = 'en'
        ) alt_en ON alt_en.exercise_id = alt.id
        WHERE a.exercise_id = ?2
        ORDER BY alt.id ASC";
    let alternative_rows = db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            alternatives_sql,
            [locale.into(), detail.id.into()],
        ))
        .await?;
    let alternatives = alternative_rows
        .into_iter()
        .map(|row| {
            ReferenceRow::from_query_result(&row, "").map(|r| ExerciseReference {
                id: r.id,
                name: r.name,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Some(ExerciseDetail {
        id: detail.id,
        name: detail.name,
        muscle: detail.muscle,
        equipment: detail.equipment,
        mechanic: detail.mechanic,
        can_unilateral: detail.can_unilateral != 0,
        joint_tier: detail.joint_tier,
        form_cue: detail.form_cue,
        data_quality: detail.data_quality,
        aliases: aliases.remove(&detail.id).unwrap_or_default(),
        secondary_muscles,
        alternatives,
    }))
}

/// The whole catalogue in detail form, for clients that mirror it offline.
///
/// Detail rows and their related sets are fetched in bulk, so mirroring the
/// catalogue costs a handful of queries instead of four per exercise.
pub async fn export_all(
    db: &DatabaseConnection,
    locale: &str,
) -> Result<Vec<ExerciseDetail>, DbErr> {
    let sql = format!(
        "SELECT
            e.id,
            {NAME_SQL} AS name,
            e.muscle,
            e.equipment,
            e.mechanic,
            e.can_unilateral,
            e.joint_tier,
            e.form_cue,
            e.data_quality
        FROM exercises e
        ORDER BY e.id ASC"
    );

    let rows = db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            sql,
            [locale.into()],
        ))
        .await?;

    let details = rows
        .into_iter()
        .map(|row| DetailRow::from_query_result(&row, ""))
        .collect::<Result<Vec<_>, _>>()?;

    let ids = details.iter().map(|detail| detail.id).collect::<Vec<_>>();
    let mut aliases = HashMap::new();
    let mut secondary = HashMap::new();
    let mut alternatives = HashMap::new();
    for chunk in ids.chunks(ID_BATCH) {
        aliases.extend(aliases_for(db, chunk).await?);
        secondary.extend(secondary_for(db, chunk).await?);
        alternatives.extend(alternatives_for(db, locale, chunk).await?);
    }

    Ok(details
        .into_iter()
        .map(|detail| ExerciseDetail {
            id: detail.id,
            name: detail.name,
            muscle: detail.muscle,
            equipment: detail.equipment,
            mechanic: detail.mechanic,
            can_unilateral: detail.can_unilateral != 0,
            joint_tier: detail.joint_tier,
            form_cue: detail.form_cue,
            data_quality: detail.data_quality,
            aliases: aliases.remove(&detail.id).unwrap_or_default(),
            secondary_muscles: secondary.remove(&detail.id).unwrap_or_default(),
            alternatives: alternatives.remove(&detail.id).unwrap_or_default(),
        })
        .collect())
}

pub async fn list_equipment(
    db: &DatabaseConnection,
) -> Result<Vec<crate::models::exercise::EquipmentResponse>, DbErr> {
    let rows = db
        .query_all_raw(Statement::from_string(
            DatabaseBackend::Sqlite,
            "SELECT equipment AS name, COUNT(*) AS exercise_count
             FROM exercises GROUP BY equipment ORDER BY equipment ASC"
                .to_owned(),
        ))
        .await?;

    let mut result = Vec::new();
    for row in rows {
        result.push(crate::models::exercise::EquipmentResponse {
            name: row.try_get("", "name")?,
            exercise_count: row.try_get("", "exercise_count")?,
        });
    }
    Ok(result)
}

/// Every stored name for the given exercises, grouped by exercise id.
async fn name_translations(
    db: &DatabaseConnection,
    ids: &[i64],
) -> Result<BTreeMap<i64, BTreeMap<String, String>>, DbErr> {
    if ids.is_empty() {
        return Ok(BTreeMap::new());
    }

    let placeholders = (1..=ids.len())
        .map(|index| format!("?{index}"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT exercise_id, locale, name FROM exercise_locales \
         WHERE exercise_id IN ({placeholders})"
    );
    let values = ids.iter().map(|id| Value::from(*id)).collect::<Vec<_>>();

    let mut translations: BTreeMap<i64, BTreeMap<String, String>> = BTreeMap::new();
    for row in db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            sql,
            values,
        ))
        .await?
    {
        let id: i64 = row.try_get("", "exercise_id")?;
        let locale: String = row.try_get("", "locale")?;
        let name: String = row.try_get("", "name")?;
        translations.entry(id).or_default().insert(locale, name);
    }

    Ok(translations)
}

/// Every secondary muscle for the given exercises, grouped by exercise id and
/// ordered like the primary-muscle vocabulary.
async fn secondary_for(
    db: &DatabaseConnection,
    ids: &[i64],
) -> Result<HashMap<i64, Vec<String>>, DbErr> {
    let mut secondary: HashMap<i64, Vec<String>> = HashMap::new();
    if ids.is_empty() {
        return Ok(secondary);
    }

    let placeholders = (1..=ids.len())
        .map(|index| format!("?{index}"))
        .collect::<Vec<_>>()
        .join(", ");
    let values = ids.iter().map(|id| Value::from(*id)).collect::<Vec<_>>();
    let sql = format!(
        "SELECT exercise_id, muscle
         FROM exercise_secondary_muscles
         WHERE exercise_id IN ({placeholders})
         ORDER BY exercise_id ASC, CASE muscle
            WHEN 'chest' THEN 0
            WHEN 'back' THEN 1
            WHEN 'shoulders' THEN 2
            WHEN 'biceps' THEN 3
            WHEN 'triceps' THEN 4
            WHEN 'quads' THEN 5
            WHEN 'hamstrings' THEN 6
            WHEN 'glutes' THEN 7
            WHEN 'calves' THEN 8
            WHEN 'abs' THEN 9
            ELSE 10
        END"
    );

    for row in db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            sql,
            values,
        ))
        .await?
    {
        let row = SecondaryRow::from_query_result(&row, "")?;
        secondary
            .entry(row.exercise_id)
            .or_default()
            .push(row.muscle);
    }

    Ok(secondary)
}

/// Every alternative link for the given exercises, grouped by exercise id.
async fn alternatives_for(
    db: &DatabaseConnection,
    locale: &str,
    ids: &[i64],
) -> Result<HashMap<i64, Vec<ExerciseReference>>, DbErr> {
    let mut alternatives: HashMap<i64, Vec<ExerciseReference>> = HashMap::new();
    if ids.is_empty() {
        return Ok(alternatives);
    }

    let placeholders = (2..=ids.len() + 1)
        .map(|index| format!("?{index}"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut values = Vec::with_capacity(ids.len() + 1);
    values.push(Value::from(locale));
    values.extend(ids.iter().map(|id| Value::from(*id)));

    let sql = format!(
        "SELECT
            a.exercise_id,
            alt.id,
            COALESCE(alt_loc.name, alt_en.name, '') AS name
        FROM exercise_alternatives a
        JOIN exercises alt ON alt.id = a.alternative_id
        LEFT JOIN (
            SELECT exercise_id, name FROM exercise_locales
            WHERE locale = ?1
        ) alt_loc ON alt_loc.exercise_id = alt.id
        LEFT JOIN (
            SELECT exercise_id, name FROM exercise_locales
            WHERE locale = 'en'
        ) alt_en ON alt_en.exercise_id = alt.id
        WHERE a.exercise_id IN ({placeholders})
        ORDER BY a.exercise_id ASC, alt.id ASC"
    );

    for row in db
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            sql,
            values,
        ))
        .await?
    {
        let row = AlternativeRow::from_query_result(&row, "")?;
        alternatives
            .entry(row.exercise_id)
            .or_default()
            .push(ExerciseReference {
                id: row.id,
                name: row.name,
            });
    }

    Ok(alternatives)
}

async fn aliases_for(
    db: &DatabaseConnection,
    ids: &[i64],
) -> Result<HashMap<i64, Vec<String>>, DbErr> {
    let mut aliases: HashMap<i64, Vec<String>> = HashMap::new();
    if ids.is_empty() {
        return Ok(aliases);
    }

    let id_list = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    let sql = format!(
        "SELECT exercise_id, alias FROM exercise_aliases
         WHERE exercise_id IN ({id_list}) ORDER BY id ASC"
    );

    for row in db
        .query_all_raw(Statement::from_string(DatabaseBackend::Sqlite, sql))
        .await?
    {
        let alias = AliasRow::from_query_result(&row, "")?;
        aliases
            .entry(alias.exercise_id)
            .or_default()
            .push(alias.alias);
    }

    Ok(aliases)
}

fn validate_muscle(raw: &str) -> Result<String, MutationError> {
    let muscle = raw.trim().to_ascii_lowercase();
    if !MUSCLE_VALUES.contains(&muscle.as_str()) {
        return Err(MutationError::Invalid(format!(
            "unsupported muscle '{muscle}'; expected one of: {}",
            MUSCLE_VALUES.join(", ")
        )));
    }
    Ok(muscle)
}

fn validate_equipment(raw: &str) -> Result<String, MutationError> {
    let equipment = raw.trim().to_ascii_lowercase();
    if !EQUIPMENT_VALUES.contains(&equipment.as_str()) {
        return Err(MutationError::Invalid(format!(
            "unsupported equipment '{equipment}'; expected one of: {}",
            EQUIPMENT_VALUES.join(", ")
        )));
    }
    Ok(equipment)
}

fn validate_data_quality(raw: &str) -> Result<String, MutationError> {
    let quality = raw.trim();
    if !DATA_QUALITY_VALUES.contains(&quality) {
        return Err(MutationError::Invalid(format!(
            "unsupported data_quality '{quality}'; expected one of: {}",
            DATA_QUALITY_VALUES.join(", ")
        )));
    }
    Ok(quality.to_string())
}

fn validate_form_cue(raw: &str) -> Result<String, MutationError> {
    let cue = raw.trim();
    if cue.chars().count() > MAX_FORM_CUE {
        return Err(MutationError::Invalid(format!(
            "form_cue must be at most {MAX_FORM_CUE} characters"
        )));
    }
    Ok(cue.to_string())
}

fn validate_joint_tier(tier: i64) -> Result<i64, MutationError> {
    if !(1..=3).contains(&tier) {
        return Err(MutationError::Invalid(
            "joint_tier must be 1, 2 or 3".to_string(),
        ));
    }
    Ok(tier)
}

fn normalize_aliases(aliases: Option<&[String]>) -> Result<Vec<String>, MutationError> {
    let mut result: Vec<String> = Vec::new();

    for alias in aliases.unwrap_or_default() {
        let alias = alias.trim();
        if alias.is_empty() {
            continue;
        }
        if alias.len() > 120 {
            return Err(MutationError::Invalid(
                "each alias must be at most 120 characters".into(),
            ));
        }
        if !result.iter().any(|existing| existing == alias) {
            result.push(alias.to_string());
        }
    }

    Ok(result)
}

fn normalize_secondary(
    primary: &str,
    secondary: Option<&[String]>,
) -> Result<Vec<String>, MutationError> {
    let mut result: Vec<String> = Vec::new();

    for muscle in secondary.unwrap_or_default() {
        let muscle = validate_muscle(muscle)?;
        if muscle == primary {
            return Err(MutationError::Invalid(
                "the primary muscle cannot also be a secondary muscle".into(),
            ));
        }
        if !result.contains(&muscle) {
            result.push(muscle);
        }
    }

    Ok(result)
}

pub async fn create(
    db: &DatabaseConnection,
    locale: &str,
    req: crate::models::exercise::ExerciseCreateRequest,
) -> Result<ExerciseDetail, MutationError> {
    let muscle = validate_muscle(&req.muscle)?;
    let names = req
        .name
        .resolve_all(locale)
        .map_err(MutationError::Invalid)?
        .into_iter()
        .map(|(name_locale, text)| {
            let name = validate_name(text, "name").map_err(MutationError::Invalid)?;
            Ok((name_locale, name))
        })
        .collect::<Result<Vec<_>, MutationError>>()?;
    let equipment = validate_equipment(&req.equipment)?;
    let data_quality = "curated";
    let mechanic = req.mechanic.unwrap_or(Mechanic::Compound);
    let can_unilateral = i64::from(req.can_unilateral.unwrap_or(false));
    let joint_tier = validate_joint_tier(req.joint_tier.unwrap_or(2))?;
    let form_cue = validate_form_cue(req.form_cue.as_deref().unwrap_or_default())?;
    let aliases = normalize_aliases(req.aliases.as_deref())?;
    let secondary = normalize_secondary(&muscle, req.secondary_muscles.as_deref())?;
    let alternatives = req.alternatives.clone().unwrap_or_default();

    let tx = db.begin().await?;

    let alternative_ids = resolve_alternative_ids(&tx, &alternatives, None).await?;

    let inserted = tx
        .execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            "INSERT INTO exercises
                (muscle, equipment, mechanic, can_unilateral, joint_tier, form_cue, data_quality)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            [
                muscle.into(),
                equipment.into(),
                mechanic.as_str().into(),
                can_unilateral.into(),
                joint_tier.into(),
                form_cue.into(),
                data_quality.into(),
            ],
        ))
        .await?;
    let id = inserted.last_insert_id() as i64;

    upsert_locales(&tx, id, &names).await?;
    insert_aliases(&tx, id, &aliases).await?;
    replace_secondary(&tx, id, &secondary).await?;
    insert_alternatives(&tx, id, &alternative_ids).await?;
    rebuild_fts(&tx).await?;

    tx.commit().await?;

    get_by_id(db, locale, id)
        .await?
        .ok_or_else(|| MutationError::NotFound(format!("Exercise {id} not found")))
}

pub async fn update(
    db: &DatabaseConnection,
    locale: &str,
    id: i64,
    req: ExerciseUpdateRequest,
) -> Result<ExerciseDetail, MutationError> {
    let current_muscle: Option<String> = db
        .query_one_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            "SELECT muscle FROM exercises WHERE id = ?1",
            [id.into()],
        ))
        .await?
        .map(|row| row.try_get("", "muscle"))
        .transpose()?;
    let current_muscle = current_muscle
        .ok_or_else(|| MutationError::NotFound(format!("Exercise {id} not found")))?;

    let muscle = match req.muscle.as_deref() {
        Some(raw) => Some(validate_muscle(raw)?),
        None => None,
    };
    let names = match req.name.as_ref() {
        Some(value) => value
            .resolve_all(locale)
            .map_err(MutationError::Invalid)?
            .into_iter()
            .map(|(name_locale, text)| {
                let name = validate_name(text, "name").map_err(MutationError::Invalid)?;
                Ok((name_locale, name))
            })
            .collect::<Result<Vec<_>, MutationError>>()?,
        None => Vec::new(),
    };
    let equipment = match req.equipment.as_deref() {
        Some(raw) => Some(validate_equipment(raw)?),
        None => None,
    };
    let data_quality = match req.data_quality.as_deref() {
        Some(raw) => Some(validate_data_quality(raw)?),
        None => None,
    };
    let joint_tier = match req.joint_tier {
        Some(tier) => Some(validate_joint_tier(tier)?),
        None => None,
    };
    let form_cue = match req.form_cue.as_deref() {
        Some(raw) => Some(validate_form_cue(raw)?),
        None => None,
    };
    let aliases = match req.aliases.as_deref() {
        Some(values) => Some(normalize_aliases(Some(values))?),
        None => None,
    };
    let secondary = match req.secondary_muscles.as_deref() {
        Some(values) => {
            let primary = muscle.as_deref().unwrap_or(&current_muscle);
            Some(normalize_secondary(primary, Some(values))?)
        }
        None => None,
    };

    let tx = db.begin().await?;

    let alternative_ids = match req.alternatives.as_deref() {
        Some(ids) => Some(resolve_alternative_ids(&tx, ids, Some(id)).await?),
        None => None,
    };

    tx.execute_raw(Statement::from_sql_and_values(
        DatabaseBackend::Sqlite,
        "UPDATE exercises SET
            muscle = COALESCE(?1, muscle),
            equipment = COALESCE(?2, equipment),
            mechanic = COALESCE(?3, mechanic),
            can_unilateral = COALESCE(?4, can_unilateral),
            joint_tier = COALESCE(?5, joint_tier),
            form_cue = COALESCE(?6, form_cue),
            data_quality = COALESCE(?7, data_quality)
         WHERE id = ?8",
        [
            muscle.into(),
            equipment.into(),
            req.mechanic.map(|m| m.as_str()).into(),
            req.can_unilateral.map(i64::from).into(),
            joint_tier.into(),
            form_cue.into(),
            data_quality.into(),
            id.into(),
        ],
    ))
    .await?;

    upsert_locales(&tx, id, &names).await?;
    if let Some(aliases) = &aliases {
        tx.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            "DELETE FROM exercise_aliases WHERE exercise_id = ?1",
            [id.into()],
        ))
        .await?;
        insert_aliases(&tx, id, aliases).await?;
    }
    if let Some(secondary) = &secondary {
        replace_secondary(&tx, id, secondary).await?;
    }
    if let Some(alternative_ids) = &alternative_ids {
        tx.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            "DELETE FROM exercise_alternatives WHERE exercise_id = ?1",
            [id.into()],
        ))
        .await?;
        insert_alternatives(&tx, id, alternative_ids).await?;
    }

    rebuild_fts(&tx).await?;
    tx.commit().await?;

    get_by_id(db, locale, id)
        .await?
        .ok_or_else(|| MutationError::NotFound(format!("Exercise {id} not found")))
}

pub async fn delete(db: &DatabaseConnection, id: i64) -> Result<(), MutationError> {
    let tx = db.begin().await?;

    // `program_exercises` cascades, so deleting a movement would silently
    // shorten a program (possibly leaving a day with no exercises).
    let prescribed = tx
        .query_one_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            "SELECT 1 FROM program_exercises WHERE exercise_id = ?1 LIMIT 1",
            [id.into()],
        ))
        .await?
        .is_some();
    if prescribed {
        return Err(MutationError::Conflict(format!(
            "Exercise {id} is still prescribed by a program"
        )));
    }

    let deleted = tx
        .execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            "DELETE FROM exercises WHERE id = ?1",
            [id.into()],
        ))
        .await?;
    if deleted.rows_affected() == 0 {
        return Err(MutationError::NotFound(format!("Exercise {id} not found")));
    }

    rebuild_fts(&tx).await?;
    tx.commit().await?;

    Ok(())
}

async fn resolve_alternative_ids<C: ConnectionTrait>(
    conn: &C,
    ids: &[i64],
    exclude: Option<i64>,
) -> Result<Vec<i64>, MutationError> {
    let mut wanted: Vec<i64> = Vec::new();
    for alternative_id in ids {
        if Some(*alternative_id) == exclude {
            continue;
        }
        if !wanted.contains(alternative_id) {
            wanted.push(*alternative_id);
        }
    }
    if wanted.is_empty() {
        return Ok(wanted);
    }

    let placeholders = (1..=wanted.len())
        .map(|index| format!("?{index}"))
        .collect::<Vec<_>>()
        .join(", ");
    let values = wanted.iter().map(|id| Value::from(*id)).collect::<Vec<_>>();
    let sql = format!("SELECT id FROM exercises WHERE id IN ({placeholders})");

    let found: HashSet<i64> = conn
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            sql,
            values,
        ))
        .await?
        .into_iter()
        .map(|row| row.try_get("", "id"))
        .collect::<Result<_, _>>()?;

    if let Some(missing) = wanted.iter().find(|id| !found.contains(id)) {
        return Err(MutationError::Invalid(format!(
            "Alternative exercise {missing} not found"
        )));
    }

    Ok(wanted)
}

async fn upsert_locales<C: ConnectionTrait>(
    conn: &C,
    exercise_id: i64,
    names: &[(String, String)],
) -> Result<(), DbErr> {
    for chunk in names.chunks(MAX_WRITE_PARAMS / 3) {
        let mut values = Vec::with_capacity(chunk.len() * 3);
        let mut tuples = Vec::with_capacity(chunk.len());

        for (locale, name) in chunk {
            let start = values.len() + 1;
            tuples.push(format!("(?{start}, ?{}, ?{})", start + 1, start + 2));
            values.push(exercise_id.into());
            values.push(locale.as_str().into());
            values.push(name.as_str().into());
        }

        let sql = format!(
            "INSERT INTO exercise_locales (exercise_id, locale, name)
             VALUES {}
             ON CONFLICT(exercise_id, locale) DO UPDATE SET name = excluded.name",
            tuples.join(", ")
        );
        conn.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            sql,
            values,
        ))
        .await?;
    }
    Ok(())
}

async fn insert_aliases<C: ConnectionTrait>(
    conn: &C,
    exercise_id: i64,
    aliases: &[String],
) -> Result<(), DbErr> {
    for chunk in aliases.chunks(MAX_WRITE_PARAMS / 2) {
        let mut values = Vec::with_capacity(chunk.len() * 2);
        let mut tuples = Vec::with_capacity(chunk.len());

        for alias in chunk {
            let start = values.len() + 1;
            tuples.push(format!("(?{start}, ?{})", start + 1));
            values.push(exercise_id.into());
            values.push(alias.as_str().into());
        }

        let sql = format!(
            "INSERT INTO exercise_aliases (exercise_id, alias) VALUES {}",
            tuples.join(", ")
        );
        conn.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            sql,
            values,
        ))
        .await?;
    }
    Ok(())
}

async fn replace_secondary<C: ConnectionTrait>(
    conn: &C,
    exercise_id: i64,
    secondary: &[String],
) -> Result<(), DbErr> {
    conn.execute_raw(Statement::from_sql_and_values(
        DatabaseBackend::Sqlite,
        "DELETE FROM exercise_secondary_muscles WHERE exercise_id = ?1",
        [exercise_id.into()],
    ))
    .await?;

    for chunk in secondary.chunks(MAX_WRITE_PARAMS / 2) {
        let mut values = Vec::with_capacity(chunk.len() * 2);
        let mut tuples = Vec::with_capacity(chunk.len());

        for muscle in chunk {
            let start = values.len() + 1;
            tuples.push(format!("(?{start}, ?{})", start + 1));
            values.push(exercise_id.into());
            values.push(muscle.as_str().into());
        }

        let sql = format!(
            "INSERT OR IGNORE INTO exercise_secondary_muscles (exercise_id, muscle)
             VALUES {}",
            tuples.join(", ")
        );
        conn.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            sql,
            values,
        ))
        .await?;
    }
    Ok(())
}

async fn insert_alternatives<C: ConnectionTrait>(
    conn: &C,
    exercise_id: i64,
    alternative_ids: &[i64],
) -> Result<(), DbErr> {
    let ids = alternative_ids
        .iter()
        .filter(|id| **id != exercise_id)
        .collect::<Vec<_>>();

    for chunk in ids.chunks(MAX_WRITE_PARAMS / 2) {
        let mut values = Vec::with_capacity(chunk.len() * 2);
        let mut tuples = Vec::with_capacity(chunk.len());

        for alternative_id in chunk {
            let start = values.len() + 1;
            tuples.push(format!("(?{start}, ?{})", start + 1));
            values.push(exercise_id.into());
            values.push((**alternative_id).into());
        }

        let sql = format!(
            "INSERT OR IGNORE INTO exercise_alternatives (exercise_id, alternative_id)
             VALUES {}",
            tuples.join(", ")
        );
        conn.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            sql,
            values,
        ))
        .await?;
    }
    Ok(())
}

/// External-content FTS5 tables must be rebuilt after their content table is
/// rewritten, otherwise search keeps returning stale tokens.
async fn rebuild_fts<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    for table in ["exercise_locales_fts", "exercise_aliases_fts"] {
        conn.execute_raw(Statement::from_string(
            DatabaseBackend::Sqlite,
            format!("INSERT INTO {table}({table}) VALUES('rebuild')"),
        ))
        .await?;
    }
    Ok(())
}
