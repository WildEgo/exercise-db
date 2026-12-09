use std::sync::Arc;

use exercise_db::{
    database,
    models::{
        exercise::{EquipmentResponse, ExerciseDetail, PaginatedExercises},
        program::ProgramResponse,
    },
};
use reqwest::StatusCode;
use sea_orm::DatabaseConnection;
use serde_json::Value;

async fn spawn_test_server() -> (String, DatabaseConnection) {
    let db = database::connect_with_url("sqlite::memory:").await.unwrap();
    let app = exercise_db::app::router(Arc::new(exercise_db::app::AppState::new(db.clone())));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    (format!("http://{addr}"), db)
}

#[tokio::test]
async fn test_forward_auth_guards_mutations() {
    let (base_url, _db) = spawn_test_server().await;
    let client = reqwest::Client::new();
    let payload = serde_json::json!({
        "muscle": "chest",
        "name": "Auth Probe",
        "equipment": "bodyweight"
    });

    // The production router rejects an unauthenticated write.
    let res = client
        .post(format!("{base_url}/exercises"))
        .json(&payload)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // The rejection is generic: it must not reveal the required group name.
    let body = res.text().await.unwrap();
    assert!(body.contains("\"error\""));
    assert!(!body.contains("exercise-admin"));

    let res = client
        .post(format!("{base_url}/exercises"))
        .header("Accept-Language", "pt")
        .json(&payload)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    assert!(res.text().await.unwrap().contains("Não tem acesso"));

    let res = client
        .post(format!("{base_url}/exercises"))
        .header("Remote-Groups", "admins, pharma-admin")
        .json(&payload)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let res = client
        .post(format!("{base_url}/exercises"))
        .header("Remote-Groups", "admins, exercise-admin")
        .json(&payload)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let created: ExerciseDetail = res.json().await.unwrap();
    assert_eq!(created.name, "Auth Probe");

    // Reads stay public.
    let res = client
        .get(format!("{base_url}/exercises"))
        .send()
        .await
        .unwrap();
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

#[tokio::test]
async fn test_program_crud_over_http() {
    let (base_url, _db) = spawn_test_server().await;
    let client = reqwest::Client::new();

    let body = serde_json::json!({
        "name": "Upper / Lower 2×",
        "description": "A two-day test program.",
        "days": [{
            "title": "Upper",
            "description": "Push and pull.",
            "exercises": [
                {
                    "exercise_id": 3,
                    "target_sets": 4,
                    "target_reps_min": 6,
                    "target_reps_max": 10,
                    "default_rir": 1
                }
            ]
        }]
    });

    let res = client
        .post(format!("{base_url}/programs"))
        .header("Remote-Groups", "exercise-admin")
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let created: ProgramResponse = res.json().await.unwrap();
    assert_eq!(created.name, "Upper / Lower 2×");
    assert_eq!(created.days.len(), 1);
    assert_eq!(created.days[0].title, "Upper");
    assert_eq!(created.days[0].exercises[0].exercise_order, 1);

    // A partial update keeps the schedule.
    let res = client
        .patch(format!("{base_url}/programs/{}", created.id))
        .header("Remote-Groups", "exercise-admin")
        .json(&serde_json::json!({ "name": "Renamed" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let updated: ProgramResponse = res.json().await.unwrap();
    assert_eq!(updated.name, "Renamed");
    assert_eq!(updated.description, "A two-day test program.");
    assert_eq!(updated.days.len(), 1);

    // Invalid payloads and unknown exercises are client errors.
    let res = client
        .post(format!("{base_url}/programs"))
        .header("Remote-Groups", "exercise-admin")
        .json(&serde_json::json!({ "name": "Empty", "days": [] }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    let res = client
        .post(format!("{base_url}/programs"))
        .header("Remote-Groups", "exercise-admin")
        .json(&serde_json::json!({
            "name": "Ghost exercise",
            "days": [{
                "title": "Day",
                "exercises": [{ "exercise_id": 9999 }]
            }]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // Updating or deleting a missing program is a 404.
    let res = client
        .patch(format!("{base_url}/programs/9999"))
        .header("Remote-Groups", "exercise-admin")
        .json(&serde_json::json!({ "name": "Ghost" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    let res = client
        .delete(format!("{base_url}/programs/{}", created.id))
        .header("Remote-Groups", "exercise-admin")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    let res = client
        .get(format!("{base_url}/programs/{}", created.id))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    let res = client
        .delete(format!("{base_url}/programs/{}", created.id))
        .header("Remote-Groups", "exercise-admin")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}
