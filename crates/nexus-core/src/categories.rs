use crate::models::Category;

/// Varsayılan kategoriler: (id, ad, klasör, ikon, uzantılar)
const DEFAULTS: &[(&str, &str, &str, &str, &[&str])] = &[
    ("video", "Video", "Videolar", "film", &["mp4", "mkv", "avi", "mov", "wmv", "flv", "webm", "m4v", "mpg", "mpeg", "3gp", "ts", "m2ts"]),
    ("music", "Müzik", "Müzikler", "music", &["mp3", "wav", "flac", "aac", "ogg", "m4a", "wma", "opus", "aiff"]),
    ("image", "Resim", "Resimler", "image", &["jpg", "jpeg", "png", "gif", "bmp", "webp", "svg", "tif", "tiff", "ico", "heic", "avif"]),
    ("pdf", "PDF", "Belgeler", "file-text", &["pdf"]),
    ("document", "Belge", "Belgeler", "file", &["doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "txt", "rtf", "csv", "epub"]),
    ("archive", "Sıkıştırılmış", "Arşivler", "archive", &["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "tgz", "zst", "cab"]),
    ("program", "Program", "Programlar", "package", &["exe", "msi", "msix", "appx", "apk", "dmg", "pkg", "deb", "rpm", "appimage", "bat"]),
    ("game", "Oyun", "Oyunlar", "gamepad", &["iso", "bin", "cue", "nsp", "xci"]),
    ("other", "Diğer", "Diğer", "folder", &[]),
];

pub fn default_categories() -> Vec<Category> {
    DEFAULTS
        .iter()
        .enumerate()
        .map(|(i, (id, name, folder, icon, exts))| Category {
            id: (*id).into(),
            name: (*name).into(),
            folder: (*folder).into(),
            icon: (*icon).into(),
            extensions: exts.iter().map(|e| e.to_string()).collect(),
            sort_order: i as i32,
            builtin: true,
        })
        .collect()
}

/// Dosya adının uzantısı (küçük harf, noktasız).
pub fn extension_of(file_name: &str) -> Option<String> {
    let name = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() || ext.is_empty() || ext.len() > 10 {
        return None;
    }
    Some(ext.to_ascii_lowercase())
}

/// Dosya adına göre kategori kimliği. Eşleşme yoksa "other".
pub fn classify(file_name: &str, categories: &[Category]) -> String {
    let Some(ext) = extension_of(file_name) else {
        return "other".into();
    };
    let mut sorted: Vec<&Category> = categories.iter().collect();
    sorted.sort_by_key(|c| c.sort_order);
    sorted
        .into_iter()
        .find(|c| c.extensions.iter().any(|e| e == &ext))
        .map(|c| c.id.clone())
        .unwrap_or_else(|| "other".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_by_extension() {
        let cats = default_categories();
        assert_eq!(classify("film.MP4", &cats), "video");
        assert_eq!(classify("şarkı.mp3", &cats), "music");
        assert_eq!(classify("rapor.pdf", &cats), "pdf");
        assert_eq!(classify("arsiv.tar.gz", &cats), "archive");
        assert_eq!(classify("kurulum.exe", &cats), "program");
        assert_eq!(classify("README", &cats), "other");
        assert_eq!(classify(".hidden", &cats), "other");
    }
}
