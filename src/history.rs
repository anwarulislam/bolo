//! Local transcript history shared with earlier Bolo releases.
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, DirBuilder, File},
    io::{self, BufReader},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tempfile::NamedTempFile;
use uuid::Uuid;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: Uuid,
    pub text: String,
    /// Swift's default Codable timestamp uses seconds since January 1, 2001 UTC.
    pub created_at: f64,
    pub delivery: Delivery,
}

impl HistoryEntry {
    pub fn new(text: String, delivery: Delivery) -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        Self {
            id: Uuid::new_v4(),
            text,
            created_at: now - 978_307_200.0,
            delivery,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Delivery {
    Pasted {
        #[serde(rename = "appName", skip_serializing_if = "Option::is_none")]
        app_name: Option<String>,
    },
    // Codable represents payload-free enum cases with an empty object.
    Copied {},
    ClipboardPreserved {},
}

#[derive(Deserialize, Serialize)]
struct Document {
    version: u32,
    entries: Vec<HistoryEntry>,
}

/// A single owner serializes changes. After a save error, `save` retries the current entries.
pub struct History {
    path: PathBuf,
    document: Document,
}

impl History {
    pub fn open(application_support: &Path) -> io::Result<Self> {
        let directory = application_support.join("Bolo");
        let path = directory.join("history.json");
        let legacy = application_support.join("GPT Voice/history.json");
        if !path.try_exists()? && legacy.try_exists()? {
            create_directory(&directory)?;
            fs::rename(legacy, &path)?;
        }
        let mut document: Document = match File::open(&path) {
            Ok(file) => serde_json::from_reader(BufReader::new(file))?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Document {
                version: 1,
                entries: Vec::new(),
            },
            Err(error) => return Err(error),
        };
        if document.version != 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Unsupported history version",
            ));
        }
        document
            .entries
            .sort_by(|a, b| b.created_at.total_cmp(&a.created_at));
        Ok(Self { path, document })
    }

    pub fn entries(&self) -> &[HistoryEntry] {
        &self.document.entries
    }

    pub fn append(&mut self, entry: HistoryEntry) -> io::Result<()> {
        if !self.entries().iter().any(|other| other.id == entry.id) {
            let index = self
                .entries()
                .partition_point(|other| other.created_at >= entry.created_at);
            self.document.entries.insert(index, entry);
        }
        self.save()
    }

    pub fn remove(&mut self, id: Uuid) -> io::Result<()> {
        self.document.entries.retain(|entry| entry.id != id);
        self.save()
    }

    pub fn clear(&mut self) -> io::Result<()> {
        self.document.entries.clear();
        self.save()
    }

    pub fn save(&self) -> io::Result<()> {
        let directory = self.path.parent().expect("history path has a parent");
        create_directory(directory)?;
        let mut temp = NamedTempFile::new_in(directory)?;
        serde_json::to_writer(&mut temp, &self.document)?;
        temp.as_file().sync_all()?;
        temp.persist(&self.path)?;
        Ok(())
    }
}

fn create_directory(directory: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(directory)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn migrates_swift_history_and_round_trips_all_delivery_types() {
        let support = tempfile::tempdir().unwrap();
        let legacy = support.path().join("GPT Voice");
        fs::create_dir(&legacy).unwrap();
        fs::write(legacy.join("history.json"), r#"{"version":1,"entries":[{"id":"3BE6AE9F-1662-4B51-9A1B-B579CD5DF578","text":" আগে\nthen ","createdAt":800000000.25,"delivery":{"pasted":{"appName":"Editor"}}}]}"#).unwrap();
        let mut history = History::open(support.path()).unwrap();
        assert!(!legacy.join("history.json").exists());
        assert_eq!(history.entries()[0].text, " আগে\nthen ");
        for delivery in [
            Delivery::Copied {},
            Delivery::ClipboardPreserved {},
            Delivery::Pasted { app_name: None },
        ] {
            let entry = HistoryEntry::new("new".into(), delivery);
            history.append(entry.clone()).unwrap();
            history.append(entry).unwrap();
        }
        assert_eq!(history.entries().len(), 4);
        assert_eq!(
            history.entries(),
            History::open(support.path()).unwrap().entries()
        );
        #[cfg(unix)]
        assert_eq!(
            fs::metadata(&history.path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        history.remove(history.entries()[0].id).unwrap();
        assert_eq!(history.entries().len(), 3);
        history.clear().unwrap();
        assert!(History::open(support.path()).unwrap().entries().is_empty());
    }

    #[test]
    fn preserves_unreadable_or_newer_history() {
        let support = tempfile::tempdir().unwrap();
        let dir = support.path().join("Bolo");
        fs::create_dir(&dir).unwrap();
        let path = dir.join("history.json");
        for contents in [r#"{"version":2,"entries":[]}"#, "broken"] {
            fs::write(&path, contents).unwrap();
            assert!(History::open(support.path()).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), contents);
        }
    }

    #[test]
    fn failed_write_can_be_retried() {
        let support = tempfile::tempdir().unwrap();
        let mut history = History::open(support.path()).unwrap();
        let parent = support.path().join("Bolo");
        fs::write(&parent, "").unwrap();
        let entry = HistoryEntry::new("recover this".into(), Delivery::Copied {});
        assert!(history.append(entry.clone()).is_err());
        fs::remove_file(parent).unwrap();
        history.save().unwrap();
        assert_eq!(History::open(support.path()).unwrap().entries(), &[entry]);
    }
}
