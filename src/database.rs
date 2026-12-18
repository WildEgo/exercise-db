use anyhow::Result;
use db_common::database::postgres_options;
use sea_orm::{
    ConnectOptions, ConnectionTrait, Database, DatabaseBackend, DatabaseConnection, DbErr,
    Statement, TransactionTrait, Value,
};
use tracing::info;

pub async fn connect() -> Result<DatabaseConnection, DbErr> {
    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://postgres:postgres@localhost:5432/exercise".to_string());
    connect_with_url(&database_url).await
}

pub async fn connect_with_url(database_url: &str) -> Result<DatabaseConnection, DbErr> {
    connect_with_options(postgres_options(database_url)).await
}

/// Test-only connection that enables SQLx statement logging, so integration
/// tests can count the queries a request executes.
#[doc(hidden)]
pub async fn connect_with_url_logging(database_url: &str) -> Result<DatabaseConnection, DbErr> {
    let mut options = postgres_options(database_url);
    options.sqlx_logging(true);
    options.sqlx_logging_level(log::LevelFilter::Info);
    connect_with_options(options).await
}

/// Test-only connection that provisions an isolated PostgreSQL schema per test
/// against `TEST_DATABASE_URL` (or `postgres://postgres:postgres@localhost:5432/exercise`).
#[doc(hidden)]
pub async fn connect_test_db(logging: bool) -> Result<DatabaseConnection, DbErr> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);

    let base_url = std::env::var("TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://postgres:postgres@localhost:5432/exercise".to_string());
    let schema = format!(
        "test_{}_{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );

    let admin = Database::connect(postgres_options(&base_url)).await?;
    admin
        .execute_raw(Statement::from_string(
            DatabaseBackend::Postgres,
            format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
        ))
        .await?;
    admin
        .execute_raw(Statement::from_string(
            DatabaseBackend::Postgres,
            format!("CREATE SCHEMA {schema}"),
        ))
        .await?;
    admin.close().await?;

    let mut options = postgres_options(&base_url);
    options.set_schema_search_path(format!("{schema}, public"));
    if logging {
        options.sqlx_logging(true);
        options.sqlx_logging_level(log::LevelFilter::Info);
    }
    connect_with_options(options).await
}

async fn connect_with_options(options: ConnectOptions) -> Result<DatabaseConnection, DbErr> {
    let db = Database::connect(options).await?;

    init_schema_and_seed(&db)
        .await
        .map_err(|e| DbErr::Custom(e.to_string()))?;

    Ok(db)
}

