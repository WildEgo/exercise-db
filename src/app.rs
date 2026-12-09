use std::{sync::Arc, time::Duration};

use crate::{
    database, logging,
    models::{
        KeyedTranslation, LocalizedText, PaginationMeta, TranslationMode,
        exercise::{
            EquipmentResponse, ExerciseCreateRequest, ExerciseDetail, ExerciseQueryParams,
            ExerciseSortField, ExerciseSummary, ExerciseUpdateRequest, Mechanic,
            PaginatedExercises, SortOrder,
        },
        program::{
            ProgramCreateRequest, ProgramDay, ProgramDayInput, ProgramExercise,
            ProgramExerciseInput, ProgramListParams, ProgramResponse, ProgramUpdateRequest,
        },
    },
    services::{exercises, programs},
};
use anyhow::Result;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use db_common::{
    auth::{self, AuthConfig},
    cache::{self, CacheConfig},
    error::ApiError,
    extract::{ApiJson, ApiQuery},
    locale::{Locale, locale_middleware},
};
use scalar_api_reference::axum::router as scalar_router;
use sea_orm::{ConnectionTrait, DatabaseBackend, DatabaseConnection, Statement};
use serde::Serialize;
use serde_json::json;
use tower_http::{
    compression::CompressionLayer,
    trace::{DefaultMakeSpan, DefaultOnFailure, TraceLayer},
};
use tracing::{Level, Span, debug, error, info, warn};
use utoipa::OpenApi;

/// Shared application state.
pub struct AppState {
    pub db: DatabaseConnection,
}

impl AppState {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

const SLOW_REQUEST: Duration = Duration::from_millis(100);

/// Only users in this forward-auth group may mutate the catalogue.
const AUTH: AuthConfig = AuthConfig::new("exercise-admin");

/// All successful reads are cacheable except health, schema and docs.
const CACHE: CacheConfig = CacheConfig::all().skip(&["/health", "/openapi.json", "/docs"]);

#[derive(Debug, Serialize, utoipa::ToSchema)]
struct HealthResponse {
    status: &'static str,
    database: &'static str,
}

/// Liveness probe that also proves the database answers a query.
#[utoipa::path(
    get,
    path = "/health",
    operation_id = "health.check",
    description = "Liveness and database readiness probe.",
    tag = "Health",
    responses(
        (status = 200, description = "The API is up and the database answers", body = HealthResponse),
        (status = 503, description = "The database is unavailable", body = HealthResponse),
    ),
)]
async fn health(State(state): State<Arc<AppState>>) -> Response {
    let statement = Statement::from_string(DatabaseBackend::Sqlite, "SELECT 1".to_owned());

    match state.db.query_one_raw(statement).await {
        Ok(_) => (
            StatusCode::OK,
            Json(HealthResponse {
                status: "ok",
                database: "ok",
            }),
        )
            .into_response(),
        Err(err) => {
            error!(error = %err, "health check failed");

            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(HealthResponse {
                    status: "degraded",
                    database: "down",
                }),
            )
                .into_response()
        }
    }
}

