pub mod exercise;
pub mod program;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

pub use db_common::i18n::{KeyedTranslation, LocalizedText};

/// Field name -> locale key -> text, used when a response embeds every stored
/// translation.
pub type Translations = BTreeMap<String, BTreeMap<String, String>>;

/// `?translations=all` on list endpoints embeds every stored translation.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum TranslationMode {
    All,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PaginationMeta {
    pub total: i64,
    pub page: i64,
    pub per_page: i64,
    pub total_pages: i64,
}

impl PaginationMeta {
    pub fn new(total: i64, page: i64, per_page: i64) -> Self {
        let per_page = per_page.max(1);
        let total_pages = (total + per_page - 1) / per_page;
        Self {
            total,
            page,
            per_page,
            total_pages,
        }
    }
}
