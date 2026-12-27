use rusqlite::Connection;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{OnceLock, RwLock},
};
#[derive(Debug)]
pub struct Paper {
    pub uid: String,
    pub title: String,
    pub title_key: String,
    pub keywords: Vec<String>,
    pub summary: String,
    pub added: String,
    pub topics: Vec<String>,
    pub date: String,
    pub pages: i32,
    pub star: bool,
    pub status: String,
    pub folder: PathBuf,
    pub file: String,
    pub note_file: String,
    pub terms: String,
    pub base_len: usize,
}
static CUSTOM_ROOT: OnceLock<RwLock<Option<PathBuf>>> = OnceLock::new();

fn custom_root_config_path() -> PathBuf {
    base().join("PaperShelf-Resources/native/library-path.txt")
}

fn custom_root_lock() -> &'static RwLock<Option<PathBuf>> {
    CUSTOM_ROOT.get_or_init(|| {
        let saved = fs::read_to_string(custom_root_config_path())
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        RwLock::new(saved)
    })
}

pub fn base() -> PathBuf {
    std::env::var_os("PAPERSHELF_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let exe = std::env::current_exe().expect("cannot locate executable");
            exe.ancestors()
                .skip(1)
                .find(|dir| dir.join("PaperShelf/papers.db").is_file())
                .unwrap_or_else(|| exe.parent().unwrap())
                .into()
        })
}

pub fn custom_root() -> Option<PathBuf> {
    if std::env::var_os("PAPERSHELF_HOME").is_some() {
        return None;
    }
    custom_root_lock().read().ok().and_then(|g| g.clone())
}

pub fn resolve_picked_root(picked: PathBuf) -> PathBuf {
    if !picked.join("papers.db").is_file() && picked.join("PaperShelf/papers.db").is_file() {
        picked.join("PaperShelf")
    } else {
        picked
    }
}

pub fn set_custom_root(path: Option<PathBuf>) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let normalized = path.map(resolve_picked_root);
    let cfg = custom_root_config_path();
    if let Some(ref dir) = normalized {
        if let Some(parent) = cfg.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&cfg, dir.to_string_lossy().as_bytes())?;
    } else if cfg.is_file() {
        let _ = fs::remove_file(&cfg);
    }
    if let Ok(mut g) = custom_root_lock().write() {
        *g = normalized;
    }
    let active = root();
    ensure_initialized(&active)?;
    Ok(active)
}

pub fn ensure_initialized(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let db = dir.join("papers.db");
    if db.is_file() {
        return Ok(());
    }
    for sub in ["论文", "概念与专题", "译文", "模板", ".trash"] {
        fs::create_dir_all(dir.join(sub))?;
    }
    let conn = Connection::open(&db)?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS papers (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            archive_name TEXT NOT NULL DEFAULT '',
            topics TEXT NOT NULL DEFAULT '[]',
            keywords TEXT NOT NULL DEFAULT '[]',
            status TEXT NOT NULL DEFAULT 'unread',
            starred INTEGER NOT NULL DEFAULT 0,
            summary TEXT NOT NULL DEFAULT '',
            added_at TEXT NOT NULL DEFAULT '',
            updated_at TEXT NOT NULL DEFAULT '',
            folder TEXT NOT NULL DEFAULT '',
            pdf_file TEXT NOT NULL DEFAULT '原文.pdf',
            note_file TEXT NOT NULL DEFAULT '',
            pdf_hash TEXT NOT NULL DEFAULT '',
            page_count INTEGER NOT NULL DEFAULT 0
        );",
    )?;
    let shelf_md = dir.join("论文书架.md");
    if !shelf_md.exists() {
        let _ = fs::write(&shelf_md, "# 论文书架\n\n欢迎使用 PaperShelf。\n");
    }
    let tree_md = dir.join("知识结构树.md");
    if !tree_md.exists() {
        let _ = fs::write(&tree_md, "# 知识结构树\n\n");
    }
    Ok(())
}

pub fn root() -> PathBuf {
    if let Some(home) = std::env::var_os("PAPERSHELF_HOME") {
        return PathBuf::from(home).join("PaperShelf");
    }
    if let Some(custom) = custom_root() {
        return custom;
    }
    base().join("PaperShelf")
}