/// Search and filter the exercise catalogue.
#[utoipa::path(
    get,
    path = "/exercises",
    operation_id = "exercises.list",
    description = "Search exercises by localized names and aliases, and filter by muscle, equipment, movement type, unilateral capability and joint-safety tier.",
    tag = "Exercises",
    params(
        ("search" = Option<String>, Query, description = "Search query matching localized names or aliases (e.g. 'press', 'rdl', 'barra')"),
        ("muscle" = Option<String>, Query, description = "Primary muscle: chest, back, shoulders, biceps, triceps, quads, hamstrings, glutes, calves, abs"),
        ("equipment" = Option<String>, Query, description = "Equipment: barbell, smith-machine, dumbbell, kettlebell, machine, cable, band, bodyweight"),
        ("mechanic" = Option<Mechanic>, Query, description = "compound or isolation"),
        ("can_unilateral" = Option<bool>, Query, description = "true keeps only movements that can be done one side at a time"),
        ("joint_tier" = Option<i64>, Query, description = "Exact joint-safety tier: 1 machine/cable, 2 neutral/dumbbell, 3 free weight"),
        ("max_joint_tier" = Option<i64>, Query, description = "Include tiers at or below this value, e.g. 1 for the most joint-friendly movements"),
        ("page" = Option<i64>, Query, description = "Page number (1-based, default 1)"),
        ("limit" = Option<i64>, Query, description = "Page size (default 20, max 100)"),
        ("sort" = Option<ExerciseSortField>, Query, description = "Field to sort by: id, name, muscle, equipment, joint_tier"),
        ("order" = Option<SortOrder>, Query, description = "Sort direction: asc or desc"),
        ("translations" = Option<TranslationMode>, Query, description = "Set to `all` to embed every stored name in each exercise"),
        ("Accept-Language" = Option<String>, Header, description = "Preferred locale: en, pt, es, fr (default en)"),
    ),
    responses(
        (status = 200, description = "Paginated exercises; with `translations=all` each item carries its stored locales", body = PaginatedExercises),
        (status = 400, description = "An equipment value or joint tier is unsupported"),
    ),
)]
async fn list_exercises(
    State(state): State<Arc<AppState>>,
    locale: Locale,
    ApiQuery(params): ApiQuery<ExerciseQueryParams>,
) -> Result<Json<PaginatedExercises>, ApiError> {
    Ok(Json(
        exercises::list(&state.db, locale.as_str(), params).await?,
    ))
}

/// Export every exercise in detail form.
#[utoipa::path(
    get,
    path = "/exercises/export",
    operation_id = "exercises.export",
    description = "Return the whole catalogue in detail form, for clients that mirror it offline (e.g. the iOS app).",
    tag = "Exercises",
    params(
        ("Accept-Language" = Option<String>, Header, description = "Preferred locale: en, pt, es, fr (default en)"),
    ),
    responses(
        (status = 200, description = "Every exercise with its cue, secondary muscles and alternatives", body = Vec<ExerciseDetail>),
    ),
)]
async fn export_exercises(
    State(state): State<Arc<AppState>>,
    locale: Locale,
) -> Result<Json<Vec<ExerciseDetail>>, ApiError> {
    Ok(Json(
        exercises::export_all(&state.db, locale.as_str()).await?,
    ))
}

/// Get detailed exercise information by id.
#[utoipa::path(
    get,
    path = "/exercises/{id}",
    operation_id = "exercises.get",
    description = "Get an exercise by id (e.g. 22), including its coaching cue, aliases, secondary muscles and joint-friendly alternatives.",
    tag = "Exercises",
    params(
        ("id" = i64, Path, description = "Exercise ID"),
        ("Accept-Language" = Option<String>, Header, description = "Preferred locale: en, pt, es, fr (default en)"),
    ),
    responses(
        (status = 200, description = "Detailed exercise information", body = ExerciseDetail),
        (status = 404, description = "Exercise not found"),
    ),
)]
async fn get_exercise(
    State(state): State<Arc<AppState>>,
    locale: Locale,
    Path(id): Path<i64>,
) -> Result<Json<ExerciseDetail>, ApiError> {
    exercises::get_by_id(&state.db, locale.as_str(), id)
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::not_found().with_detail(format!("Exercise {id} not found")))
}

/// Create an exercise in the shared catalogue.
#[utoipa::path(
    post,
    path = "/exercises",
    operation_id = "exercises.create",
    description = "Create an exercise. The muscle must be part of the fixed vocabulary.",
    tag = "Exercises",
    request_body = ExerciseCreateRequest,
    params(
        ("Remote-Groups" = Option<String>, Header, description = "Forward-auth groups injected by the reverse proxy; requests without an admin group are rejected"),
        ("Accept-Language" = Option<String>, Header, description = "Preferred locale for the response: en, pt, es, fr (default en)"),
    ),
    responses(
        (status = 201, description = "The exercise was created", body = ExerciseDetail),
        (status = 400, description = "Invalid payload or unknown muscle"),
        (status = 403, description = "The request did not come from an authorized user"),
    ),
)]
async fn create_exercise(
    State(state): State<Arc<AppState>>,
    locale: Locale,
    ApiJson(payload): ApiJson<ExerciseCreateRequest>,
) -> Result<(StatusCode, Json<ExerciseDetail>), ApiError> {
    let exercise = exercises::create(&state.db, locale.as_str(), payload).await?;
    Ok((StatusCode::CREATED, Json(exercise)))
}

