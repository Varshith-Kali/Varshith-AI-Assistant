pub mod chats;
pub mod secrets;
pub mod settings;

use serde::Serialize;
use std::{io::Write, path::Path};

pub(crate) fn save_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let parent = path.parent().ok_or("Missing configuration directory")?;
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let mut staged = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(staged.as_file_mut(), value)?;
        staged.flush()?;
        staged.as_file().sync_all()?;
        staged.persist(path)?;
        Ok(())
    })();
    result.map_err(|error| format!("Failed saving {}: {error}", path.display()))
}
