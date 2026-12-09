use anyhow::Result;

#[tokio::main]
async fn main() -> Result<()> {
    exercise_db::app::run().await
}