/// Schema migrations, applied in order and recorded in `schema_migrations`.
/// Each entry is a list of complete statements: they are never split on `;`,
/// so a comment or a function body containing one cannot break them.
const MIGRATIONS: &[&[&str]] = &[&[
    r#"CREATE EXTENSION IF NOT EXISTS unaccent SCHEMA public"#,
    r#"CREATE OR REPLACE FUNCTION immutable_unaccent(text)
        RETURNS text AS $$
            SELECT public.unaccent('public.unaccent'::regdictionary, $1);
        $$ LANGUAGE sql IMMUTABLE PARALLEL SAFE STRICT"#,
    r#"-- The curated movement catalogue. `muscle`, `equipment` and `mechanic` are
        -- validated enums, not free text, so filters stay exact. `joint_tier`
        -- ranks how forgiving the movement is for joints (1 = machine/cable,
        -- 3 = free weight). `can_unilateral` marks movements that also work one
        -- side at a time.
        CREATE TABLE IF NOT EXISTS exercises (
            id BIGSERIAL PRIMARY KEY,
            muscle TEXT NOT NULL,
            equipment TEXT NOT NULL,
            mechanic TEXT NOT NULL DEFAULT 'compound',
            can_unilateral BIGINT NOT NULL DEFAULT 0,
            joint_tier BIGINT NOT NULL DEFAULT 2,
            form_cue TEXT NOT NULL DEFAULT '',
            data_quality TEXT NOT NULL DEFAULT 'curated'
        )"#,
    r#"CREATE TABLE IF NOT EXISTS exercise_locales (
            id BIGSERIAL PRIMARY KEY,
            exercise_id BIGINT NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            locale TEXT NOT NULL,
            name TEXT NOT NULL,
            UNIQUE(exercise_id, locale)
        )"#,
    r#"CREATE TABLE IF NOT EXISTS exercise_aliases (
            id BIGSERIAL PRIMARY KEY,
            exercise_id BIGINT NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            alias TEXT NOT NULL
        )"#,
    r#"CREATE TABLE IF NOT EXISTS exercise_secondary_muscles (
            exercise_id BIGINT NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            muscle TEXT NOT NULL,
            PRIMARY KEY (exercise_id, muscle)
        )"#,
    r#"CREATE TABLE IF NOT EXISTS exercise_alternatives (
            exercise_id BIGINT NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            alternative_id BIGINT NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            PRIMARY KEY (exercise_id, alternative_id)
        )"#,
    r#"-- Ready-made programs a client can copy into its own plan tables.
        CREATE TABLE IF NOT EXISTS programs (
            id BIGSERIAL PRIMARY KEY
        )"#,
    r#"CREATE TABLE IF NOT EXISTS program_locales (
            id BIGSERIAL PRIMARY KEY,
            program_id BIGINT NOT NULL REFERENCES programs(id) ON DELETE CASCADE,
            locale TEXT NOT NULL,
            name TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            UNIQUE(program_id, locale)
        )"#,
    r#"CREATE TABLE IF NOT EXISTS program_days (
            id BIGSERIAL PRIMARY KEY,
            program_id BIGINT NOT NULL REFERENCES programs(id) ON DELETE CASCADE,
            day_index BIGINT NOT NULL,
            UNIQUE(program_id, day_index)
        )"#,
    r#"CREATE TABLE IF NOT EXISTS program_day_locales (
            id BIGSERIAL PRIMARY KEY,
            day_id BIGINT NOT NULL REFERENCES program_days(id) ON DELETE CASCADE,
            locale TEXT NOT NULL,
            name TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            UNIQUE(day_id, locale)
        )"#,
    r#"CREATE TABLE IF NOT EXISTS program_exercises (
            day_id BIGINT NOT NULL REFERENCES program_days(id) ON DELETE CASCADE,
            exercise_id BIGINT NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            target_sets BIGINT NOT NULL DEFAULT 3,
            target_reps_min BIGINT NOT NULL DEFAULT 6,
            target_reps_max BIGINT NOT NULL DEFAULT 12,
            default_rir BIGINT NOT NULL DEFAULT 1,
            exercise_order BIGINT NOT NULL DEFAULT 1,
            PRIMARY KEY (day_id, exercise_id)
        )"#,
    r#"CREATE INDEX IF NOT EXISTS idx_exercises_muscle ON exercises(muscle)"#,
    r#"CREATE INDEX IF NOT EXISTS idx_exercises_equipment ON exercises(equipment)"#,
    r#"CREATE INDEX IF NOT EXISTS idx_exercises_joint_tier ON exercises(joint_tier)"#,
    r#"CREATE INDEX IF NOT EXISTS idx_exercises_can_unilateral ON exercises(can_unilateral)"#,
    r#"CREATE INDEX IF NOT EXISTS idx_exercise_locales ON exercise_locales(locale, exercise_id)"#,
    r#"CREATE INDEX IF NOT EXISTS idx_program_days ON program_days(program_id, day_index)"#,
    r#"CREATE INDEX IF NOT EXISTS idx_program_exercises ON program_exercises(day_id)"#,
    r#"CREATE INDEX IF NOT EXISTS idx_program_exercises_exercise ON program_exercises(exercise_id)"#,
    r#"CREATE INDEX IF NOT EXISTS idx_exercise_locales_fts
        ON exercise_locales USING GIN (to_tsvector('simple', immutable_unaccent(name)))"#,
    r#"CREATE INDEX IF NOT EXISTS idx_exercise_aliases_fts
        ON exercise_aliases USING GIN (to_tsvector('simple', immutable_unaccent(alias)))"#,
]];

async fn migrate(db: &DatabaseConnection) -> Result<()> {
    db.execute_raw(Statement::from_string(
        DatabaseBackend::Postgres,
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version BIGINT PRIMARY KEY,
            applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )"
        .to_owned(),
    ))
    .await?;

    let applied: i64 = db
        .query_one_raw(Statement::from_string(
            DatabaseBackend::Postgres,
            "SELECT COALESCE(MAX(version), 0) AS version FROM schema_migrations".to_owned(),
        ))
        .await?
        .map(|row| row.try_get("", "version"))
        .transpose()?
        .unwrap_or(0);

    for (index, statements) in MIGRATIONS.iter().enumerate() {
        let version = (index + 1) as i64;
        if version <= applied {
            continue;
        }

        let tx = db.begin().await?;
        for statement in *statements {
            tx.execute_raw(Statement::from_string(
                DatabaseBackend::Postgres,
                (*statement).to_owned(),
            ))
            .await?;
        }
        tx.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "INSERT INTO schema_migrations (version) VALUES ($1)",
            [version.into()],
        ))
        .await?;
        tx.commit().await?;

        info!(version, "applied schema migration");
    }

    Ok(())
}

