use anyhow::Result;
use db_common::database::{analyze_if_needed, sqlite_options};
use sea_orm::{ConnectionTrait, Database, DatabaseBackend, DatabaseConnection, DbErr, Statement};
use tracing::{info, warn};

pub async fn connect() -> Result<DatabaseConnection, DbErr> {
    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "sqlite://exercise.db?mode=rwc".to_string());
    connect_with_url(&database_url).await
}

pub async fn connect_with_url(database_url: &str) -> Result<DatabaseConnection, DbErr> {
    let db = Database::connect(sqlite_options(database_url)).await?;

    init_schema_and_seed(&db)
        .await
        .map_err(|e| DbErr::Custom(e.to_string()))?;

    analyze_if_needed(&db).await?;

    Ok(db)
}

/// The first release identified exercises and muscle groups by slug. That
/// schema cannot be migrated in place (and the catalogue is reproducible from
/// `data/seed.json`), so a legacy database is dropped and rebuilt.
async fn drop_legacy_schema(db: &DatabaseConnection) -> Result<()> {
    let has_categories = db
        .query_one_raw(Statement::from_string(
            DatabaseBackend::Sqlite,
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'categories'".to_owned(),
        ))
        .await?
        .is_some();

    if !has_categories {
        return Ok(());
    }

    warn!("legacy slug-based exercise schema found, rebuilding it");

    for table in [
        "exercise_locales_fts",
        "exercise_aliases_fts",
        "exercise_alternatives",
        "exercise_secondary_muscles",
        "exercise_aliases",
        "exercise_locales",
        "exercises",
        "category_locales",
        "categories",
        "program_exercises",
        "program_day_locales",
        "program_days",
        "program_locales",
        "programs",
    ] {
        db.execute_raw(Statement::from_string(
            DatabaseBackend::Sqlite,
            format!("DROP TABLE IF EXISTS {table}"),
        ))
        .await?;
    }

    Ok(())
}

