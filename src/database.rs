use anyhow::Result;
use db_common::database::sqlite_options;
use sea_orm::{
    ConnectOptions, ConnectionTrait, Database, DatabaseBackend, DatabaseConnection, DbErr,
    Statement, TransactionTrait, Value,
};
use tracing::info;

pub async fn connect() -> Result<DatabaseConnection, DbErr> {
    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "sqlite://exercise.db?mode=rwc".to_string());
    connect_with_url(&database_url).await
}

pub async fn connect_with_url(database_url: &str) -> Result<DatabaseConnection, DbErr> {
    connect_with_options(sqlite_options(database_url)).await
}

/// Test-only connection that enables SQLx statement logging, so integration
/// tests can count the queries a request executes.
#[doc(hidden)]
pub async fn connect_with_url_logging(database_url: &str) -> Result<DatabaseConnection, DbErr> {
    let mut options = sqlite_options(database_url);
    options.sqlx_logging(true);
    options.sqlx_logging_level(log::LevelFilter::Info);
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
/// so a comment or a trigger body containing one cannot break them.
const MIGRATIONS: &[&[&str]] = &[&[
    r#"-- The curated movement catalogue. `muscle`, `equipment` and `mechanic` are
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
        )"#,
    r#"CREATE TABLE IF NOT EXISTS exercise_locales (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            exercise_id INTEGER NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            locale TEXT NOT NULL,
            name TEXT NOT NULL,
            UNIQUE(exercise_id, locale)
        )"#,
    r#"CREATE TABLE IF NOT EXISTS exercise_aliases (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            exercise_id INTEGER NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            alias TEXT NOT NULL
        )"#,
    r#"CREATE TABLE IF NOT EXISTS exercise_secondary_muscles (
            exercise_id INTEGER NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            muscle TEXT NOT NULL,
            PRIMARY KEY (exercise_id, muscle)
        )"#,
    r#"CREATE TABLE IF NOT EXISTS exercise_alternatives (
            exercise_id INTEGER NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            alternative_id INTEGER NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            PRIMARY KEY (exercise_id, alternative_id)
        )"#,
    r#"-- Ready-made programs a client can copy into its own plan tables.
        CREATE TABLE IF NOT EXISTS programs (
            id INTEGER PRIMARY KEY AUTOINCREMENT
        )"#,
    r#"CREATE TABLE IF NOT EXISTS program_locales (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            program_id INTEGER NOT NULL REFERENCES programs(id) ON DELETE CASCADE,
            locale TEXT NOT NULL,
            name TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            UNIQUE(program_id, locale)
        )"#,
    r#"CREATE TABLE IF NOT EXISTS program_days (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            program_id INTEGER NOT NULL REFERENCES programs(id) ON DELETE CASCADE,
            day_index INTEGER NOT NULL,
            UNIQUE(program_id, day_index)
        )"#,
    r#"CREATE TABLE IF NOT EXISTS program_day_locales (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            day_id INTEGER NOT NULL REFERENCES program_days(id) ON DELETE CASCADE,
            locale TEXT NOT NULL,
            name TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            UNIQUE(day_id, locale)
        )"#,
    r#"CREATE TABLE IF NOT EXISTS program_exercises (
            day_id INTEGER NOT NULL REFERENCES program_days(id) ON DELETE CASCADE,
            exercise_id INTEGER NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
            target_sets INTEGER NOT NULL DEFAULT 3,
            target_reps_min INTEGER NOT NULL DEFAULT 6,
            target_reps_max INTEGER NOT NULL DEFAULT 12,
            default_rir INTEGER NOT NULL DEFAULT 1,
            exercise_order INTEGER NOT NULL DEFAULT 1,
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
]];

