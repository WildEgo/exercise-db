use exercise_db::{
    database,
    models::{
        KeyedTranslation, LocalizedText, TranslationMode,
        exercise::{ExerciseCreateRequest, ExerciseQueryParams, ExerciseUpdateRequest, Mechanic},
        program::{
            ProgramCreateRequest, ProgramDayInput, ProgramExerciseInput, ProgramListParams,
            ProgramUpdateRequest,
        },
    },
    services::{MutationError, exercises, programs},
};

fn plain(text: &str) -> LocalizedText {
    LocalizedText::Plain(text.to_string())
}

fn keyed(key: &str, translation: &str) -> LocalizedText {
    LocalizedText::Keyed(KeyedTranslation {
        i18n_key: key.to_string(),
        translation: translation.to_string(),
    })
}

fn many(items: &[(&str, &str)]) -> LocalizedText {
    LocalizedText::Many(
        items
            .iter()
            .map(|(key, translation)| KeyedTranslation {
                i18n_key: key.to_string(),
                translation: translation.to_string(),
            })
            .collect(),
    )
}

fn new_exercise() -> ExerciseCreateRequest {
    ExerciseCreateRequest {
        muscle: "chest".to_string(),
        name: plain("Landmine Chest Press"),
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
        translations: None,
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

    // A keyed name writes that locale only, leaving the request language alone.
    let localized = exercises::update(
        &db,
        "en",
        created.id,
        ExerciseUpdateRequest {
            muscle: None,
            name: Some(many(&[("pt", "Supino Landmine"), ("es", "Press Landmine")])),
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
    .await
    .unwrap();
    assert_eq!(localized.name, "Landmine Chest Press");

    let pt = exercises::get_by_id(&db, "pt", created.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(pt.name, "Supino Landmine");
    let es = exercises::get_by_id(&db, "es", created.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(es.name, "Press Landmine");

    // `?translations=all` embeds every stored locale for sync scripts.
    let mut query = empty_query();
    query.search = Some("Landmine Chest Press".to_string());
    query.translations = Some(TranslationMode::All);
    let listed = exercises::list(&db, "en", query).await.unwrap();
    let item = listed
        .data
        .iter()
        .find(|exercise| exercise.id == created.id)
        .unwrap();
    let names = item.translations.as_ref().unwrap();
    assert_eq!(names.get("pt").map(String::as_str), Some("Supino Landmine"));
    assert_eq!(names.get("es").map(String::as_str), Some("Press Landmine"));

    let updated = exercises::update(
        &db,
        "en",
        created.id,
        ExerciseUpdateRequest {
            muscle: Some("shoulders".to_string()),
            name: Some(plain("Half-Kneeling Landmine Press")),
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
        name: keyed("de", "Deutsch"),
        ..new_exercise()
    };
    assert!(matches!(
        exercises::create(&db, "en", bad_locale).await,
        Err(MutationError::Invalid(_))
    ));

    let long_cue = ExerciseCreateRequest {
        form_cue: Some("x".repeat(501)),
        ..new_exercise()
    };
    assert!(matches!(
        exercises::create(&db, "en", long_cue).await,
        Err(MutationError::Invalid(_))
    ));

    // Seeded programs prescribe exercise 3, so deleting it is refused.
    assert!(matches!(
        exercises::delete(&db, 3).await,
        Err(MutationError::Conflict(_))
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

fn new_program() -> ProgramCreateRequest {
    ProgramCreateRequest {
        name: plain("Push / Pull"),
        description: Some(plain("Two-day split.")),
        days: vec![
            ProgramDayInput {
                title: plain("Push"),
                description: Some(plain("Chest, shoulders and triceps.")),
                exercises: vec![
                    ProgramExerciseInput {
                        exercise_id: 3,
                        target_sets: Some(4),
                        target_reps_min: Some(6),
                        target_reps_max: Some(10),
                        default_rir: Some(1),
                    },
                    ProgramExerciseInput {
                        exercise_id: 32,
                        target_sets: None,
                        target_reps_min: None,
                        target_reps_max: None,
                        default_rir: None,
                    },
                ],
            },
            ProgramDayInput {
                title: plain("Pull"),
                description: Some(plain("Back and biceps.")),
                exercises: vec![ProgramExerciseInput {
                    exercise_id: 13,
                    target_sets: Some(3),
                    target_reps_min: Some(8),
                    target_reps_max: Some(12),
                    default_rir: Some(2),
                }],
            },
        ],
    }
}

#[tokio::test]
async fn program_crud() {
    let db = database::connect_with_url("sqlite::memory:").await.unwrap();

    let created = programs::create(&db, "en", new_program()).await.unwrap();
    assert_eq!(created.name, "Push / Pull");
    assert_eq!(created.description, "Two-day split.");
    assert_eq!(created.days.len(), 2);

    let push = &created.days[0];
    assert_eq!(push.day_index, 1);
    assert_eq!(push.title, "Push");
    assert_eq!(push.exercises.len(), 2);
    assert_eq!(push.exercises[0].exercise_id, 3);
    assert_eq!(push.exercises[0].target_sets, 4);
    assert_eq!(push.exercises[0].target_reps_min, 6);
    assert_eq!(push.exercises[0].target_reps_max, 10);
    assert_eq!(push.exercises[0].exercise_order, 1);
    // Omitted targets fall back to the documented defaults.
    assert_eq!(push.exercises[1].target_sets, 3);
    assert_eq!(push.exercises[1].target_reps_min, 6);
    assert_eq!(push.exercises[1].target_reps_max, 12);
    assert_eq!(push.exercises[1].default_rir, 1);
    assert_eq!(push.exercises[1].exercise_order, 2);

    // Renaming keeps the schedule.
    let updated = programs::update(
        &db,
        "en",
        created.id,
        ProgramUpdateRequest {
            name: Some(plain("Push / Pull 2×")),
            description: None,
            days: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(updated.name, "Push / Pull 2×");
    assert_eq!(updated.description, "Two-day split.");
    assert_eq!(updated.days.len(), 2);

    // Keyed values write another language without touching the request one.
    let localized = programs::update(
        &db,
        "en",
        created.id,
        ProgramUpdateRequest {
            name: Some(many(&[
                ("pt", "Empurrar / Puxar"),
                ("es", "Empujar / Jalar"),
            ])),
            description: Some(keyed("pt", "Divisão de dois dias.")),
            days: Some(vec![ProgramDayInput {
                title: keyed("pt", "Empurrar"),
                description: Some(keyed("pt", "Peito e ombros.")),
                exercises: vec![ProgramExerciseInput {
                    exercise_id: 3,
                    target_sets: Some(4),
                    target_reps_min: Some(6),
                    target_reps_max: Some(10),
                    default_rir: Some(1),
                }],
            }]),
        },
    )
    .await
    .unwrap();
    assert_eq!(localized.name, "Push / Pull 2×");
    assert_eq!(localized.description, "Two-day split.");
    // The schedule was replaced with a pt-only day, so the request language
    // falls back to that translation until an en day is written again.
    assert_eq!(localized.days[0].title, "Empurrar");

    let pt = programs::get(&db, "pt", created.id).await.unwrap().unwrap();
    assert_eq!(pt.name, "Empurrar / Puxar");
    assert_eq!(pt.description, "Divisão de dois dias.");
    let es = programs::get(&db, "es", created.id).await.unwrap().unwrap();
    assert_eq!(es.name, "Empujar / Jalar");

    let listed = programs::list(
        &db,
        "en",
        ProgramListParams {
            translations: Some(TranslationMode::All),
        },
    )
    .await
    .unwrap();
    let item = listed
        .iter()
        .find(|program| program.id == created.id)
        .unwrap();
    let translations = item.translations.as_ref().unwrap();
    assert_eq!(
        translations["name"].get("es").map(String::as_str),
        Some("Empujar / Jalar")
    );
    assert!(!item.days[0].translations.as_ref().unwrap().is_empty());
    assert_eq!(pt.days[0].title, "Empurrar");
    assert_eq!(pt.days[0].description, "Peito e ombros.");

    // Replacing the schedule keeps the program translations but rewrites days.
    let replaced = programs::update(
        &db,
        "en",
        created.id,
        ProgramUpdateRequest {
            name: None,
            description: Some(plain("One full-body day.")),
            days: Some(vec![ProgramDayInput {
                title: plain("Full body"),
                description: None,
                exercises: vec![ProgramExerciseInput {
                    exercise_id: 40,
                    target_sets: Some(5),
                    target_reps_min: Some(5),
                    target_reps_max: Some(8),
                    default_rir: Some(0),
                }],
            }]),
        },
    )
    .await
    .unwrap();
    assert_eq!(replaced.name, "Push / Pull 2×");
    assert_eq!(replaced.description, "One full-body day.");
    assert_eq!(replaced.days.len(), 1);
    assert_eq!(replaced.days[0].title, "Full body");
    assert_eq!(replaced.days[0].exercises[0].exercise_id, 40);

    let pt = programs::get(&db, "pt", created.id).await.unwrap().unwrap();
    assert_eq!(pt.name, "Empurrar / Puxar");
    // Day translations were replaced with the schedule, so they fall back.
    assert_eq!(pt.days.len(), 1);
    assert_eq!(pt.days[0].title, "Full body");

    programs::delete(&db, created.id).await.unwrap();
    assert!(matches!(
        programs::delete(&db, created.id).await,
        Err(MutationError::NotFound(_))
    ));
    assert!(
        programs::get(&db, "en", created.id)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn program_mutations_validate_payloads() {
    let db = database::connect_with_url("sqlite::memory:").await.unwrap();

    let no_days = ProgramCreateRequest {
        days: vec![],
        ..new_program()
    };
    assert!(matches!(
        programs::create(&db, "en", no_days).await,
        Err(MutationError::Invalid(_))
    ));

    let unnamed = ProgramCreateRequest {
        name: plain("  "),
        ..new_program()
    };
    assert!(matches!(
        programs::create(&db, "en", unnamed).await,
        Err(MutationError::Invalid(_))
    ));

    let unknown_exercise = ProgramCreateRequest {
        days: vec![ProgramDayInput {
            title: plain("Push"),
            description: None,
            exercises: vec![ProgramExerciseInput {
                exercise_id: 9999,
                target_sets: None,
                target_reps_min: None,
                target_reps_max: None,
                default_rir: None,
            }],
        }],
        ..new_program()
    };
    assert!(matches!(
        programs::create(&db, "en", unknown_exercise).await,
        Err(MutationError::Invalid(_))
    ));

    let duplicate = ProgramCreateRequest {
        days: vec![ProgramDayInput {
            title: plain("Push"),
            description: None,
            exercises: vec![
                ProgramExerciseInput {
                    exercise_id: 3,
                    target_sets: None,
                    target_reps_min: None,
                    target_reps_max: None,
                    default_rir: None,
                },
                ProgramExerciseInput {
                    exercise_id: 3,
                    target_sets: None,
                    target_reps_min: None,
                    target_reps_max: None,
                    default_rir: None,
                },
            ],
        }],
        ..new_program()
    };
    assert!(matches!(
        programs::create(&db, "en", duplicate).await,
        Err(MutationError::Invalid(_))
    ));

    let inverted_reps = ProgramCreateRequest {
        days: vec![ProgramDayInput {
            title: plain("Push"),
            description: None,
            exercises: vec![ProgramExerciseInput {
                exercise_id: 3,
                target_sets: Some(3),
                target_reps_min: Some(12),
                target_reps_max: Some(8),
                default_rir: None,
            }],
        }],
        ..new_program()
    };
    assert!(matches!(
        programs::create(&db, "en", inverted_reps).await,
        Err(MutationError::Invalid(_))
    ));

    let bad_locale = ProgramCreateRequest {
        name: keyed("de", "Drücken"),
        ..new_program()
    };
    assert!(matches!(
        programs::create(&db, "en", bad_locale).await,
        Err(MutationError::Invalid(_))
    ));

    let duplicate_locale = ProgramCreateRequest {
        name: many(&[("pt", "Drücken"), ("pt", "Drücken 2")]),
        ..new_program()
    };
    assert!(matches!(
        programs::create(&db, "en", duplicate_locale).await,
        Err(MutationError::Invalid(_))
    ));

    let no_translations = ProgramCreateRequest {
        name: LocalizedText::Many(vec![]),
        ..new_program()
    };
    assert!(matches!(
        programs::create(&db, "en", no_translations).await,
        Err(MutationError::Invalid(_))
    ));

    // A missing program is a 404, not a silent no-op.
    assert!(matches!(
        programs::update(
            &db,
            "en",
            9999,
            ProgramUpdateRequest {
                name: Some(plain("Ghost")),
                description: None,
                days: None,
            },
        )
        .await,
        Err(MutationError::NotFound(_))
    ));
}
