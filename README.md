# Exercise DB

A curated strength-training catalogue built on **Axum**, **SeaORM** and
**SQLite FTS5**, in the same shape as [`food-db`](file:///home/ego/Documents/hypertr0phy/food-db)
and [`pharma-db`](file:///home/ego/Documents/hypertr0phy/pharma-db).

The data is written for hypertr0phy itself: 70 movements, one coaching cue each,
localized names, secondary muscles and joint-friendly alternatives. Nothing is
imported from wger or another upstream dataset, so the catalogue is not tied to
their freshness, coverage or accuracy.

## Features

- **Curated catalogue**: 70 exercises across 10 muscles, each with equipment,
  movement type, unilateral capability, a joint-safety tier and a coaching cue.
- **Full localization (`Accept-Language`)**: `en`, `pt`, `es` and `fr` for
  exercise names, with `Vary: Accept-Language`.
- **Default programs**: three ready-made programs (full body, upper/lower,
  push/pull/legs) with days, sets and rep ranges, for a client to copy on first
  run.
- **Fast full-text search**: SQLite FTS5 over localized names and aliases, so
  `rdl`, `barra` or `lateral` find the movement without scanning.
- **Precise filters**: muscle, equipment vocabulary, compound/isolation,
  `can_unilateral`, exact joint tier or `max_joint_tier`, plus pagination and
  sorting.
- **Joint-friendly alternatives**: every exercise links to movements that
  replace it, with a tier ranking machines and cables above free weights.
- **HTTP caching**: strong `ETag`, `Cache-Control: public, max-age=60` and
  conditional `304 Not Modified` handling.
- **OpenAPI & Scalar documentation**: `/docs` and `/openapi.json`.

---

## API Endpoints

| Method | Path | Description |
|---|---|---|
| `GET` | `/health` | Liveness and database readiness check |
| `GET` | `/exercises` | Search and filter exercises with pagination |
| `GET` | `/exercises/export` | Whole catalogue in detail form, for clients that mirror it offline |
| `POST` | `/exercises` | Create an exercise (requires `exercise-admin`) |
| `GET` | `/exercises/{id}` | Get an exercise by id (e.g. `22`) |
| `PATCH` | `/exercises/{id}` | Update an exercise (requires `exercise-admin`) |
| `DELETE` | `/exercises/{id}` | Delete an exercise (requires `exercise-admin`) |
| `GET` | `/equipment` | Equipment vocabulary in use, with counts |
| `GET` | `/programs` | Default programs, with days and prescribed exercises inline |
| `POST` | `/programs` | Create a program with its days and prescriptions (requires `exercise-admin`) |
| `GET` | `/programs/{id}` | One default program |
| `PATCH` | `/programs/{id}` | Update a program (requires `exercise-admin`) |
| `DELETE` | `/programs/{id}` | Delete a program (requires `exercise-admin`) |
| `GET` | `/docs` | Interactive Scalar API Reference |
| `GET` | `/openapi.json` | Generated OpenAPI 3.1 specification |

---

## Exercise Response Format

`GET /exercises/{id}` returns:

```json
{
  "id": 22,
  "name": "Cable Lateral Raise",
  "muscle": "shoulders",
  "equipment": "cable",
  "mechanic": "isolation",
  "can_unilateral": true,
  "joint_tier": 1,
  "form_cue": "Stand side-on to the stack, lead with the elbow, and raise the arm to shoulder height without shrugging or swinging the torso.",
  "data_quality": "curated",
  "aliases": ["Single-Arm Cable Lateral"],
  "secondary_muscles": ["back"],
  "alternatives": [{ "id": 23, "name": "Dumbbell Lateral Raise" }]
}
```

Exercises have no slug: they are identified by `id` everywhere, including in
logged sets, plans and program entries. `muscle` and `secondary_muscles` use the
fixed vocabulary `chest`, `back`, `shoulders`, `biceps`, `triceps`, `quads`,
`hamstrings`, `glutes`, `calves`, `abs`, so clients can map them onto their own
enums. `can_unilateral` is `true` for movements that also work one side at a
time.

`joint_tier` ranks how forgiving a movement is for joints: `1` machine/cable,
`2` neutral grip or dumbbell, `3` free weight or barbell. Lists use a slimmer
shape without `form_cue`, `secondary_muscles` or `alternatives`, wrapped in
pagination metadata:

```json
{
  "data": [
    {
      "id": 22,
      "name": "Cable Lateral Raise",
      "muscle": "shoulders",
      "equipment": "cable",
      "mechanic": "isolation",
      "can_unilateral": true,
      "joint_tier": 1,
      "aliases": ["Single-Arm Cable Lateral"]
    }
  ],
  "pagination": { "total": 70, "page": 1, "per_page": 20, "total_pages": 4 }
}
```

---

## Default Programs

`GET /programs` returns every program with its days and prescribed exercises in
one response, localized with `Accept-Language`. The seed programs mirror the
templates the iOS app ships (`WorkoutTemplateProvider`) — the same splits, day
titles, exercise picks and prescriptions — so a copied program runs exactly like
the template it came from. The app copies them into its `custom_plan` tables on
first sync so a workout can start without building a plan by hand.

Programs are curated like exercises: `POST /programs` creates one, `PATCH
/programs/{id}` updates it and `DELETE /programs/{id}` removes it, all behind
`exercise-admin`. Day and exercise order are the array order in the request — the
API stores them as `day_index` and `exercise_order`. A `PATCH` that sends `days`
replaces the whole schedule; omitting `days` leaves it untouched.

| Id | Program | Days |
|---|---|---|
| 1 | Upper / Lower 4× | 4 |
| 2 | Full Body 3× | 3 |
| 3 | Legs / Push / Pull / Lower / Upper 5× | 5 |

```json
{
  "id": 2,
  "name": "Full Body 3×",
  "description": "Three alternating full-body sessions ...",
  "days": [
    {
      "day_index": 1,
      "title": "Full Body A",
      "description": "Balanced whole-body stimulus with primary machine & cable builders.",
      "exercises": [
        {
          "exercise_id": 3,
          "name": "Machine Chest Press",
          "muscle": "chest",
          "form_cue": "Set the handles at mid-chest height ...",
          "target_sets": 3,
          "target_reps_min": 8,
          "target_reps_max": 12,
          "default_rir": 1,
          "exercise_order": 1
        }
      ]
    }
  ]
}
```

---

## Searching & Filtering

Endpoint: `GET /exercises`

| Parameter | Description |
|---|---|
| `search` | Free-text search over localized names and aliases (prefix matched, accent and case insensitive) |
| `muscle` | `chest`, `back`, `shoulders`, `biceps`, `triceps`, `quads`, `hamstrings`, `glutes`, `calves`, `abs` |
| `equipment` | `barbell`, `smith-machine`, `dumbbell`, `kettlebell`, `machine`, `cable`, `band`, `bodyweight` |
| `mechanic` | `compound` or `isolation` |
| `can_unilateral` | `true` keeps only movements that can be done one side at a time |
| `joint_tier` | Exact tier (`1`, `2`, `3`) |
| `max_joint_tier` | Every tier at or below the value, e.g. `1` for machine/cable only |
| `page` / `limit` | 1-based page number and page size (default `20`, max `100`) |
| `sort` | `id`, `name`, `muscle`, `equipment` or `joint_tier` |
| `order` | `asc` (default) or `desc` |

```bash
# Joint-friendly cable work for the shoulders
curl "http://localhost:8084/exercises?muscle=shoulders&equipment=cable&max_joint_tier=1"

# Search that also matches aliases
curl "http://localhost:8084/exercises?search=rdl"

# Movements that can be done one side at a time
curl "http://localhost:8084/exercises?can_unilateral=true"
```

An unsupported `equipment` or `muscle` value, or an out-of-range tier, answers
`400` rather than an empty page.

`GET /exercises/export` returns every detail in one request. The iOS app uses
it to seed its local `exercise_library` mirror, so a workout stays readable and
loggable without a connection after a single sync.

---

## Creating & Updating Exercises

`POST /exercises` requires the `exercise-admin` forward-auth group:

```bash
curl -X POST http://localhost:8084/exercises \
  -H 'Content-Type: application/json' \
  -H 'Remote-Groups: exercise-admin' \
  -d '{
    "muscle": "chest",
    "name": "Landmine Chest Press",
    "aliases": ["Landmine Press"],
    "equipment": "barbell",
    "mechanic": "compound",
    "can_unilateral": true,
    "joint_tier": 2,
    "form_cue": "Press at a 45-degree angle with the ribs down.",
    "secondary_muscles": ["shoulders", "triceps"],
    "alternatives": [3]
  }'
```

`PATCH /exercises/{id}` is a partial update: omitted fields keep their value,
an empty `form_cue` clears the cue, and `aliases`, `secondary_muscles` and
`alternatives` replace their set.

Every translatable field (`name`, a program's `name` and `description`, a day's
`title` and `description`) accepts a plain string, a keyed translation, or a
list of keyed translations:

```json
"name": "Landmine Chest Press"
"name": { "i18n_key": "pt", "translation": "Supino Landmine" }
"name": [
  { "i18n_key": "pt", "translation": "Supino Landmine" },
  { "i18n_key": "es", "translation": "Press Landmine" }
]
```

A plain string is written only in the request's own language
(`Accept-Language`); keyed values target `i18n_key` and are how scripts fill
the other locales without changing their request language. A list writes every
listed locale in one request. Unknown or repeated keys and an empty list are
rejected with `400`.

Add `?translations=all` to `GET /exercises` or `GET /programs` to embed every
stored translation in the listed items, so a sync script can translate only what
is missing instead of overwriting finished work:

```json
{
  "data": [
    {
      "id": 1,
      "name": "Landmine Chest Press",
      "translations": {
        "name": { "en": "Landmine Chest Press", "pt": "Supino Landmine" }
      }
    }
  ]
}
```

`GET /programs?translations=all` adds `translations` with `name` and
`description` to each program, and `translations` with `title` and
`description` to each day. A locale that is absent has not been translated yet.

`DELETE /exercises/{id}` answers `204` and removes the names, aliases, secondary
muscle links and alternative links with the row.

### Authorization

Reads are public; create, update and delete are guarded by forward auth. The
reverse proxy authenticates the user and forwards the result as `Remote-Groups`;
the API requires `exercise-admin` and answers `403` otherwise. The proxy must
overwrite `Remote-*` headers on every request.

Errors use the shared envelope `{"error": "...", "code": "..."}` with `400` for
invalid payloads, `403` for a missing admin group and `404` for unknown records.

---

## Data Model

```
exercises                   movement row: muscle, equipment, mechanic,
                            can_unilateral, joint_tier, form_cue, data_quality
  exercise_locales          localized names
  exercise_aliases          searchable synonyms
  exercise_secondary_muscles  secondary muscles (vocabulary values)
  exercise_alternatives       self-referencing joint-friendly swaps
programs                    ready-made programs
  program_locales           localized name and description
  program_days              ordered days
    program_day_locales     localized day title and description
    program_exercises       prescribed exercise ids, sets and rep ranges
```

`data/seed.json` is the curated catalogue and the default programs. It is
generated from `scripts/generate_seed.py`, which validates that every muscle,
equipment value, alternative id, program exercise and translation resolves:

```bash
python3 scripts/generate_seed.py
```

The database is seeded only when `exercises` is empty, so edits made through
the API survive restarts. A database created by the first slug-based release is
dropped and rebuilt on start, because that schema cannot be migrated in place.

---

## Running and Testing

```bash
cargo build --release
cargo run                 # http://0.0.0.0:8084, sqlite://exercise.db
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

Environment variables:

| Variable | Default | Purpose |
|---|---|---|
| `PORT` | `8084` | Listening port |
| `DATABASE_URL` | `sqlite://exercise.db?mode=rwc` | SQLite location |
| `RUST_LOG` | `warn,exercise_db=debug,tower_http=debug` | Log filter |

`cargo run -- --openapi` prints the schema and exits; the app's
`exercise-api` Swift package is generated from that output.

---

## Docker & Deployment

```bash
docker compose up -d --build
```

The server is available on `http://localhost:8084` and keeps its catalogue in
the `exercise-db-data` volume. The schema and seed are created on first start.

### Off-site backups with Litestream

```bash
docker compose --profile backup up -d
docker compose stop api
docker compose --profile backup run --rm --no-deps litestream restore filebase
docker compose start api
```

Credentials and an example `.env` layout are in [`.env.example`](.env.example).

### GitHub Actions Workflows

- `.github/workflows/docker.yml`: multi-platform image (`linux/amd64`,
  `linux/arm64`, `linux/arm/v7`) pushed to GHCR, plus the `openapi.json`
  release.
- `.github/workflows/ci.yml`: `cargo check`, `cargo test`, `cargo clippy`.
