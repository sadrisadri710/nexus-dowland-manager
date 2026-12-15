//! Güncelleme denetimini gerçek GitHub API'sine karşı çalıştırır: cargo run --example update_check
#[tokio::main]
async fn main() {
    let c = reqwest::Client::new();
    match nexus_core::update::check(&c, true).await {
        Ok(i) => println!("{}", serde_json::to_string_pretty(&i).unwrap()),
        Err(e) => eprintln!("hata: {}", e.user_message()),
    }
}
