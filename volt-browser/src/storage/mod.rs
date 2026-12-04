mod caches;
mod snapshot;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::page_script::CommandName;
use crate::{Error, Page};
pub use caches::Caches;
pub use snapshot::Snapshot;

/// One of the two key-value stores a page's site has in the browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Area {
    /// `localStorage`, which outlives the page.
    #[serde(rename = "localStorage")]
    Local,
    /// `sessionStorage`, which ends with the page.
    #[serde(rename = "sessionStorage")]
    Session,
}

/// The entry of a store that a command is about.
#[derive(Serialize)]
struct StorageEntry<'a> {
    /// The store.
    area: Area,
    /// The key.
    key: &'a str,
    /// The value to store, for the command that writes.
    value: Option<&'a str>,
}

/// A key-value store of the page's current site. A page on `about:blank` has none, and its
/// commands fail with [`Error::Script`].
#[derive(Clone, Debug)]
pub struct Storage {
    /// The page whose site the store belongs to.
    page: Page,
    /// Whether it is the local or the session storage.
    area: Area,
}

impl Storage {
    /// The value stored under `key`.
    pub async fn get(&self, key: &str) -> Result<Option<String>, Error> {
        let entry = self.entry(key, None);
        self.page.run_once(CommandName::StorageGet, &entry).await
    }

    /// Stores `value` under `key`.
    pub async fn set(&self, key: &str, value: &str) -> Result<(), Error> {
        let entry = self.entry(key, Some(value));
        self.page.run_once(CommandName::StorageSet, &entry).await
    }

    /// Removes what is stored under `key`.
    pub async fn remove(&self, key: &str) -> Result<(), Error> {
        let entry = self.entry(key, None);
        self.page.run_once(CommandName::StorageRemove, &entry).await
    }

    /// Removes everything in the store.
    pub async fn clear(&self) -> Result<(), Error> {
        let name = CommandName::StorageClear;
        self.page.run_once(name, &self.area).await
    }

    /// Every key with its value, in the store's own order.
    pub async fn entries(&self) -> Result<Vec<(String, String)>, Error> {
        let name = CommandName::StorageEntries;
        self.page.run_once(name, &self.area).await
    }

    /// The value stored under `key`, read as the JSON many sites keep there.
    pub async fn get_json<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>, Error> {
        match self.get(key).await? {
            Some(text) => Ok(Some(serde_json::from_str(&text)?)),
            None => Ok(None),
        }
    }

    /// Stores `value` under `key` as JSON.
    pub async fn set_json<T: Serialize + ?Sized>(&self, key: &str, value: &T) -> Result<(), Error> {
        self.set(key, &serde_json::to_string(value)?).await
    }

    /// Returns the entry under `key` of this store, with the `value` to store there.
    fn entry<'a>(&self, key: &'a str, value: Option<&'a str>) -> StorageEntry<'a> {
        StorageEntry {
            area: self.area,
            key,
            value,
        }
    }
}

impl Page {
    /// The `area` store of the page's current site.
    #[must_use]
    pub fn storage(&self, area: Area) -> Storage {
        Storage {
            page: self.clone(),
            area,
        }
    }

    /// The caches the page's current site keeps through the browser's Cache Storage.
    #[must_use]
    pub fn caches(&self) -> Caches {
        Caches::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};
    use serde_json::json;

    use super::Area;
    use crate::Error;
    use crate::test_engine::{ScriptAnswer, TestEngine};

    /// What a site might keep as JSON under one key.
    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Login {
        /// Who is signed in.
        user: String,
        /// How many times.
        visits: u32,
    }

    #[tokio::test]
    async fn each_command_names_its_store_key_and_value() {
        let engine = TestEngine::with_answers([
            ScriptAnswer::done_with("dark"),
            ScriptAnswer::done(),
            ScriptAnswer::done(),
            ScriptAnswer::done(),
            ScriptAnswer::done_with(&[["theme", "dark"], ["lang", "en"]]),
        ]);
        let page = engine.new_page();
        let local = page.storage(Area::Local);
        let session = page.storage(Area::Session);

        assert_eq!(local.get("theme").await.unwrap().as_deref(), Some("dark"));
        session.set("step", "2").await.unwrap();
        local.remove("theme").await.unwrap();
        session.clear().await.unwrap();
        assert_eq!(
            local.entries().await.unwrap(),
            [
                ("theme".to_owned(), "dark".to_owned()),
                ("lang".to_owned(), "en".to_owned())
            ]
        );

        assert_eq!(
            engine.received_command_names(),
            [
                "storage_get",
                "storage_set",
                "storage_remove",
                "storage_clear",
                "storage_entries"
            ]
        );
        let commands = engine.received_commands();
        assert_eq!(
            commands[0]["arg"],
            json!({"area": "localStorage", "key": "theme", "value": null})
        );
        assert_eq!(
            commands[1]["arg"],
            json!({"area": "sessionStorage", "key": "step", "value": "2"})
        );
    }

    #[tokio::test]
    async fn a_missing_key_is_none() {
        let engine = TestEngine::with_answers([ScriptAnswer::done_with(&())]);
        assert_eq!(
            engine
                .new_page()
                .storage(Area::Local)
                .get("absent")
                .await
                .unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn json_values_are_read_and_written_as_their_type() {
        let engine = TestEngine::with_answers([
            ScriptAnswer::done_with("{\"user\":\"ada\",\"visits\":3}"),
            ScriptAnswer::done(),
            ScriptAnswer::done_with("not json"),
            ScriptAnswer::done_with(&()),
        ]);
        let store = engine.new_page().storage(Area::Local);
        let login = Login {
            user: "ada".to_owned(),
            visits: 3,
        };
        assert_eq!(
            store.get_json::<Login>("login").await.unwrap(),
            Some(Login {
                user: "ada".to_owned(),
                visits: 3
            })
        );
        store.set_json("login", &login).await.unwrap();
        assert_eq!(
            engine.received_commands()[1]["arg"]["value"],
            "{\"user\":\"ada\",\"visits\":3}"
        );
        assert!(matches!(
            store.get_json::<Login>("login").await,
            Err(Error::Json(_))
        ));
        assert_eq!(store.get_json::<Login>("absent").await.unwrap(), None);
    }
}
