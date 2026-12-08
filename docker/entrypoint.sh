#!/bin/sh
# Entrypoint for the exercise-db container.
#
# The application creates its schema and seeds the curated catalogue from the
# embedded seed.json on first launch, when the database has no rows.
set -eu

DB_PATH="${DB_PATH:-/data/exercise.db}"

# Ensure data directory exists
mkdir -p "$(dirname "$DB_PATH")"

exec "$@"
