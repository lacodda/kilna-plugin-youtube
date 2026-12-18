//! What this machine sent from a space, kept beside its sign-in.
//!
//! kilna keeps what a run answers on the release. A run cut short - the
//! window closed, Stop pressed, the machine asleep - answers nothing, and
//! what it sent would be sent again. So the plugin writes down each upload
//! as it goes: the session YouTube opened for the file, so the next run
//! takes the upload up where it broke off, and the video once it is there,
//! so the next run links it instead of sending it twice.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::release::CoverMark;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The resumable upload's address, while the file is on its way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The file it is taking, as it stood: another file starts anew.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<CoverMark>,
    /// The video, once it is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<String>,
}

#[derive(Debug)]
pub struct Journal {
    path: PathBuf,
    entries: BTreeMap<String, Entry>,
}

impl Journal {
    pub fn open(space: &Path) -> Self {
        let path = space.join("uploads.json");
        let entries = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self { path, entries }
    }

    pub fn video(&self, release: &str) -> Option<String> {
        self.entries
            .get(release)
            .and_then(|entry| entry.video.clone())
    }

    /// The upload left open for this very file.
    pub fn session(&self, release: &str, file: &CoverMark) -> Option<String> {
        self.entries
            .get(release)
            .filter(|entry| entry.video.is_none() && entry.file.as_ref() == Some(file))
            .and_then(|entry| entry.session.clone())
    }

    pub fn started(&mut self, release: &str, file: CoverMark, session: &str) {
        self.entries.insert(
            release.to_owned(),
            Entry {
                session: Some(session.to_owned()),
                file: Some(file),
                video: None,
            },
        );
        self.keep();
    }

    pub fn sent(&mut self, release: &str, video: &str) {
        self.entries.insert(
            release.to_owned(),
            Entry {
                video: Some(video.to_owned()),
                ..Entry::default()
            },
        );
        self.keep();
    }

    pub fn forget(&mut self, release: &str) {
        if self.entries.remove(release).is_some() {
            self.keep();
        }
    }

    fn keep(&self) {
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(&self.entries) {
            let landing = self.path.with_extension("json.part");
            if std::fs::write(&landing, text).is_ok() {
                let _ = std::fs::rename(&landing, &self.path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(size: u64) -> CoverMark {
        CoverMark {
            file: "video.mp4".into(),
            size,
            modified: 1,
        }
    }

    #[test]
    fn an_upload_cut_short_is_taken_up_for_the_same_file_alone() {
        let dir = tempfile::tempdir().unwrap();
        let mut journal = Journal::open(dir.path());
        journal.started("rel", mark(10), "https://upload/session");

        let again = Journal::open(dir.path());
        assert_eq!(
            again.session("rel", &mark(10)).as_deref(),
            Some("https://upload/session")
        );
        assert_eq!(again.session("rel", &mark(11)), None);
        assert_eq!(again.video("rel"), None);
    }

    #[test]
    fn a_video_sent_is_remembered_until_it_is_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let mut journal = Journal::open(dir.path());
        journal.started("rel", mark(10), "s");
        journal.sent("rel", "abcdefghijk");
        assert_eq!(
            Journal::open(dir.path()).video("rel").as_deref(),
            Some("abcdefghijk")
        );
        assert_eq!(Journal::open(dir.path()).session("rel", &mark(10)), None);
        journal.forget("rel");
        assert_eq!(Journal::open(dir.path()).video("rel"), None);
    }
}
