use serde::{Deserialize, Serialize};

/// Ürün kimliği. Ad değişikliği için yalnızca `config/brand.json` düzenlenir.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Brand {
    pub product_name: String,
    pub short_name: String,
    pub identifier: String,
    pub native_host_name: String,
    /// Native host'a bağlanmasına izin verilen uzantı kimlikleri (geliştirici + Web Mağazası).
    #[serde(default)]
    pub extension_ids: Vec<String>,
    /// Güncellemelerin denetlendiği GitHub deposu ("sahip/depo"). Boşsa denetim kapalı.
    #[serde(default)]
    pub update_repo: String,
}

const BRAND_JSON: &str = include_str!("../../../config/brand.json");

pub fn brand() -> Brand {
    serde_json::from_str(BRAND_JSON).expect("config/brand.json geçerli olmalı")
}
