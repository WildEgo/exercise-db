use std::collections::HashMap;

use exercise_db::{
    database,
    models::exercise::{
        ExerciseCreateRequest, ExerciseQueryParams, ExerciseUpdateRequest, Mechanic,
    },
    services::{MutationError, exercises},
};

fn new_exercise() -> ExerciseCreateRequest {
    ExerciseCreateRequest {
        muscle: "chest".to_string(),
        name: "Landmine Chest Press".to_string(),
        locales: Some(HashMap::from([(
            "pt".to_string(),
            "Supino Landmine".to_string(),
        )])),
        aliases: Some(vec!["Landmine Press".to_string()]),
        equipment: "barbell".to_string(),
        mechanic: Some(Mechanic::Compound),
        can_unilateral: Some(true),
        joint_tier: Some(2),
        form_cue: Some("Press at a 45-degree angle.".to_string()),
        secondary_muscles: Some(vec!["shoulders".to_string(), "triceps".to_string()]),
        alternatives: Some(vec![3]),
    }
}

fn empty_query() -> ExerciseQueryParams {
    ExerciseQueryParams {
        search: None,
        muscle: None,
        equipment: None,
        mechanic: None,
        can_unilateral: None,
        joint_tier: None,
        max_joint_tier: None,
        page: None,
        limit: None,
        sort: None,
        order: None,
    }
}

#[tokio::test]
async fn exercise_crud() {
    let db = database::connect_with_url("sqlite::memory:").await.unwrap();

    let created = exercises::create(&db, "en", new_exercise()).await.unwrap();
    assert_eq!(created.name, "Landmine Chest Press");
    assert_eq!(created.muscle, "chest");
    assert_eq!(created.equipment, "barbell");
    assert_eq!(created.mechanic, "compound");
    assert!(created.can_unilateral);
    assert_eq!(created.joint_tier, 2);
    assert_eq!(created.data_quality, "curated");
    assert_eq!(created.aliases, vec!["Landmine Press"]);
    assert_eq!(created.secondary_muscles, vec!["shoulders", "triceps"]);
    assert_eq!(created.alternatives[0].id, 3);

    // The FTS index is rebuilt on write, so a new alias is searchable.
    let mut query = empty_query();
    query.search = Some("Landmine".to_string());
    let found = exercises::list(&db, "en", query).await.unwrap();
    assert!(found.data.iter().any(|e| e.id == created.id));

    // Localized names resolve from Accept-Language.
    let pt = exercises::get_by_id(&db, "pt", created.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(pt.name, "Supino Landmine");

    let updated = exercises::update(
        &db,
        "en",
        created.id,
        ExerciseUpdateRequest {
            muscle: Some("shoulders".to_string()),
            name: Some("Half-Kneeling Landmine Press".to_string()),
            locales: Some(HashMap::from([(
                "es".to_string(),
                "Press Landmine".to_string(),
            )])),
            aliases: Some(vec!["Landmine".to_string()]),
            equipment: None,
            mechanic: None,
            can_unilateral: Some(false),
            joint_tier: Some(1),
            form_cue: Some("Kneel on the same side as the pressing arm.".to_string()),
            data_quality: Some("verified".to_string()),
            secondary_muscles: Some(vec!["chest".to_string(), "triceps".to_string()]),
            alternatives: Some(vec![2]),
        },
    )
    .await
    .unwrap();
    assert_eq!(updated.name, "Half-Kneeling Landmine Press");
    assert_eq!(updated.muscle, "shoulders");
    assert!(!updated.can_unilateral);
    assert_eq!(updated.joint_tier, 1);
    assert_eq!(updated.data_quality, "verified");
    assert_eq!(updated.aliases, vec!["Landmine"]);
    assert_eq!(updated.secondary_muscles, vec!["chest", "triceps"]);
    assert_eq!(updated.alternatives[0].id, 2);
    assert_eq!(updated.mechanic, "compound");

    // Clearing the cue with an empty string.
    let cleared = exercises::update(
        &db,
        "en",
        updated.id,
        ExerciseUpdateRequest {
            muscle: None,
            name: None,
            locales: None,
            aliases: None,
            equipment: None,
            mechanic: None,
            can_unilateral: None,
            joint_tier: None,
            form_cue: Some(String::new()),
            data_quality: None,
            secondary_muscles: None,
            alternatives: None,
        },
    )
    .await
    .unwrap();
    assert!(cleared.form_cue.is_empty());

    exercises::delete(&db, created.id).await.unwrap();
    assert!(matches!(
        exercises::delete(&db, created.id).await,
        Err(MutationError::NotFound(_))
    ));
    assert!(
        exercises::get_by_id(&db, "en", created.id)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn mutations_validate_payloads() {
    let db = database::connect_with_url("sqlite::memory:").await.unwrap();

    let unknown_muscle = ExerciseCreateRequest {
        muscle: "neck".to_string(),
        ..new_exercise()
    };
    assert!(matches!(
        exercises::create(&db, "en", unknown_muscle).await,
        Err(MutationError::Invalid(_))
    ));

    let bad_equipment = ExerciseCreateRequest {
        equipment: "spaceship".to_string(),
        ..new_exercise()
    };
    assert!(matches!(
        exercises::create(&db, "en", bad_equipment).await,
        Err(MutationError::Invalid(_))
    ));

    let bad_tier = ExerciseCreateRequest {
        joint_tier: Some(4),
        ..new_exercise()
    };
    assert!(matches!(
        exercises::create(&db, "en", bad_tier).await,
        Err(MutationError::Invalid(_))
    ));

    let primary_as_secondary = ExerciseCreateRequest {
        secondary_muscles: Some(vec!["chest".to_string()]),
        ..new_exercise()
    };
    assert!(matches!(
        exercises::create(&db, "en", primary_as_secondary).await,
        Err(MutationError::Invalid(_))
    ));

    let unknown_alternative = ExerciseCreateRequest {
        alternatives: Some(vec![9999]),
        ..new_exercise()
    };
    assert!(matches!(
        exercises::create(&db, "en", unknown_alternative).await,
        Err(MutationError::Invalid(_))
    ));

    let bad_locale = ExerciseCreateRequest {
        locales: Some(HashMap::from([("de".to_string(), "Deutsch".to_string())])),
        ..new_exercise()
    };
    assert!(matches!(
        exercises::create(&db, "en", bad_locale).await,
        Err(MutationError::Invalid(_))
    ));

    // A missing exercise is a 404, not a silent no-op.
    assert!(matches!(
        exercises::update(
            &db,
            "en",
            9999,
            ExerciseUpdateRequest {
                muscle: None,
                name: None,
                locales: None,
                aliases: None,
                equipment: None,
                mechanic: None,
                can_unilateral: None,
                joint_tier: None,
                form_cue: None,
                data_quality: None,
                secondary_muscles: None,
                alternatives: None,
            },
        )
        .await,
        Err(MutationError::NotFound(_))
    ));
}