async fn init_schema_and_seed(db: &DatabaseConnection) -> Result<()> {
    drop_legacy_schema(db).await?;

    let schema_ddl = r#"
        -- The curated movement catalogue. `muscle`, `equipment` and `mechanic` are
        -- validated enums, not free text, so filters stay exact. `joint_tier`
        -- ranks how forgiving the movement is for joints (1 = machine/cable,
        -- 3 = free weight). `can_unilateral` marks movements that also work one
        -- side at a time.
        CREATE TABLE IF NOT EXISTS exercises (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            muscle TEXT NOT NULL,
            equipment TEXT NOT NULL,
            mechanic TEXT NOT NULL DEFAULT 'compound',
            can_unilateral INTEGER NOT NULL DEFAULT 0,
            joint_tier INTEGER NOT NULL DEFAULT 2,
            form_cue TEXT NOT NULL DEFAULT '',
            data_quality TEXT NOT NULL DEFAULT 'curated'
        );

        CREATE TABLE IF NOT EXISTS exercise_locales (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            exercise_id INTEGER NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            locale TEXT NOT NULL,
            name TEXT NOT NULL,
            UNIQUE(exercise_id, locale)
        );

        CREATE TABLE IF NOT EXISTS exercise_aliases (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            exercise_id INTEGER NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            alias TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS exercise_secondary_muscles (
            exercise_id INTEGER NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            muscle TEXT NOT NULL,
            PRIMARY KEY (exercise_id, muscle)
        );

        CREATE TABLE IF NOT EXISTS exercise_alternatives (
            exercise_id INTEGER NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            alternative_id INTEGER NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            PRIMARY KEY (exercise_id, alternative_id)
        );

        -- Ready-made programs a client can copy into its own plan tables.
        CREATE TABLE IF NOT EXISTS programs (
            id INTEGER PRIMARY KEY AUTOINCREMENT
        );

        CREATE TABLE IF NOT EXISTS program_locales (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            program_id INTEGER NOT NULL REFERENCES programs(id) ON DELETE CASCADE,
            locale TEXT NOT NULL,
            name TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            UNIQUE(program_id, locale)
        );

        CREATE TABLE IF NOT EXISTS program_days (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            program_id INTEGER NOT NULL REFERENCES programs(id) ON DELETE CASCADE,
            day_index INTEGER NOT NULL,
            UNIQUE(program_id, day_index)
        );

        CREATE TABLE IF NOT EXISTS program_day_locales (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            day_id INTEGER NOT NULL REFERENCES program_days(id) ON DELETE CASCADE,
            locale TEXT NOT NULL,
            name TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            UNIQUE(day_id, locale)
        );

        CREATE TABLE IF NOT EXISTS program_exercises (
            day_id INTEGER NOT NULL REFERENCES program_days(id) ON DELETE CASCADE,
            exercise_id INTEGER NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            target_sets INTEGER NOT NULL DEFAULT 3,
            target_reps_min INTEGER NOT NULL DEFAULT 6,
            target_reps_max INTEGER NOT NULL DEFAULT 12,
            default_rir INTEGER NOT NULL DEFAULT 1,
            exercise_order INTEGER NOT NULL DEFAULT 1,
            PRIMARY KEY (day_id, exercise_id)
        );

        CREATE INDEX IF NOT EXISTS idx_exercises_muscle ON exercises(muscle);
        CREATE INDEX IF NOT EXISTS idx_exercises_equipment ON exercises(equipment);
        CREATE INDEX IF NOT EXISTS idx_exercises_joint_tier ON exercises(joint_tier);
        CREATE INDEX IF NOT EXISTS idx_exercises_can_unilateral ON exercises(can_unilateral);
        CREATE INDEX IF NOT EXISTS idx_exercise_locales ON exercise_locales(locale, exercise_id);
        CREATE INDEX IF NOT EXISTS idx_program_days ON program_days(program_id, day_index);
        CREATE INDEX IF NOT EXISTS idx_program_exercises ON program_exercises(day_id);
    "#;

    for stmt in schema_ddl.split(';') {
        let trimmed = stmt.trim();
        if !trimmed.is_empty() {
            db.execute_raw(Statement::from_string(
                DatabaseBackend::Sqlite,
                trimmed.to_owned(),
            ))
            .await?;
        }
    }

    // External-content FTS5 indexes over the searchable text.
    let fts_ddl = r#"
        CREATE VIRTUAL TABLE IF NOT EXISTS exercise_locales_fts USING fts5(
            name,
            content='exercise_locales',
            content_rowid='id'
        );

        CREATE VIRTUAL TABLE IF NOT EXISTS exercise_aliases_fts USING fts5(
            alias,
            content='exercise_aliases',
            content_rowid='id'
        );
    "#;

    for stmt in fts_ddl.split(';') {
        let trimmed = stmt.trim();
        if !trimmed.is_empty() {
            db.execute_raw(Statement::from_string(
                DatabaseBackend::Sqlite,
                trimmed.to_owned(),
            ))
            .await?;
        }
    }

    let has_rows = db
        .query_one_raw(Statement::from_string(
            DatabaseBackend::Sqlite,
            "SELECT 1 FROM exercises LIMIT 1".to_owned(),
        ))
        .await?
        .is_some();

    if !has_rows {
        seed_data(db).await?;
    }

    Ok(())
}

async fn seed_data(db: &DatabaseConnection) -> Result<()> {
    info!("Seeding exercise database from seed.json...");
    let seed_content = include_str!("../data/seed.json");
    let v: serde_json::Value = serde_json::from_str(seed_content)?;

    for ex in v["exercises"].as_array().into_iter().flatten() {
        let id = ex["id"].as_i64().unwrap_or_default();
        let muscle = ex["muscle"].as_str().unwrap_or_default();
        let equipment = ex["equipment"].as_str().unwrap_or("bodyweight");
        let mechanic = ex["mechanic"].as_str().unwrap_or("compound");
        let can_unilateral = i64::from(ex["can_unilateral"].as_bool().unwrap_or(false));
        let joint_tier = ex["joint_tier"].as_i64().unwrap_or(2);
        let form_cue = ex["form_cue"].as_str().unwrap_or_default();

        db.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            "INSERT INTO exercises
                (id, muscle, equipment, mechanic, can_unilateral, joint_tier, form_cue)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            [
                id.into(),
                muscle.into(),
                equipment.into(),
                mechanic.into(),
                can_unilateral.into(),
                joint_tier.into(),
                form_cue.into(),
            ],
        ))
        .await?;

        for (locale, name) in ex["locales"].as_object().into_iter().flatten() {
            db.execute_raw(Statement::from_sql_and_values(
                DatabaseBackend::Sqlite,
                "INSERT INTO exercise_locales (exercise_id, locale, name) VALUES (?1, ?2, ?3)",
                [
                    id.into(),
                    locale.as_str().into(),
                    name.as_str().unwrap_or_default().into(),
                ],
            ))
            .await?;
        }

        for alias in ex["aliases"].as_array().into_iter().flatten() {
            if let Some(alias) = alias.as_str() {
                db.execute_raw(Statement::from_sql_and_values(
                    DatabaseBackend::Sqlite,
                    "INSERT INTO exercise_aliases (exercise_id, alias) VALUES (?1, ?2)",
                    [id.into(), alias.into()],
                ))
                .await?;
            }
        }

        for muscle in ex["secondary_muscles"].as_array().into_iter().flatten() {
            if let Some(muscle) = muscle.as_str() {
                db.execute_raw(Statement::from_sql_and_values(
                    DatabaseBackend::Sqlite,
                    "INSERT OR IGNORE INTO exercise_secondary_muscles (exercise_id, muscle)
                     VALUES (?1, ?2)",
                    [id.into(), muscle.into()],
                ))
                .await?;
            }
        }
    }

    // Alternatives and programs reference exercises by id, so they are linked
    // after every exercise row exists.
    for ex in v["exercises"].as_array().into_iter().flatten() {
        let Some(id) = ex["id"].as_i64() else {
            continue;
        };

        for alt in ex["alternatives"].as_array().into_iter().flatten() {
            let Some(alternative_id) = alt.as_i64() else {
                continue;
            };
            db.execute_raw(Statement::from_sql_and_values(
                DatabaseBackend::Sqlite,
                "INSERT OR IGNORE INTO exercise_alternatives (exercise_id, alternative_id)
                 VALUES (?1, ?2)",
                [id.into(), alternative_id.into()],
            ))
            .await?;
        }
    }

    for program in v["programs"].as_array().into_iter().flatten() {
        let program_id = program["id"].as_i64().unwrap_or_default();

        db.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            "INSERT INTO programs (id) VALUES (?1)",
            [program_id.into()],
        ))
        .await?;

        for (locale, values) in program["locales"].as_object().into_iter().flatten() {
            db.execute_raw(Statement::from_sql_and_values(
                DatabaseBackend::Sqlite,
                "INSERT INTO program_locales (program_id, locale, name, description)
                 VALUES (?1, ?2, ?3, ?4)",
                [
                    program_id.into(),
                    locale.as_str().into(),
                    values["name"].as_str().unwrap_or_default().into(),
                    values["description"].as_str().unwrap_or_default().into(),
                ],
            ))
            .await?;
        }

        for day in program["days"].as_array().into_iter().flatten() {
            let day_index = day["day_index"].as_i64().unwrap_or_default();
            let inserted = db
                .execute_raw(Statement::from_sql_and_values(
                    DatabaseBackend::Sqlite,
                    "INSERT INTO program_days (program_id, day_index) VALUES (?1, ?2)",
                    [program_id.into(), day_index.into()],
                ))
                .await?;
            let day_id = inserted.last_insert_id() as i64;

            for (locale, values) in day["locales"].as_object().into_iter().flatten() {
                db.execute_raw(Statement::from_sql_and_values(
                    DatabaseBackend::Sqlite,
                    "INSERT INTO program_day_locales (day_id, locale, name, description)
                     VALUES (?1, ?2, ?3, ?4)",
                    [
                        day_id.into(),
                        locale.as_str().into(),
                        values["name"].as_str().unwrap_or_default().into(),
                        values["description"].as_str().unwrap_or_default().into(),
                    ],
                ))
                .await?;
            }

            for entry in day["exercises"].as_array().into_iter().flatten() {
                db.execute_raw(Statement::from_sql_and_values(
                    DatabaseBackend::Sqlite,
                    "INSERT INTO program_exercises
                        (day_id, exercise_id, target_sets, target_reps_min, target_reps_max,
                         default_rir, exercise_order)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    [
                        day_id.into(),
                        entry["exercise_id"].as_i64().unwrap_or_default().into(),
                        entry["target_sets"].as_i64().unwrap_or(3).into(),
                        entry["target_reps_min"].as_i64().unwrap_or(6).into(),
                        entry["target_reps_max"].as_i64().unwrap_or(12).into(),
                        entry["default_rir"].as_i64().unwrap_or(1).into(),
                        entry["exercise_order"].as_i64().unwrap_or(1).into(),
                    ],
                ))
                .await?;
            }
        }
    }

    db.execute_raw(Statement::from_string(
        DatabaseBackend::Sqlite,
        "INSERT INTO exercise_locales_fts (exercise_locales_fts) VALUES ('rebuild')".to_owned(),
    ))
    .await?;

    db.execute_raw(Statement::from_string(
        DatabaseBackend::Sqlite,
        "INSERT INTO exercise_aliases_fts (exercise_aliases_fts) VALUES ('rebuild')".to_owned(),
    ))
    .await?;

    info!("Exercise database successfully seeded!");
    Ok(())
}