/// Update an exercise; omitted fields keep their current value.
#[utoipa::path(
    patch,
    path = "/exercises/{id}",
    operation_id = "exercises.update",
    description = "Update an exercise by id. Omitted fields keep their value; `locales` entries are added or updated, while `aliases`, `secondary_muscles` and `alternatives` replace their previous set.",
    tag = "Exercises",
    request_body = ExerciseUpdateRequest,
    params(
        ("id" = i64, Path, description = "Exercise ID"),
        ("Remote-Groups" = Option<String>, Header, description = "Forward-auth groups injected by the reverse proxy; requests without an admin group are rejected"),
        ("Accept-Language" = Option<String>, Header, description = "Preferred locale for the response: en, pt, es, fr (default en)"),
    ),
    responses(
        (status = 200, description = "The updated exercise", body = ExerciseDetail),
        (status = 400, description = "Invalid payload or unknown muscle"),
        (status = 403, description = "The request did not come from an authorized user"),
        (status = 404, description = "Exercise not found"),
    ),
)]
async fn update_exercise(
    State(state): State<Arc<AppState>>,
    locale: Locale,
    Path(id): Path<i64>,
    ApiJson(payload): ApiJson<ExerciseUpdateRequest>,
) -> Result<Json<ExerciseDetail>, ApiError> {
    Ok(Json(
        exercises::update(&state.db, locale.as_str(), id, payload).await?,
    ))
}

/// Delete an exercise with its names, aliases and links.
#[utoipa::path(
    delete,
    path = "/exercises/{id}",
    operation_id = "exercises.delete",
    description = "Delete an exercise by id. Its localized names, aliases, secondary muscles and alternative links are removed with it. An exercise still prescribed by a program is refused.",
    tag = "Exercises",
    params(
        ("id" = i64, Path, description = "Exercise ID"),
        ("Remote-Groups" = Option<String>, Header, description = "Forward-auth groups injected by the reverse proxy; requests without an admin group are rejected"),
    ),
    responses(
        (status = 204, description = "The exercise was deleted"),
        (status = 403, description = "The request did not come from an authorized user"),
        (status = 404, description = "Exercise not found"),
        (status = 409, description = "A program still prescribes this exercise"),
    ),
)]
async fn delete_exercise(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    exercises::delete(&state.db, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// List the equipment vocabulary in use, with catalogue counts.
#[utoipa::path(
    get,
    path = "/equipment",
    operation_id = "equipment.list",
    description = "List every equipment value present in the catalogue with its exercise count, for building filter menus.",
    tag = "Equipment",
    responses(
        (status = 200, description = "Equipment values and their counts", body = Vec<EquipmentResponse>),
    ),
)]
async fn list_equipment(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<EquipmentResponse>>, ApiError> {
    Ok(Json(exercises::list_equipment(&state.db).await?))
}

/// List the ready-made programs, with every day and exercise inline.
#[utoipa::path(
    get,
    path = "/programs",
    operation_id = "programs.list",
    description = "List the default training programs, each with its days and prescribed exercises, ready to be copied into a client's own plan tables. Localized with the Accept-Language header.",
    tag = "Programs",
    params(
        ("Accept-Language" = Option<String>, Header, description = "Preferred locale: en, pt, es, fr (default en)"),
        ("translations" = Option<TranslationMode>, Query, description = "Set to `all` to embed every stored program and day translation"),
    ),
    responses(
        (status = 200, description = "The default programs; with `translations=all` each program and day carries its stored locales", body = Vec<ProgramResponse>),
    ),
)]
async fn list_programs(
    State(state): State<Arc<AppState>>,
    locale: Locale,
    ApiQuery(params): ApiQuery<ProgramListParams>,
) -> Result<Json<Vec<ProgramResponse>>, ApiError> {
    Ok(Json(
        programs::list(&state.db, locale.as_str(), params).await?,
    ))
}

