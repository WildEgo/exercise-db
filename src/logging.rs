//! Process-wide logging setup.

pub fn init() {
    db_common::logging::init("exercise_db");
}