async fn init_schema_and_seed(db: &DatabaseConnection) -> Result<()> {
    migrate(db).await?;

    let has_rows = db
        .query_one_raw(Statement::from_string(
            DatabaseBackend::Postgres,
            "SELECT 1 FROM exercises LIMIT 1".to_owned(),
        ))
        .await?
        .is_some();

    if !has_rows {
        let tx = db.begin().await?;
        seed_data(&tx).await?;
        sync_sequences(&tx).await?;
        tx.commit().await?;
    }

    Ok(())
}

async fn sync_sequences<C: ConnectionTrait>(db: &C) -> Result<()> {
    for table in ["exercises", "programs", "program_days"] {
        db.execute_raw(Statement::from_string(
            DatabaseBackend::Postgres,
            format!(
                "SELECT setval(pg_get_serial_sequence('{table}', 'id'), COALESCE((SELECT MAX(id) FROM {table}), 1))"
            ),
        ))
        .await?;
    }
    Ok(())
}

async fn seed_data<C: ConnectionTrait>(db: &C) -> Result<()> {
    info!("Seeding exercise database from seed.json...");
    let v: serde_json::Value = serde_json::from_str(include_str!("../data/seed.json"))?;

    let mut exercises: Vec<Vec<Value>> = Vec::new();
    let mut locales: Vec<Vec<Value>> = Vec::new();
    let mut aliases: Vec<Vec<Value>> = Vec::new();
    let mut secondary: Vec<Vec<Value>> = Vec::new();
    for ex in v["exercises"].as_array().into_iter().flatten() {
        let id = ex["id"].as_i64().unwrap_or_default();
        exercises.push(vec![
            id.into(),
            ex["muscle"].as_str().unwrap_or_default().into(),
            ex["equipment"].as_str().unwrap_or("bodyweight").into(),
            ex["mechanic"].as_str().unwrap_or("compound").into(),
            i64::from(ex["can_unilateral"].as_bool().unwrap_or(false)).into(),
            ex["joint_tier"].as_i64().unwrap_or(2).into(),
            ex["form_cue"].as_str().unwrap_or_default().into(),
        ]);

        for (locale, name) in ex["locales"].as_object().into_iter().flatten() {
            locales.push(vec![
                id.into(),
                locale.as_str().into(),
                name.as_str().unwrap_or_default().into(),
            ]);
        }

        for alias in ex["aliases"].as_array().into_iter().flatten() {
            if let Some(alias) = alias.as_str() {
                aliases.push(vec![id.into(), alias.into()]);
            }
        }

        for muscle in ex["secondary_muscles"].as_array().into_iter().flatten() {
            if let Some(muscle) = muscle.as_str() {
                secondary.push(vec![id.into(), muscle.into()]);
            }
        }
    }
    insert_rows(
        db,
        "exercises (id, muscle, equipment, mechanic, can_unilateral, joint_tier, form_cue)",
        &exercises,
    )
    .await?;
    insert_rows(db, "exercise_locales (exercise_id, locale, name)", &locales).await?;
    insert_rows(db, "exercise_aliases (exercise_id, alias)", &aliases).await?;
    insert_rows_ignore(
        db,
        "exercise_secondary_muscles (exercise_id, muscle)",
        &secondary,
    )
    .await?;

    let mut alternatives: Vec<Vec<Value>> = Vec::new();
    for ex in v["exercises"].as_array().into_iter().flatten() {
        let Some(id) = ex["id"].as_i64() else {
            continue;
        };

        for alt in ex["alternatives"].as_array().into_iter().flatten() {
            if let Some(alternative_id) = alt.as_i64() {
                alternatives.push(vec![id.into(), alternative_id.into()]);
            }
        }
    }
    insert_rows_ignore(
        db,
        "exercise_alternatives (exercise_id, alternative_id)",
        &alternatives,
    )
    .await?;

    let mut programs: Vec<Vec<Value>> = Vec::new();
    let mut program_locales: Vec<Vec<Value>> = Vec::new();
    for program in v["programs"].as_array().into_iter().flatten() {
        let program_id = program["id"].as_i64().unwrap_or_default();
        programs.push(vec![program_id.into()]);

        for (locale, values) in program["locales"].as_object().into_iter().flatten() {
            program_locales.push(vec![
                program_id.into(),
                locale.as_str().into(),
                values["name"].as_str().unwrap_or_default().into(),
                values["description"].as_str().unwrap_or_default().into(),
            ]);
        }
    }
    insert_rows(db, "programs (id)", &programs).await?;
    insert_rows(
        db,
        "program_locales (program_id, locale, name, description)",
        &program_locales,
    )
    .await?;

    let mut day_locales: Vec<Vec<Value>> = Vec::new();
    let mut program_exercises: Vec<Vec<Value>> = Vec::new();
    for program in v["programs"].as_array().into_iter().flatten() {
        let program_id = program["id"].as_i64().unwrap_or_default();

        for day in program["days"].as_array().into_iter().flatten() {
            let day_index = day["day_index"].as_i64().unwrap_or_default();
            let inserted = db
                .query_one_raw(Statement::from_sql_and_values(
                    DatabaseBackend::Postgres,
                    "INSERT INTO program_days (program_id, day_index) VALUES ($1, $2) RETURNING id",
                    [program_id.into(), day_index.into()],
                ))
                .await?
                .ok_or_else(|| anyhow::anyhow!("INSERT program_days did not return id"))?;
            let day_id: i64 = inserted.try_get("", "id")?;

            for (locale, values) in day["locales"].as_object().into_iter().flatten() {
                day_locales.push(vec![
                    day_id.into(),
                    locale.as_str().into(),
                    values["name"].as_str().unwrap_or_default().into(),
                    values["description"].as_str().unwrap_or_default().into(),
                ]);
            }

            for entry in day["exercises"].as_array().into_iter().flatten() {
                program_exercises.push(vec![
                    day_id.into(),
                    entry["exercise_id"].as_i64().unwrap_or_default().into(),
                    entry["target_sets"].as_i64().unwrap_or(3).into(),
                    entry["target_reps_min"].as_i64().unwrap_or(6).into(),
                    entry["target_reps_max"].as_i64().unwrap_or(12).into(),
                    entry["default_rir"].as_i64().unwrap_or(1).into(),
                    entry["exercise_order"].as_i64().unwrap_or(1).into(),
                ]);
            }
        }
    }
    insert_rows(
        db,
        "program_day_locales (day_id, locale, name, description)",
        &day_locales,
    )
    .await?;
    insert_rows(
        db,
        "program_exercises (day_id, exercise_id, target_sets, target_reps_min, \
         target_reps_max, default_rir, exercise_order)",
        &program_exercises,
    )
    .await?;

    info!("Exercise database successfully seeded!");
    Ok(())
}