/// Get one program by id.
#[utoipa::path(
    get,
    path = "/programs/{id}",
    operation_id = "programs.get",
    description = "Get a default program by id, including its days, prescribed sets and rep ranges.",
    tag = "Programs",
    params(
        ("id" = i64, Path, description = "Program ID"),
        ("Accept-Language" = Option<String>, Header, description = "Preferred locale: en, pt, es, fr (default en)"),
    ),
    responses(
        (status = 200, description = "The program", body = ProgramResponse),
        (status = 404, description = "Program not found"),
    ),
)]
async fn get_program(
    State(state): State<Arc<AppState>>,
    locale: Locale,
    Path(id): Path<i64>,
) -> Result<Json<ProgramResponse>, ApiError> {
    programs::get(&state.db, locale.as_str(), id)
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::not_found().with_detail(format!("Program {id} not found")))
}

/// Create a program with its days and prescribed exercises.
#[utoipa::path(
    post,
    path = "/programs",
    operation_id = "programs.create",
    description = "Create a program. Days are indexed by their position in the request, and each one needs at least one exercise from this catalogue.",
    tag = "Programs",
    request_body = ProgramCreateRequest,
    params(
        ("Remote-Groups" = Option<String>, Header, description = "Forward-auth groups injected by the reverse proxy; requests without an admin group are rejected"),
        ("Accept-Language" = Option<String>, Header, description = "Preferred locale for the response: en, pt, es, fr (default en)"),
    ),
    responses(
        (status = 201, description = "The program was created", body = ProgramResponse),
        (status = 400, description = "Invalid payload, unknown exercise or unsupported locale"),
        (status = 403, description = "The request did not come from an authorized user"),
    ),
)]
async fn create_program(
    State(state): State<Arc<AppState>>,
    locale: Locale,
    ApiJson(payload): ApiJson<ProgramCreateRequest>,
) -> Result<(StatusCode, Json<ProgramResponse>), ApiError> {
    let program = programs::create(&state.db, locale.as_str(), payload).await?;
    Ok((StatusCode::CREATED, Json(program)))
}

/// Update a program; omitted fields keep their current value.
#[utoipa::path(
    patch,
    path = "/programs/{id}",
    operation_id = "programs.update",
    description = "Update a program by id. Omitted fields keep their value; when `days` is sent it replaces the whole schedule, including day titles, descriptions and prescriptions.",
    tag = "Programs",
    request_body = ProgramUpdateRequest,
    params(
        ("id" = i64, Path, description = "Program ID"),
        ("Remote-Groups" = Option<String>, Header, description = "Forward-auth groups injected by the reverse proxy; requests without an admin group are rejected"),
        ("Accept-Language" = Option<String>, Header, description = "Preferred locale for the response: en, pt, es, fr (default en)"),
    ),
    responses(
        (status = 200, description = "The updated program", body = ProgramResponse),
        (status = 400, description = "Invalid payload, unknown exercise or unsupported locale"),
        (status = 403, description = "The request did not come from an authorized user"),
        (status = 404, description = "Program not found"),
    ),
)]
async fn update_program(
    State(state): State<Arc<AppState>>,
    locale: Locale,
    Path(id): Path<i64>,
    ApiJson(payload): ApiJson<ProgramUpdateRequest>,
) -> Result<Json<ProgramResponse>, ApiError> {
    Ok(Json(
        programs::update(&state.db, locale.as_str(), id, payload).await?,
    ))
}

