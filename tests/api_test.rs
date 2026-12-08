use std::sync::Arc;

use db_common::{
    auth::AuthConfig,
    cache::CacheConfig,
    extract::ApiQuery,
    locale::{Locale, locale_middleware},
};
use exercise_db::{
    database,
    middlewares::cache::cache_headers,
    models::{
        exercise::{EquipmentResponse, ExerciseDetail, ExerciseQueryParams, PaginatedExercises},
        program::ProgramResponse,
    },
    services::{exercises, programs},
};
use reqwest::StatusCode;
use sea_orm::{ConnectionTrait, DatabaseBackend, DatabaseConnection, Statement};
use serde::{Deserialize, Serialize};
use serde_json::Value;

struct AppState {
    db: DatabaseConnection,
}

#[derive(Serialize, Deserialize)]
struct HealthResponse {
    status: String,
    database: String,
}

async fn health_handler(
    axum::extract::State(state): axum::extract::State<Arc<AppState>>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let statement = Statement::from_string(DatabaseBackend::Sqlite, "SELECT 1".to_owned());
    match state.db.query_one_raw(statement).await {
        Ok(_) => (
            StatusCode::OK,
            axum::Json(HealthResponse {
                status: "ok".into(),
                database: "ok".into(),
            }),
        )
            .into_response(),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            axum::Json(HealthResponse {
                status: "degraded".into(),
                database: "down".into(),
            }),
        )
            .into_response(),
    }
}

async fn exercises_handler(
    axum::extract::State(state): axum::extract::State<Arc<AppState>>,
    locale: Locale,
    ApiQuery(params): ApiQuery<ExerciseQueryParams>,
) -> Result<axum::Json<PaginatedExercises>, (StatusCode, String)> {
    exercises::list(&state.db, locale.as_str(), params)
        .await
        .map(axum::Json)
        .map_err(|e| {
            use exercise_db::services::MutationError;
            match e {
                MutationError::Invalid(message) => (StatusCode::BAD_REQUEST, message),
                other => (StatusCode::INTERNAL_SERVER_ERROR, other.to_string()),
            }
        })
}