async fn migrate(db: &DatabaseConnection) -> Result<()> {
    db.execute_raw(Statement::from_string(
        DatabaseBackend::Sqlite,
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"
        .to_owned(),
    ))
    .await?;

    let applied: i64 = db
        .query_one_raw(Statement::from_string(
            DatabaseBackend::Sqlite,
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
                DatabaseBackend::Sqlite,
                (*statement).to_owned(),
            ))
            .await?;
        }
        tx.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            "INSERT INTO schema_migrations (version) VALUES (?1)",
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

    // External-content FTS5 indexes over the searchable text.
    let fts_ddl = r#"
        CREATE VIRTUAL TABLE IF NOT EXISTS exercise_locales_fts USING fts5(
            name,
            content='exercise_locales',
            content_rowid='id',
            tokenize='unicode61 remove_diacritics 2'
        );

        CREATE VIRTUAL TABLE IF NOT EXISTS exercise_aliases_fts USING fts5(
            alias,
            content='exercise_aliases',
            content_rowid='id',
            tokenize='unicode61 remove_diacritics 2'
        );
    "#;

    // `CREATE VIRTUAL TABLE IF NOT EXISTS` cannot change a tokenizer already
    // recorded in the schema, so a database created before accent folding keeps
    // the old one. Drop those indexes once (their content tables are untouched)
    // so they are recreated and rebuilt below.
    let fts_tables = ["exercise_locales_fts", "exercise_aliases_fts"];
    let mut stale_fts = Vec::new();
    for table in fts_tables {
        if !fts_tokenizer_is_current(db, table).await? {
            stale_fts.push(table);
        }
    }
    for table in &stale_fts {
        info!(
            table,
            "recreating FTS index with accent-insensitive tokenizer"
        );
        db.execute_raw(Statement::from_string(
            DatabaseBackend::Sqlite,
            format!("DROP TABLE {table}"),
        ))
        .await?;
    }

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

    for table in &stale_fts {
        db.execute_raw(Statement::from_string(
            DatabaseBackend::Sqlite,
            format!("INSERT INTO {table}({table}) VALUES('rebuild')"),
        ))
        .await?;
    }

    // Keep the FTS indexes in sync with their content tables. Each statement
    // runs whole because a trigger body contains semicolons.
    let fts_triggers: &[&str] = &[
        "CREATE TRIGGER IF NOT EXISTS exercise_locales_fts_ai AFTER INSERT ON exercise_locales BEGIN
            INSERT INTO exercise_locales_fts(rowid, name) VALUES (new.id, new.name);
        END",
        "CREATE TRIGGER IF NOT EXISTS exercise_locales_fts_ad AFTER DELETE ON exercise_locales BEGIN
            INSERT INTO exercise_locales_fts(exercise_locales_fts, rowid, name) VALUES ('delete', old.id, old.name);
        END",
        "CREATE TRIGGER IF NOT EXISTS exercise_locales_fts_au AFTER UPDATE ON exercise_locales BEGIN
            INSERT INTO exercise_locales_fts(exercise_locales_fts, rowid, name) VALUES ('delete', old.id, old.name);
            INSERT INTO exercise_locales_fts(rowid, name) VALUES (new.id, new.name);
        END",
        "CREATE TRIGGER IF NOT EXISTS exercise_aliases_fts_ai AFTER INSERT ON exercise_aliases BEGIN
            INSERT INTO exercise_aliases_fts(rowid, alias) VALUES (new.id, new.alias);
        END",
        "CREATE TRIGGER IF NOT EXISTS exercise_aliases_fts_ad AFTER DELETE ON exercise_aliases BEGIN
            INSERT INTO exercise_aliases_fts(exercise_aliases_fts, rowid, alias) VALUES ('delete', old.id, old.alias);
        END",
        "CREATE TRIGGER IF NOT EXISTS exercise_aliases_fts_au AFTER UPDATE ON exercise_aliases BEGIN
            INSERT INTO exercise_aliases_fts(exercise_aliases_fts, rowid, alias) VALUES ('delete', old.id, old.alias);
            INSERT INTO exercise_aliases_fts(rowid, alias) VALUES (new.id, new.alias);
        END",
    ];

    for trigger in fts_triggers {
        db.execute_raw(Statement::from_string(
            DatabaseBackend::Sqlite,
            (*trigger).to_owned(),
        ))
        .await?;
    }

    let has_rows = db
        .query_one_raw(Statement::from_string(
            DatabaseBackend::Sqlite,
            "SELECT 1 FROM exercises LIMIT 1".to_owned(),
        ))
        .await?
        .is_some();

    if !has_rows {
        // One transaction keeps a failed seed from leaving a half-built
        // catalogue that would never be seeded again.
        let tx = db.begin().await?;
        seed_data(&tx).await?;
        tx.commit().await?;
    }

    Ok(())
}

async fn fts_tokenizer_is_current(db: &DatabaseConnection, table: &str) -> Result<bool> {
    let row = db
        .query_one_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table.into()],
        ))
        .await?;

    Ok(match row {
        None => true,
        Some(row) => row
            .try_get::<String>("", "sql")
            .map(|sql| sql.contains("remove_diacritics"))
            .unwrap_or(true),
    })
}

async fn seed_data<C: ConnectionTrait>(db: &C) -> Result<()> {
    info!("Seeding exercise database from seed.json...");
    let v: serde_json::Value = serde_json::from_str(include_str!("../data/seed.json"))?;

    // Bulk rows are collected and written as batched multi-row inserts; only
    // the program days stay one statement each because their ids are needed
    // immediately for the rows that reference them.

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

    // Alternatives reference exercises by id, so they are linked after every
    // exercise row exists.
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

    // Programs and their localized names first, so days have a parent row.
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
                .execute_raw(Statement::from_sql_and_values(
                    DatabaseBackend::Sqlite,
                    "INSERT INTO program_days (program_id, day_index) VALUES (?1, ?2)",
                    [program_id.into(), day_index.into()],
                ))
                .await?;
            let day_id = inserted.last_insert_id() as i64;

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

    // The FTS indexes are maintained by triggers as rows are inserted above.

    info!("Exercise database successfully seeded!");
    Ok(())
}

/// Keeps a batched insert under SQLite's bind-variable limit.
const MAX_SEED_PARAMS: usize = 900;

async fn insert_rows<C: ConnectionTrait>(db: &C, target: &str, rows: &[Vec<Value>]) -> Result<()> {
    insert_rows_with(db, "INSERT", target, rows).await
}

async fn insert_rows_ignore<C: ConnectionTrait>(
    db: &C,
    target: &str,
    rows: &[Vec<Value>],
) -> Result<()> {
    insert_rows_with(db, "INSERT OR IGNORE", target, rows).await
}

/// Writes `rows` into `target` (a table plus its column list) as multi-row
/// inserts, chunked so one statement never binds too many parameters.
async fn insert_rows_with<C: ConnectionTrait>(
    db: &C,
    verb: &str,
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
                .map(|index| format!("?{index}"))
                .collect::<Vec<_>>()
                .join(", ");
            tuples.push(format!("({placeholders})"));
            values.extend(row.iter().cloned());
        }

        let sql = format!("{verb} INTO {target} VALUES {}", tuples.join(", "));
        db.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Sqlite,
            sql,
            values,
        ))
        .await?;
    }

    Ok(())
}