/// Delete a program with its days and prescriptions.
#[utoipa::path(
    delete,
    path = "/programs/{id}",
    operation_id = "programs.delete",
    description = "Delete a program by id. Its localized texts, days and prescribed exercises are removed with it.",
    tag = "Programs",
    params(
        ("id" = i64, Path, description = "Program ID"),
        ("Remote-Groups" = Option<String>, Header, description = "Forward-auth groups injected by the reverse proxy; requests without an admin group are rejected"),
    ),
    responses(
        (status = 204, description = "The program was deleted"),
        (status = 403, description = "The request did not come from an authorized user"),
        (status = 404, description = "Program not found"),
    ),
)]
async fn delete_program(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    programs::delete(&state.db, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Exercise DB API",
        version = env!("CARGO_PKG_VERSION"),
        description = "Curated strength-training catalogue API: localized exercise search, equipment and muscle filters, coaching cues, joint-safety tiers, joint-friendly alternatives and ready-made programs."
    ),
    paths(
        health,
        list_exercises,
        export_exercises,
        get_exercise,
        create_exercise,
        update_exercise,
        delete_exercise,
        list_equipment,
        list_programs,
        get_program,
        create_program,
        update_program,
        delete_program,
    ),
    components(schemas(
        HealthResponse,
        ExerciseSummary,
        ExerciseDetail,
        ExerciseCreateRequest,
        ExerciseUpdateRequest,
        EquipmentResponse,
        PaginatedExercises,
        PaginationMeta,
        ExerciseSortField,
        SortOrder,
        Mechanic,
        ProgramResponse,
        ProgramDay,
        ProgramExercise,
        ProgramCreateRequest,
        ProgramUpdateRequest,
        ProgramDayInput,
        ProgramExerciseInput,
        LocalizedText,
        KeyedTranslation,
        TranslationMode,
    )),
)]
struct ApiDoc;

async fn openapi() -> Json<utoipa::openapi::OpenApi> {
    Json(ApiDoc::openapi())
}

async fn docs_redirect() -> Redirect {
    Redirect::permanent("/docs")
}

/// Builds the production router, including auth, cache, locale and the docs UI.
pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(docs_redirect))
        .route("/health", get(health))
        .route("/openapi.json", get(openapi))
        .route("/exercises", get(list_exercises).post(create_exercise))
        .route("/exercises/export", get(export_exercises))
        .route(
            "/exercises/{id}",
            get(get_exercise)
                .patch(update_exercise)
                .delete(delete_exercise),
        )
        .route("/equipment", get(list_equipment))
        .route("/programs", get(list_programs).post(create_program))
        .route(
            "/programs/{id}",
            get(get_program)
                .patch(update_program)
                .delete(delete_program),
        )
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(DefaultMakeSpan::new().include_headers(false))
                .on_response(|response: &Response, latency: Duration, _span: &Span| {
                    let status = response.status();
                    let latency_ms = latency.as_millis();

                    if latency >= SLOW_REQUEST {
                        warn!(%status, latency_ms, "slow request");
                    } else {
                        debug!(%status, latency_ms, "request finished");
                    }
                })
                .on_failure(DefaultOnFailure::new().level(Level::WARN)),
        )
        .layer(axum::middleware::from_fn(cache::cache_headers(CACHE)))
        .layer(axum::middleware::from_fn(auth::require_admin(AUTH)))
        .layer(CompressionLayer::new())
        // Outermost of the API layers: every rejection, including the auth
        // guard's, is translated with the request locale.
        .layer(axum::middleware::from_fn(locale_middleware))
        .with_state(state)
        .merge(scalar_router(
            "/docs",
            &json!({
                "url": "/openapi.json",
                "theme": "purple",
                "showOperationId": true,
                "telemetry": false,
                "expandAllModelSections": true,
                "defaultOpenAllTags": true,
                "showDeveloperTools": "never"
            }),
        ))
}

/// The generated OpenAPI document.
pub fn openapi_doc() -> utoipa::openapi::OpenApi {
    ApiDoc::openapi()
}

/// Runs the HTTP server until shutdown.
pub async fn run() -> Result<()> {
    // `exercise-db --openapi` prints the schema and exits before any database
    // setup. The release workflow uses this to publish openapi.json.
    if std::env::args().skip(1).any(|arg| arg == "--openapi") {
        println!("{}", openapi_doc().to_pretty_json()?);
        return Ok(());
    }

    logging::init();

    let db = database::connect().await?;
    let app = router(Arc::new(AppState::new(db)));

    let port = std::env::var("PORT").unwrap_or_else(|_| "8084".to_string());
    let addr = format!("0.0.0.0:{port}");
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    info!(address = %format!("http://{addr}"), "listening");
    axum::serve(listener, app).await?;

    Ok(())
}