const MAX_SEED_PARAMS: usize = 5000;

async fn insert_rows<C: ConnectionTrait>(db: &C, target: &str, rows: &[Vec<Value>]) -> Result<()> {
    insert_rows_with(db, "", target, rows).await
}

async fn insert_rows_ignore<C: ConnectionTrait>(
    db: &C,
    target: &str,
    rows: &[Vec<Value>],
) -> Result<()> {
    insert_rows_with(db, " ON CONFLICT DO NOTHING", target, rows).await
}

async fn insert_rows_with<C: ConnectionTrait>(
    db: &C,
    suffix: &str,
    target: &str,
    rows: &[Vec<Value>],
) -> Result<()> {
    let Some(width) = rows.first().map(Vec::len).filter(|width| *width > 0) else {
        return Ok(());
    };
    let rows_per_statement = (MAX_SEED_PARAMS / width).max(1);

    for chunk in rows.chunks(rows_per_statement) {
        let mut values = Vec::with_capacity(chunk.len() * width);
        let mut tuples = Vec::with_capacity(chunk.len());

        for row in chunk {
            let start = values.len() + 1;
            let placeholders = (start..start + row.len())
                .map(|index| format!("${index}"))
                .collect::<Vec<_>>()
                .join(", ");
            tuples.push(format!("({placeholders})"));
            values.extend(row.iter().cloned());
        }

        let sql = format!("INSERT INTO {target} VALUES {}{suffix}", tuples.join(", "));
        db.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            values,
        ))
        .await?;
    }

    Ok(())
}
