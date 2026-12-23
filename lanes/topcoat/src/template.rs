//! The prompt template, and the readers that get its elements.
//! Same shape as `engine-rs`: one trait, one implementation per place a template can be kept.

use std::path::PathBuf;

/// The elements a prompt is put together from. Where they were read from does not matter here.
#[derive(Clone, Debug, PartialEq)]
pub struct PromptTemplate {
    pub name: String,
    pub description: String,
    pub instructions: String,
}

/// Reads prompt templates. Send + Sync: one reader is shared by every request and every engine.
pub trait PromptReader: Send + Sync {
    /// The template called `name`.
    fn read(&self, name: &str) -> Result<PromptTemplate, String>;
    /// Every template's name, sorted.
    fn names(&self) -> Result<Vec<String>, String>;
}

/// Reads `{folder}/{name}.md`: the words above the first `## ` are the description,
/// everything under `## instructions` is the instructions.
pub struct MarkdownReader {
    pub folder: PathBuf,
}

impl PromptReader for MarkdownReader {
    fn read(&self, name: &str) -> Result<PromptTemplate, String> {
        // The name comes from a URL: never let it leave the folder.
        if name.is_empty() || name.contains(['/', '\\', '.']) {
            return Err(format!("{name:?} is not an engine name"));
        }
        let path = self.folder.join(format!("{name}.md"));
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let description = text.split("\n## ").next().unwrap_or("").trim().to_string();
        let instructions = text
            .split_once("## instructions")
            .map(|(_, under)| under.trim().to_string())
            .ok_or(format!("{}: there is no `## instructions`", path.display()))?;
        Ok(PromptTemplate { name: name.to_string(), description, instructions })
    }

    fn names(&self) -> Result<Vec<String>, String> {
        let entries = std::fs::read_dir(&self.folder).map_err(|e| format!("{}: {e}", self.folder.display()))?;
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".md").map(str::to_string))
            .collect();
        names.sort();
        Ok(names)
    }
}

/// Reads the rows of the table `engines(name, description, instructions)`.
pub struct SqliteReader {
    pub file: PathBuf,
}

impl SqliteReader {
    fn open(&self) -> Result<rusqlite::Connection, String> {
        rusqlite::Connection::open(&self.file).map_err(|e| format!("{}: {e}", self.file.display()))
    }
}

impl PromptReader for SqliteReader {
    fn read(&self, name: &str) -> Result<PromptTemplate, String> {
        self.open()?
            .query_row("SELECT description, instructions FROM engines WHERE name = ?1", [name], |row| {
                Ok(PromptTemplate { name: name.to_string(), description: row.get(0)?, instructions: row.get(1)? })
            })
            .map_err(|e| format!("{}: engine {name:?}: {e}", self.file.display()))
    }

    fn names(&self) -> Result<Vec<String>, String> {
        let db = self.open()?;
        let mut query = db.prepare("SELECT name FROM engines ORDER BY name").map_err(|e| e.to_string())?;
        let rows = query.query_map([], |row| row.get(0)).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<String>, _>>().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_reads_description_and_instructions() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("chat.md"), "Talks.\n\n## instructions\nBe brief.\n").unwrap();
        let reader = MarkdownReader { folder: folder.path().into() };
        let t = reader.read("chat").unwrap();
        assert_eq!((t.description.as_str(), t.instructions.as_str()), ("Talks.", "Be brief."));
        assert_eq!(reader.names().unwrap(), vec!["chat"]);
        assert!(reader.read("../chat").is_err());
    }

    #[test]
    fn sqlite_reads_the_same_template() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("engines.db");
        let db = rusqlite::Connection::open(&file).unwrap();
        db.execute_batch(
            "CREATE TABLE engines (name TEXT PRIMARY KEY, description TEXT, instructions TEXT);
             INSERT INTO engines VALUES ('chat', 'Talks.', 'Be brief.');",
        )
        .unwrap();
        let reader = SqliteReader { file };
        assert_eq!(reader.read("chat").unwrap().instructions, "Be brief.");
        assert_eq!(reader.names().unwrap(), vec!["chat"]);
    }
}
