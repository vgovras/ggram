use oo7::{Keyring, Secret};

const APPLICATION: &str = "dev.ggram.Ggram";

fn attributes(database: &str) -> [(&'static str, &str); 2] {
    [("application", APPLICATION), ("database", database)]
}

pub async fn database_key(database: &str) -> Result<Option<String>, oo7::Error> {
    let items = Keyring::new()
        .await?
        .search_items(&attributes(database))
        .await?;
    let Some(item) = items.first() else {
        return Ok(None);
    };
    let secret = item.secret().await?;
    Ok(secret.as_str().map(str::to_owned))
}

pub async fn store_database_key(database: &str, key: &str) -> Result<(), oo7::Error> {
    Keyring::new()
        .await?
        .create_item(
            "ggram database key",
            &attributes(database),
            Secret::text(key),
            true,
        )
        .await
}

pub async fn delete_database_key(database: &str) {
    if let Ok(keyring) = Keyring::new().await {
        let _ = keyring.delete(&attributes(database)).await;
    }
}