async fn export_handler(
    axum::extract::State(state): axum::extract::State<Arc<AppState>>,
    locale: Locale,
) -> Result<axum::Json<Vec<ExerciseDetail>>, (StatusCode, String)> {
    exercises::export_all(&state.db, locale.as_str())
        .await
        .map(axum::Json)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn exercise_get_handler(
    axum::extract::State(state): axum::extract::State<Arc<AppState>>,
    locale: Locale,
    axum::extract::Path(id): axum::extract::Path<i64>,
) -> Result<axum::Json<ExerciseDetail>, (StatusCode, String)> {
    exercises::get_by_id(&state.db, locale.as_str(), id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map(axum::Json)
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Not found".into()))
}

async fn equipment_handler(
    axum::extract::State(state): axum::extract::State<Arc<AppState>>,
) -> Result<axum::Json<Vec<EquipmentResponse>>, (StatusCode, String)> {
    exercises::list_equipment(&state.db)
        .await
        .map(axum::Json)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn programs_handler(
    axum::extract::State(state): axum::extract::State<Arc<AppState>>,
    locale: Locale,
) -> Result<axum::Json<Vec<ProgramResponse>>, (StatusCode, String)> {
    programs::list(&state.db, locale.as_str())
        .await
        .map(axum::Json)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn program_get_handler(
    axum::extract::State(state): axum::extract::State<Arc<AppState>>,
    locale: Locale,
    axum::extract::Path(id): axum::extract::Path<i64>,
) -> Result<axum::Json<ProgramResponse>, (StatusCode, String)> {
    programs::get(&state.db, locale.as_str(), id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map(axum::Json)
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Not found".into()))
}

async fn spawn_test_server() -> (String, DatabaseConnection) {
    let db = database::connect_with_url("sqlite::memory:").await.unwrap();
    let state = Arc::new(AppState { db: db.clone() });

    let app = axum::Router::new()
        .route("/health", axum::routing::get(health_handler))
        .route("/exercises", axum::routing::get(exercises_handler))
        .route("/exercises/export", axum::routing::get(export_handler))
        .route("/exercises/{id}", axum::routing::get(exercise_get_handler))
        .route("/equipment", axum::routing::get(equipment_handler))
        .route("/programs", axum::routing::get(programs_handler))
        .route("/programs/{id}", axum::routing::get(program_get_handler))
        .layer(axum::middleware::from_fn(cache_headers(CacheConfig::all())))
        .layer(axum::middleware::from_fn(locale_middleware))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    (format!("http://{addr}"), db)
}

#[tokio::test]
async fn test_forward_auth_guards_mutations() {
    async fn ok() -> &'static str {
        "ok"
    }

    let app = axum::Router::new()
        .route("/mutate", axum::routing::post(ok))
        .route("/read", axum::routing::get(ok))
        .layer(axum::middleware::from_fn(
            exercise_db::middlewares::auth::require_admin(AuthConfig::new("exercise-admin")),
        ))
        .layer(axum::middleware::from_fn(locale_middleware));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let client = reqwest::Client::new();

    let res = client
        .post(format!("{base_url}/mutate"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // The rejection is generic: it must not reveal the required group name.
    let body = res.text().await.unwrap();
    assert!(body.contains("\"error\""));
    assert!(!body.contains("exercise-admin"));

    let res = client
        .post(format!("{base_url}/mutate"))
        .header("Accept-Language", "pt")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    assert!(res.text().await.unwrap().contains("Não tem acesso"));

    let res = client
        .post(format!("{base_url}/mutate"))
        .header("Remote-Groups", "admins, pharma-admin")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let res = client
        .post(format!("{base_url}/mutate"))
        .header("Remote-Groups", "admins, exercise-admin")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = client.get(format!("{base_url}/read")).send().await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_health() {
    let (base_url, _db) = spawn_test_server().await;
    let client = reqwest::Client::new();

    let res = client
        .get(format!("{base_url}/health"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let json: Value = res.json().await.unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["database"], "ok");
}

#[tokio::test]
async fn test_exercise_detail_shape() {
    let (base_url, _db) = spawn_test_server().await;
    let client = reqwest::Client::new();

    let res = client
        .get(format!("{base_url}/exercises/22"))
        .header("Accept-Language", "en")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let json: Value = res.json().await.unwrap();
    assert_eq!(json["id"], 22);
    assert_eq!(json["name"], "Cable Lateral Raise");
    assert_eq!(json["muscle"], "shoulders");
    assert_eq!(json["equipment"], "cable");
    assert_eq!(json["mechanic"], "isolation");
    assert_eq!(json["can_unilateral"], true);
    assert_eq!(json["joint_tier"], 1);
    assert!(json["form_cue"].as_str().unwrap().contains("elbow"));
    assert_eq!(json["secondary_muscles"][0], "back");
    assert_eq!(json["alternatives"][0]["id"], 23);

    // The same record in another locale.
    let res = client
        .get(format!("{base_url}/exercises/22"))
        .header("Accept-Language", "pt")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let detail: ExerciseDetail = res.json().await.unwrap();
    assert_eq!(detail.name, "Elevação Lateral no Cabo");

    let res = client
        .get(format!("{base_url}/exercises/9999"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_export_contains_whole_catalogue() {
    let (base_url, _db) = spawn_test_server().await;
    let client = reqwest::Client::new();

    let res = client
        .get(format!("{base_url}/exercises/export"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let catalogue: Vec<ExerciseDetail> = res.json().await.unwrap();
    assert_eq!(catalogue.len(), 70);
    assert!(catalogue.iter().all(|e| !e.form_cue.is_empty()));
    assert!(
        catalogue
            .iter()
            .any(|e| e.id == 22 && !e.alternatives.is_empty())
    );

    // Localized export for a mirroring client.
    let res = client
        .get(format!("{base_url}/exercises/export"))
        .header("Accept-Language", "fr")
        .send()
        .await
        .unwrap();
    let catalogue: Vec<ExerciseDetail> = res.json().await.unwrap();
    assert!(
        catalogue
            .iter()
            .any(|e| e.id == 22 && e.name == "Élévation Latérale à la Poulie")
    );
}

#[tokio::test]
async fn test_search_and_filters() {
    let (base_url, _db) = spawn_test_server().await;
    let client = reqwest::Client::new();

    // Full-text search matches aliases too ("RDL").
    let res = client
        .get(format!("{base_url}/exercises?search=rdl"))
        .send()
        .await
        .unwrap();
    let page: PaginatedExercises = res.json().await.unwrap();
    let ids: Vec<i64> = page.data.iter().map(|e| e.id).collect();
    assert!(ids.contains(&47));
    assert!(ids.contains(&48));

    // Prefix search matches localized names, accent-insensitively.
    let res = client
        .get(format!("{base_url}/exercises?search=eleva"))
        .header("Accept-Language", "pt")
        .send()
        .await
        .unwrap();
    let page: PaginatedExercises = res.json().await.unwrap();
    assert!(page.data.iter().any(|e| e.id == 22));

    // Muscle filter.
    let res = client
        .get(format!("{base_url}/exercises?muscle=calves"))
        .send()
        .await
        .unwrap();
    let page: PaginatedExercises = res.json().await.unwrap();
    assert_eq!(page.pagination.total, 4);
    assert!(page.data.iter().all(|e| e.muscle == "calves"));

    // Equipment + movement type + joint tier.
    let res = client
        .get(format!(
            "{base_url}/exercises?equipment=cable&mechanic=isolation&max_joint_tier=1"
        ))
        .send()
        .await
        .unwrap();
    let page: PaginatedExercises = res.json().await.unwrap();
    assert!(!page.data.is_empty());
    assert!(
        page.data
            .iter()
            .all(|e| { e.equipment == "cable" && e.mechanic == "isolation" && e.joint_tier <= 1 })
    );

    // Movements that can be done one side at a time.
    let res = client
        .get(format!(
            "{base_url}/exercises?can_unilateral=true&limit=100"
        ))
        .send()
        .await
        .unwrap();
    let page: PaginatedExercises = res.json().await.unwrap();
    assert!(!page.data.is_empty());
    assert!(page.data.iter().all(|e| e.can_unilateral));
    assert!(page.data.iter().any(|e| e.id == 22));
    assert!(page.data.iter().any(|e| e.id == 2));

    let res = client
        .get(format!(
            "{base_url}/exercises?can_unilateral=false&limit=100"
        ))
        .send()
        .await
        .unwrap();
    let page: PaginatedExercises = res.json().await.unwrap();
    assert!(page.data.iter().all(|e| !e.can_unilateral));
    assert!(page.data.iter().any(|e| e.id == 1));

    // Sorting and pagination.
    let res = client
        .get(format!(
            "{base_url}/exercises?sort=name&order=desc&limit=5&page=2"
        ))
        .send()
        .await
        .unwrap();
    let page: PaginatedExercises = res.json().await.unwrap();
    assert_eq!(page.data.len(), 5);
    assert_eq!(page.pagination.page, 2);
    assert_eq!(page.pagination.per_page, 5);
    assert_eq!(page.pagination.total, 70);

    // An unsupported equipment value or muscle is a client error, not an empty page.
    let res = client
        .get(format!("{base_url}/exercises?equipment=spaceship"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    let res = client
        .get(format!("{base_url}/exercises?muscle=neck"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    let res = client
        .get(format!("{base_url}/exercises?joint_tier=9"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_programs_are_localized_and_complete() {
    let (base_url, _db) = spawn_test_server().await;
    let client = reqwest::Client::new();

    let res = client
        .get(format!("{base_url}/programs"))
        .header("Accept-Language", "en")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let programs: Vec<ProgramResponse> = res.json().await.unwrap();
    assert_eq!(programs.len(), 3);

    // The seed programs mirror the app's built-in templates.
    let upper_lower = &programs[0];
    assert_eq!(upper_lower.name, "Upper / Lower 4×");
    assert!(!upper_lower.description.is_empty());
    assert_eq!(upper_lower.days.len(), 4);

    let first_day = &upper_lower.days[0];
    assert_eq!(first_day.day_index, 1);
    assert_eq!(first_day.title, "Upper Body A");
    assert_eq!(first_day.exercises.len(), 6);

    let first_exercise = &first_day.exercises[0];
    assert_eq!(first_exercise.exercise_id, 3);
    assert_eq!(first_exercise.name, "Machine Chest Press");
    assert_eq!(first_exercise.muscle, "chest");
    assert!(!first_exercise.form_cue.is_empty());
    assert_eq!(first_exercise.target_sets, 3);
    assert_eq!(first_exercise.target_reps_min, 8);
    assert_eq!(first_exercise.target_reps_max, 12);
    assert_eq!(first_exercise.default_rir, 1);
    assert_eq!(first_exercise.exercise_order, 1);

    // Localized program and day names.
    let res = client
        .get(format!("{base_url}/programs/2"))
        .header("Accept-Language", "pt")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let program: ProgramResponse = res.json().await.unwrap();
    assert_eq!(program.name, "Corpo Inteiro 3×");
    assert_eq!(program.days.len(), 3);
    assert_eq!(program.days[0].title, "Corpo Inteiro A");
    assert_eq!(program.days[0].exercises[0].name, "Supino Máquina");

    let res = client
        .get(format!("{base_url}/programs/99"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_equipment_listing() {
    let (base_url, _db) = spawn_test_server().await;
    let client = reqwest::Client::new();

    let res = client
        .get(format!("{base_url}/equipment"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let items: Vec<EquipmentResponse> = res.json().await.unwrap();
    let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
    assert!(names.contains(&"cable"));
    assert!(names.contains(&"bodyweight"));
    assert!(items.iter().all(|i| i.exercise_count > 0));
    let total: i64 = items.iter().map(|i| i.exercise_count).sum();
    assert_eq!(total, 70);
}

#[tokio::test]
async fn test_cache_headers_and_vary() {
    let (base_url, _db) = spawn_test_server().await;
    let client = reqwest::Client::new();

    let res = client
        .get(format!("{base_url}/exercises"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    assert!(res.headers().contains_key("etag"));
    assert_eq!(
        res.headers().get("cache-control").unwrap(),
        "public, max-age=60"
    );
    assert_eq!(res.headers().get("vary").unwrap(), "Accept-Language");

    let etag = res
        .headers()
        .get("etag")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();

    let res_cached = client
        .get(format!("{base_url}/exercises"))
        .header("If-None-Match", etag)
        .send()
        .await
        .unwrap();
    assert_eq!(res_cached.status(), StatusCode::NOT_MODIFIED);
}
