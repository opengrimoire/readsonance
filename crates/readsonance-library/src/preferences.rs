use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::LibraryError;
use crate::store::Library;

impl Library {
    /// Reads a choice about this device. A value that an older version wrote in another form counts
    /// as missing.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn preference<T: DeserializeOwned>(
        &self,
        name: &str,
    ) -> Result<Option<T>, LibraryError> {
        let text: Option<String> =
            sqlx::query_scalar("SELECT value FROM preferences WHERE name = ?")
                .bind(name)
                .fetch_optional(&self.pool)
                .await?;
        Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
    }

    /// Stores a choice about this device.
    ///
    /// # Errors
    ///
    /// The database fails.
    pub async fn set_preference(
        &self,
        name: &str,
        value: &impl Serialize,
    ) -> Result<(), LibraryError> {
        sqlx::query("INSERT OR REPLACE INTO preferences (name, value) VALUES (?, ?)")
            .bind(name)
            .bind(serde_json::to_string(value)?)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
