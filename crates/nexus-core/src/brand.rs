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
    /// Chrome Web Mağazası'ndaki eklentinin kimliği. Doluysa kurulum eklentiyi Chrome, Edge
    /// ve Brave'e "harici eklenti" olarak tanıtır (tarayıcı bir kez onay sorar).
    #[serde(default)]
    pub store_extension_id: String,
    /// Microsoft Edge Eklentileri mağazasındaki kimlik (IDM gibi Edge için ayrı yayın).
    /// Doluysa Edge'e bu tanıtılır; boşsa Edge de Chrome Web Mağazası sürümünü kurar.
    #[serde(default)]
    pub edge_store_extension_id: String,
    /// Güncellemelerin denetlendiği GitHub deposu ("sahip/depo"). Boşsa denetim kapalı.
    #[serde(default)]
    pub update_repo: String,
    /// "Sorun Bildir" iletilerinin gönderildiği aracı sunucu (https). Bot anahtarı orada durur,
    /// uygulamada değil. Boşsa düğme iletiyi kopyalamayı önerir.
    #[serde(default)]
    pub report_endpoint: String,
}

const BRAND_JSON: &str = include_str!("../../../config/brand.json");

pub fn brand() -> Brand {
    serde_json::from_str(BRAND_JSON).expect("config/brand.json geçerli olmalı")
}

impl Brand {
    /// Native host'a bağlanabilecek tüm uzantı kimlikleri (mağaza kimliği dahil).
    pub fn allowed_extension_ids(&self) -> Vec<String> {
        let mut v = self.extension_ids.clone();
        for s in [self.store_extension_id.trim(), self.edge_store_extension_id.trim()] {
            if !s.is_empty() && !v.iter().any(|x| x == s) {
                v.push(s.to_string());
            }
        }
        v
    }
}