pub fn read() -> Result<Vec<Paper>, Box<dyn std::error::Error>> {
    let root_dir = root();
    let db = root_dir.join("papers.db");
    if !db.is_file() {
        ensure_initialized(&root_dir)?;
    }
    if db
        .with_extension("db-wal")
        .metadata()
        .is_ok_and(|m| m.len() > 0)
    {
        return Err("资料库正在写入，请稍后重新打开预览版".into());
    }
    // SQLite deserializes a private snapshot. No database handle, journal or shm is created in the vault.
    let mut c = Connection::open_in_memory()?;
    let bytes = fs::read(db)?;
    c.deserialize_read_exact("main", bytes.as_slice(), bytes.len(), true)?;
    c.execute_batch("pragma query_only=on;pragma trusted_schema=off;")?;
    // Older snapshots may predate the summary or note_file column.
    let summary = if c.prepare("SELECT summary FROM papers LIMIT 0").is_ok() {
        "coalesce(summary,'')"
    } else {
        "''"
    };
    let note_file = if c.prepare("SELECT note_file FROM papers LIMIT 0").is_ok() {
        "coalesce(note_file,'')"
    } else {
        "''"
    };
    let mut stmt=c.prepare(&format!("select title,topics,added_at,page_count,starred,status,folder,pdf_file,archive_name,coalesce(keywords,''),id,{summary},{note_file} from papers order by added_at desc,id"))?;
    let rows = stmt.query_map([], |r| {
        let title: String = r.get(0)?;
        let topics: Vec<String> = serde_json::from_str(&r.get::<_, String>(1)?).unwrap_or_default();
        let raw: String = r.get(9)?;
        let keywords: Vec<String> = serde_json::from_str(&raw).unwrap_or_else(|_| {
            if raw.trim().is_empty() {
                vec![]
            } else {
                vec![raw.clone()]
            }
        });
        let summary: String = r.get(11)?;
        let note_file: String = r.get(12)?;
        let added: String = r.get(2)?;
        let terms = format!(
            "{} {} {} {}",
            title,
            r.get::<_, String>(8)?,
            keywords.join(" "),
            summary
        )
        .to_lowercase();
        Ok(Paper {
            uid: r.get(10)?,
            title_key: title.to_lowercase(),
            title,
            summary,
            keywords,
            topics: topics.clone(),
            date: added.chars().take(10).collect(),
            added,
            pages: r.get(3)?,
            star: r.get(4)?,
            status: r.get(5)?,
            folder: root().join("论文").join(r.get::<_, String>(6)?),
            file: r.get(7)?,
            note_file,
            base_len: terms.len(),
            terms: format!("{} {}", terms, topics.join(" ").to_lowercase()),
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
pub const MODES: [&str; 3] = ["原文", "双语版", "纯译文"];
fn checked(path: &Path) -> Option<PathBuf> {
    let p = path.canonicalize().ok()?;
    (p.starts_with(root().canonicalize().ok()?)
        && p.is_file()
        && p.extension()?.eq_ignore_ascii_case("pdf"))
    .then_some(p)
}
fn checked_md(path: &Path) -> Option<PathBuf> {
    let p = path.canonicalize().ok()?;
    (p.starts_with(root().canonicalize().ok()?)
        && p.is_file()
        && p.extension()?.eq_ignore_ascii_case("md"))
    .then_some(p)
}
impl Paper {
    pub fn path(&self, mode: usize) -> Option<PathBuf> {
        if mode == 0 {
            return checked(&self.folder.join(&self.file));
        }
        if !self
            .folder
            .canonicalize()
            .ok()?
            .starts_with(root().canonicalize().ok()?)
        {
            return None;
        }
        let key = if mode == 1 { "dual" } else { "mono" };
        if let Ok(data) = fs::read(self.folder.join("资料信息.json")) {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&data) {
                if let Some(path) = v["translations"][key]
                    .as_str()
                    .and_then(|rel| checked(&root().join(rel)))
                {
                    return Some(path);
                }
            }
        }
        let suffix = format!("_{key}.pdf");
        fs::read_dir(&self.folder).ok()?.flatten().find_map(|item| {
            if item.file_name().to_string_lossy().ends_with(&suffix) {
                checked(&item.path())
            } else {
                None
            }
        })
    }
    pub fn note_path(&self) -> Option<PathBuf> {
        if !self.note_file.is_empty() {
            if let Some(p) = checked_md(&self.folder.join(&self.note_file)) {
                return Some(p);
            }
        }
        fs::read_dir(&self.folder).ok()?.flatten().find_map(|item| {
            if item
                .path()
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("md"))
            {
                checked_md(&item.path())
            } else {
                None
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{ensure_initialized, resolve_picked_root};
    use rusqlite::Connection;
    use std::{fs, path::PathBuf};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "papershelf_lib_test_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn ensure_initialized_creates_valid_empty_vault() {
        let dir = temp_dir("init");
        ensure_initialized(&dir).unwrap();
        assert!(dir.join("papers.db").is_file());
        assert!(dir.join("论文").is_dir());
        assert!(dir.join("概念与专题").is_dir());
        assert!(dir.join("论文书架.md").is_file());
        let conn = Connection::open(dir.join("papers.db")).unwrap();
        let count: i64 = conn
            .query_row("SELECT count(*) FROM papers", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
        // Calling again must be a non-destructive no-op
        ensure_initialized(&dir).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_picked_root_unwraps_parent_with_papershelf_db() {
        let dir = temp_dir("unwrap");
        let sub = dir.join("PaperShelf");
        ensure_initialized(&sub).unwrap();
        assert_eq!(resolve_picked_root(dir.clone()), sub);
        assert_eq!(resolve_picked_root(sub.clone()), sub);
        let _ = fs::remove_dir_all(&dir);
    }
}
