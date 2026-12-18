#!/bin/sh
# Entrypoint for exercise-db container.
#
# The application automatically runs schema migrations and seeds data from the
# embedded seed catalog on first launch if the database is empty.
set -eu

exec "$@"
