use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BackupRootKind {
    Vault,
    Native,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BackupCategory {
    Originals,
    Notes,
    Annots,
    Assets,
    Metadata,
    Glossary,
    Sessions,
    Skills,
    Topics,
    Prefs,
    Translations,
}

impl BackupCategory {
    pub const ALL: [Self; 11] = [
        Self::Originals,
        Self::Notes,
        Self::Annots,
        Self::Assets,
        Self::Metadata,
        Self::Glossary,
        Self::Sessions,
        Self::Skills,
        Self::Topics,
        Self::Prefs,
        Self::Translations,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Originals => "正文",
            Self::Notes => "笔记",
            Self::Annots => "批注",
            Self::Assets => "附件",
            Self::Metadata => "元数据",
            Self::Glossary => "术语",
            Self::Sessions => "会话",
            Self::Skills => "技能",
            Self::Topics => "专题",
            Self::Prefs => "偏好",
            Self::Translations => "译文",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupEntry {
    pub root_kind: BackupRootKind,
    pub rel_path: String,
    pub category: BackupCategory,
    pub size: u64,
    pub mtime_unix: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupManifest {
    pub id: String,
    pub created_at_unix: u64,
    pub label: String,
    pub include_translations: bool,
    pub portable: bool,
    pub source_vault: String,
    pub source_native: String,
    pub total_files: usize,
    pub total_bytes: u64,
    pub added_files: usize,
    pub changed_files: usize,
    pub removed_files: usize,
    pub category_counts: BTreeMap<String, usize>,
    pub entries: Vec<BackupEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackupDiff {
    pub added: usize,
    pub modified: usize,
    pub removed: usize,
    pub unchanged: usize,
    pub incremental_bytes: u64,
    pub by_category: BTreeMap<BackupCategory, usize>,
    pub sample_changes: Vec<String>,
}

impl BackupDiff {
    pub fn pending_total(&self) -> usize {
        self.added + self.modified + self.removed
    }

    pub fn summary_line(&self) -> String {
        if self.pending_total() == 0 {
            return "与最近恢复点一致，无未备份变更".into();
        }
        let mut parts = Vec::new();
        for (cat, n) in &self.by_category {
            if *n > 0 {
                parts.push(format!("{} {}", cat.label(), n));
            }
        }
        if parts.is_empty() {
            format!("+{} ~{} -{}", self.added, self.modified, self.removed)
        } else {
            parts.join(" · ")
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RestoreReport {
    pub snapshot_id: String,
    pub target_dir: String,
    pub verified_files: usize,
    pub failed_files: usize,
    pub skipped_files: usize,
    pub total_bytes: u64,
    pub by_category: BTreeMap<BackupCategory, usize>,
    pub errors: Vec<String>,
}

pub struct BackupState {
    pub modal_open: bool,
    pub hover_badge: bool,
    pub running: bool,
    pub stage: String,
    pub status: String,
    pub snapshots: Vec<BackupManifest>,
    pub selected_snapshot: Option<String>,
    pub diff: Option<BackupDiff>,
    pub restore_cats: HashSet<BackupCategory>,
    pub last_restore: Option<RestoreReport>,
}

impl Default for BackupState {
    fn default() -> Self {
        Self {
            modal_open: false,
            hover_badge: false,
            running: false,
            stage: String::new(),
            status: String::new(),
            snapshots: Vec::new(),
            selected_snapshot: None,
            diff: None,
            restore_cats: BackupCategory::ALL.into_iter().collect(),
            last_restore: None,
        }
    }
}

pub fn default_backup_dir() -> PathBuf {
    translate::resources_dir().join("backups")
}

pub fn native_data_dir() -> PathBuf {
    translate::resources_dir().join("native")
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn file_mtime_unix(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

fn normalize_rel(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn is_excluded_component(comp: &str) -> bool {
    let lower = comp.to_lowercase();
    matches!(
        lower.as_str(),
        ".obsidian"
            | ".reading"
            | ".staging"
            | ".trash"
            | "logs"
            | "models"
            | "cache"
            | "caches"
            | "tmp"
            | "temp"
            | ".papershelf-history"
            | ".papershelf-annot-bak"
            | ".git"
            | "node_modules"
            | "target"
    )
}

fn is_excluded_filename(name: &str) -> bool {
    let lower = name.to_lowercase();
    if matches!(
        lower.as_str(),
        "auth.json"
            | "library-index.json"
            | "rankings-backup-v1.json"
            | ".papershelf.lock"
            | ".papershelf-draft.md"
            | ".env"
            | "thumbs.db"
            | "desktop.ini"
    ) {
        return true;
    }
    if lower.contains("secret")
        || lower.contains("token")
        || lower.contains("credential")
        || lower.contains("search-index")
        || lower.contains("global-search")
        || lower.starts_with("ecdict")
    {
        return true;
    }
    for ext in [
        ".key", ".bak", ".tmp", ".lock", ".idx", ".gguf", ".onnx", ".bin", ".dll", ".exe",
        ".pyd", ".log", ".sqlite-wal", ".sqlite-shm",
    ] {
        if lower.ends_with(ext) {
            return true;
        }
    }
    false
}

fn is_translation_pdf_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".pdf")
        && (lower.contains("双语")
            || lower.contains("纯译")
            || lower.contains("译文")
            || lower.contains("-dual")
            || lower.contains("_dual")
            || lower.contains("-mono")
            || lower.contains("_mono")
            || lower.contains(".dual.")
            || lower.contains(".mono."))
}

pub fn classify_vault_rel(rel: &str, include_translations: bool) -> Option<BackupCategory> {
    let parts: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return None;
    }
    for &c in &parts[..parts.len().saturating_sub(1)] {
        if is_excluded_component(c) {
            return None;
        }
    }
    let fname = *parts.last()?;
    if is_excluded_filename(fname) {
        return None;
    }
    let lower_name = fname.to_lowercase();
    if parts.len() == 1 {
        return match lower_name.as_str() {
            "papers.db" => Some(BackupCategory::Metadata),
            "settings.json" | "graph-layout.json" => Some(BackupCategory::Prefs),
            "知识结构树.md" | "论文书架.md" | "书架视图.base" => Some(BackupCategory::Topics),
            _ if lower_name.ends_with(".md") => Some(BackupCategory::Notes),
            _ => None,
        };
    }
    match parts[0] {
        "概念与专题" | "模板" => Some(BackupCategory::Topics),
        "译文" => include_translations.then_some(BackupCategory::Translations),
        "论文" => {
            if parts.iter().any(|p| p.eq_ignore_ascii_case("assets")) {
                return Some(BackupCategory::Assets);
            }
            if lower_name == ".papershelf-excerpts.json" {
                return Some(BackupCategory::Annots);
            }
            if lower_name == "资料信息.json" {
                return Some(BackupCategory::Metadata);
            }
            if lower_name.ends_with(".md") {
                return Some(BackupCategory::Notes);
            }
            if lower_name.ends_with(".pdf") {
                if is_translation_pdf_name(fname) {
                    return include_translations.then_some(BackupCategory::Translations);
                }
                return Some(BackupCategory::Originals);
            }
            if lower_name.ends_with(".png")
                || lower_name.ends_with(".jpg")
                || lower_name.ends_with(".jpeg")
                || lower_name.ends_with(".webp")
                || lower_name.ends_with(".svg")
            {
                return Some(BackupCategory::Assets);
            }
            None
        }
        _ => None,
    }
}

pub fn classify_native_rel(rel: &str) -> Option<BackupCategory> {
    let parts: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return None;
    }
    for &c in &parts[..parts.len().saturating_sub(1)] {
        if is_excluded_component(c) {
            return None;
        }
    }
    let fname = *parts.last()?;
    if is_excluded_filename(fname) {
        return None;
    }
    let lower_name = fname.to_lowercase();
    if parts[0].eq_ignore_ascii_case("skills") {
        return Some(BackupCategory::Skills);
    }
    if parts[0].eq_ignore_ascii_case("sessions") || parts[0].eq_ignore_ascii_case("ai-sessions") {
        return Some(BackupCategory::Sessions);
    }
    if lower_name.contains("glossary") || lower_name.contains("terms") {
        return Some(BackupCategory::Glossary);
    }
    if lower_name.starts_with("translate-history") || lower_name.contains("session-") {
        if lower_name == "session-v1.json" {
            return Some(BackupCategory::Prefs);
        }
        return Some(BackupCategory::Sessions);
    }
    if lower_name == "ai-models.json" || lower_name == "session-v1.json" {
        return Some(BackupCategory::Prefs);
    }
    if lower_name == "rankings-v1.json" {
        return Some(BackupCategory::Metadata);
    }
    None
}

#[derive(Clone, Debug)]
struct ScannedFile {
    root_kind: BackupRootKind,
    rel_path: String,
    abs_path: PathBuf,
    category: BackupCategory,
    size: u64,
    mtime_unix: u64,
}

fn walk_dir_rec(
    base: &Path,
    cur: &Path,
    root_kind: BackupRootKind,
    include_translations: bool,
    out: &mut Vec<ScannedFile>,
) {
    let Ok(rd) = fs::read_dir(cur) else {
        return;
    };
    for ent in rd.flatten() {
        let path = ent.path();
        let Ok(ft) = ent.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let name = ent.file_name().to_string_lossy().to_string();
        if ft.is_dir() {
            if is_excluded_component(&name) {
                continue;
            }
            walk_dir_rec(base, &path, root_kind, include_translations, out);
        } else if ft.is_file() {
            let Ok(rel) = path.strip_prefix(base) else {
                continue;
            };
            let rel_str = normalize_rel(rel);
            let cat = match root_kind {
                BackupRootKind::Vault => classify_vault_rel(&rel_str, include_translations),
                BackupRootKind::Native => classify_native_rel(&rel_str),
            };
            let Some(category) = cat else {
                continue;
            };
            let Ok(meta) = ent.metadata() else {
                continue;
            };
            out.push(ScannedFile {
                root_kind,
                rel_path: rel_str,
                abs_path: path,
                category,
                size: meta.len(),
                mtime_unix: file_mtime_unix(&meta),
            });
        }
    }
}

fn scan_sources(
    vault_dir: &Path,
    native_dir: &Path,
    include_translations: bool,
) -> Vec<ScannedFile> {
    let mut out = Vec::new();
    if vault_dir.is_dir() {
        walk_dir_rec(
            vault_dir,
            vault_dir,
            BackupRootKind::Vault,
            include_translations,
            &mut out,
        );
    }
    if native_dir.is_dir() {
        walk_dir_rec(
            native_dir,
            native_dir,
            BackupRootKind::Native,
            include_translations,
            &mut out,
        );
    }
    out.sort_by(|a, b| (a.root_kind, &a.rel_path).cmp(&(b.root_kind, &b.rel_path)));
    out
}

fn entry_key(kind: BackupRootKind, rel: &str) -> (BackupRootKind, String) {
    (kind, rel.to_owned())
}

fn blobs_dir(backup_dir: &Path) -> PathBuf {
    backup_dir.join("blobs")
}

fn blob_path(backup_dir: &Path, sha256: &str) -> PathBuf {
    let prefix = if sha256.len() >= 2 { &sha256[..2] } else { "00" };
    blobs_dir(backup_dir).join(prefix).join(sha256)
}

fn snapshots_dir(backup_dir: &Path) -> PathBuf {
    backup_dir.join("snapshots")
}

pub fn list_snapshots(backup_dir: &Path) -> Vec<BackupManifest> {
    let dir = snapshots_dir(backup_dir);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for ent in rd.flatten() {
        let manifest_path = ent.path().join("manifest.json");
        if let Ok(raw) = fs::read_to_string(&manifest_path) {
            if let Ok(m) = serde_json::from_str::<BackupManifest>(&raw) {
                list.push(m);
            }
        }
    }
    list.sort_by(|a, b| {
        b.created_at_unix
            .cmp(&a.created_at_unix)
            .then_with(|| b.id.cmp(&a.id))
    });
    list
}

pub fn compute_backup_diff(
    vault_dir: &Path,
    native_dir: &Path,
    backup_dir: &Path,
    include_translations: bool,
) -> BackupDiff {
    let snaps = list_snapshots(backup_dir);
    let prev_map: HashMap<(BackupRootKind, String), BackupEntry> = snaps
        .first()
        .map(|s| {
            s.entries
                .iter()
                .map(|e| (entry_key(e.root_kind, &e.rel_path), e.clone()))
                .collect()
        })
        .unwrap_or_default();

    let files = scan_sources(vault_dir, native_dir, include_translations);
    let mut seen = HashSet::with_capacity(files.len());
    let mut diff = BackupDiff::default();

    for f in &files {
        let key = entry_key(f.root_kind, &f.rel_path);
        seen.insert(key.clone());
        match prev_map.get(&key) {
            None => {
                diff.added += 1;
                diff.incremental_bytes = diff.incremental_bytes.saturating_add(f.size);
                *diff.by_category.entry(f.category).or_insert(0) += 1;
                if diff.sample_changes.len() < 12 {
                    diff.sample_changes
                        .push(format!("+ [{}] {}", f.category.label(), f.rel_path));
                }
            }
            Some(prev) => {
                if prev.size == f.size && prev.mtime_unix == f.mtime_unix {
                    diff.unchanged += 1;
                } else {
                    let same_hash = fs::read(&f.abs_path)
                        .ok()
                        .is_some_and(|b| import_trash::sha256_bytes(&b) == prev.sha256);
                    if same_hash {
                        diff.unchanged += 1;
                    } else {
                        diff.modified += 1;
                        diff.incremental_bytes = diff.incremental_bytes.saturating_add(f.size);
                        *diff.by_category.entry(f.category).or_insert(0) += 1;
                        if diff.sample_changes.len() < 12 {
                            diff.sample_changes
                                .push(format!("~ [{}] {}", f.category.label(), f.rel_path));
                        }
                    }
                }
            }
        }
    }

    for (k, prev) in &prev_map {
        if !seen.contains(k) {
            diff.removed += 1;
            *diff.by_category.entry(prev.category).or_insert(0) += 1;
            if diff.sample_changes.len() < 12 {
                diff.sample_changes
                    .push(format!("- [{}] {}", prev.category.label(), prev.rel_path));
            }
        }
    }
    diff
}

fn unique_snapshot_id(backup_dir: &Path, now: u64) -> String {
    let base = format!("snap-{now}");
    let dir = snapshots_dir(backup_dir);
    if !dir.join(&base).exists() {
        return base;
    }
    for i in 1..1000 {
        let cand = format!("{base}-{i}");
        if !dir.join(&cand).exists() {
            return cand;
        }
    }
    format!("{base}-{}", std::process::id())
}

fn gc_unused_blobs(backup_dir: &Path) {
    let snaps = list_snapshots(backup_dir);
    let mut keep: HashSet<String> = HashSet::new();
    for s in snaps {
        for e in s.entries {
            keep.insert(e.sha256);
        }
    }
    let root = blobs_dir(backup_dir);
    let Ok(rd) = fs::read_dir(&root) else {
        return;
    };
    for sub in rd.flatten() {
        if !sub.path().is_dir() {
            continue;
        }
        let Ok(files) = fs::read_dir(sub.path()) else {
            continue;
        };
        for f in files.flatten() {
            let name = f.file_name().to_string_lossy().to_string();
            if !keep.contains(&name) {
                let _ = fs::remove_file(f.path());
            }
        }
    }
}

pub fn run_incremental_backup(
    vault_dir: &Path,
    native_dir: &Path,
    backup_dir: &Path,
    include_translations: bool,
    max_snapshots: usize,
    label: &str,
) -> Result<BackupManifest, String> {
    fs::create_dir_all(blobs_dir(backup_dir)).map_err(|e| format!("创建备份数据区失败：{e}"))?;
    fs::create_dir_all(snapshots_dir(backup_dir))
        .map_err(|e| format!("创建快照目录失败：{e}"))?;

    let prev_snaps = list_snapshots(backup_dir);
    let prev_map: HashMap<(BackupRootKind, String), BackupEntry> = prev_snaps
        .first()
        .map(|s| {
            s.entries
                .iter()
                .map(|e| (entry_key(e.root_kind, &e.rel_path), e.clone()))
                .collect()
        })
        .unwrap_or_default();

    let files = scan_sources(vault_dir, native_dir, include_translations);
    let mut entries = Vec::with_capacity(files.len());
    let mut category_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut total_bytes = 0u64;
    let mut added = 0usize;
    let mut changed = 0usize;
    let mut seen = HashSet::with_capacity(files.len());

    for f in files {
        let key = entry_key(f.root_kind, &f.rel_path);
        seen.insert(key.clone());
        let reused = prev_map.get(&key).filter(|p| {
            p.size == f.size
                && p.mtime_unix == f.mtime_unix
                && blob_path(backup_dir, &p.sha256).is_file()
        });
        let sha256 = if let Some(prev) = reused {
            prev.sha256.clone()
        } else {
            let bytes = fs::read(&f.abs_path)
                .map_err(|e| format!("读取源文件失败（{}）：{e}", f.rel_path))?;
            let hash = import_trash::sha256_bytes(&bytes);
            let bp = blob_path(backup_dir, &hash);
            if !bp.is_file() {
                if let Some(par) = bp.parent() {
                    fs::create_dir_all(par).map_err(|e| format!("创建块目录失败：{e}"))?;
                }
                markdown::write_atomic_file(&bp, &bytes)?;
            }
            match prev_map.get(&key) {
                None => added += 1,
                Some(prev) if prev.sha256 != hash => changed += 1,
                Some(_) => {}
            }
            hash
        };
        total_bytes = total_bytes.saturating_add(f.size);
        *category_counts
            .entry(f.category.label().to_owned())
            .or_insert(0) += 1;
        entries.push(BackupEntry {
            root_kind: f.root_kind,
            rel_path: f.rel_path,
            category: f.category,
            size: f.size,
            mtime_unix: f.mtime_unix,
            sha256,
        });
    }

    let removed = prev_map.keys().filter(|k| !seen.contains(*k)).count();
    let now = now_unix();
    let id = unique_snapshot_id(backup_dir, now);
    let manifest = BackupManifest {
        id: id.clone(),
        created_at_unix: now,
        label: if label.trim().is_empty() {
            format!("手动增量备份 #{id}")
        } else {
            label.trim().to_owned()
        },
        include_translations,
        portable: false,
        source_vault: vault_dir.to_string_lossy().to_string(),
        source_native: native_dir.to_string_lossy().to_string(),
        total_files: entries.len(),
        total_bytes,
        added_files: added,
        changed_files: changed,
        removed_files: removed,
        category_counts,
        entries,
    };

    let snap_dir = snapshots_dir(backup_dir).join(&id);
    fs::create_dir_all(&snap_dir).map_err(|e| format!("创建快照目录失败：{e}"))?;
    let json =
        serde_json::to_vec_pretty(&manifest).map_err(|e| format!("序列化备份清单失败：{e}"))?;
    markdown::write_atomic_file(&snap_dir.join("manifest.json"), &json)?;

    // Enforce retention cap while ALWAYS protecting at least 1 restore point.
    let cap = max_snapshots.max(1);
    let all = list_snapshots(backup_dir);
    if all.len() > cap {
        for old in &all[cap..] {
            let _ = fs::remove_dir_all(snapshots_dir(backup_dir).join(&old.id));
        }
        gc_unused_blobs(backup_dir);
    }

    Ok(manifest)
}

pub fn delete_snapshot(backup_dir: &Path, snapshot_id: &str) -> Result<(), String> {
    let snaps = list_snapshots(backup_dir);
    if snaps.len() <= 1 {
        return Err("已保护最后一个恢复点，无法删除".into());
    }
    if !snaps.iter().any(|s| s.id == snapshot_id) {
        return Err(format!("未找到恢复点：{snapshot_id}"));
    }
    fs::remove_dir_all(snapshots_dir(backup_dir).join(snapshot_id))
        .map_err(|e| format!("删除恢复点失败：{e}"))?;
    gc_unused_blobs(backup_dir);
    Ok(())
}

pub fn export_portable_bundle(
    vault_dir: &Path,
    native_dir: &Path,
    dest_parent: &Path,
    include_translations: bool,
) -> Result<(PathBuf, BackupManifest), String> {
    let now = now_unix();
    let bundle_dir = dest_parent.join(format!("PaperShelf-Portable-{now}"));
    fs::create_dir_all(&bundle_dir).map_err(|e| format!("创建便携导出目录失败：{e}"))?;

    let files = scan_sources(vault_dir, native_dir, include_translations);
    let mut entries = Vec::with_capacity(files.len());
    let mut category_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut total_bytes = 0u64;

    for f in files {
        let bytes = fs::read(&f.abs_path)
            .map_err(|e| format!("读取源文件失败（{}）：{e}", f.rel_path))?;
        let hash = import_trash::sha256_bytes(&bytes);
        let sub = match f.root_kind {
            BackupRootKind::Vault => bundle_dir.join("PaperShelf").join(&f.rel_path),
            BackupRootKind::Native => bundle_dir.join("native").join(&f.rel_path),
        };
        if let Some(par) = sub.parent() {
            fs::create_dir_all(par).map_err(|e| format!("创建导出子目录失败：{e}"))?;
        }
        markdown::write_atomic_file(&sub, &bytes)?;
        total_bytes = total_bytes.saturating_add(f.size);
        *category_counts
            .entry(f.category.label().to_owned())
            .or_insert(0) += 1;
        entries.push(BackupEntry {
            root_kind: f.root_kind,
            rel_path: f.rel_path,
            category: f.category,
            size: f.size,
            mtime_unix: f.mtime_unix,
            sha256: hash,
        });
    }

    let manifest = BackupManifest {
        id: format!("portable-{now}"),
        created_at_unix: now,
        label: format!("便携导出包 ({now})"),
        include_translations,
        portable: true,
        source_vault: vault_dir.to_string_lossy().to_string(),
        source_native: native_dir.to_string_lossy().to_string(),
        total_files: entries.len(),
        total_bytes,
        added_files: entries.len(),
        changed_files: 0,
        removed_files: 0,
        category_counts,
        entries,
    };
    let json =
        serde_json::to_vec_pretty(&manifest).map_err(|e| format!("序列化便携清单失败：{e}"))?;
    markdown::write_atomic_file(&bundle_dir.join("portable-manifest.json"), &json)?;
    Ok((bundle_dir, manifest))
}

pub fn restore_snapshot_to_dir(
    backup_dir: &Path,
    snapshot_id: &str,
    target_dir: &Path,
    selected_categories: &HashSet<BackupCategory>,
) -> Result<RestoreReport, String> {
    if target_dir.join("PaperShelf").join("papers.db").exists()
        || target_dir.join("papers.db").exists()
    {
        return Err("目标目录已包含现有书库，请选择新的空目录进行恢复校验（禁止直接覆盖主库）".into());
    }
    let snaps = list_snapshots(backup_dir);
    let Some(snap) = snaps.into_iter().find(|s| s.id == snapshot_id) else {
        return Err(format!("未找到恢复点：{snapshot_id}"));
    };
    fs::create_dir_all(target_dir).map_err(|e| format!("创建恢复目标目录失败：{e}"))?;

    let mut report = RestoreReport {
        snapshot_id: snapshot_id.to_owned(),
        target_dir: target_dir.to_string_lossy().to_string(),
        ..Default::default()
    };

    for e in &snap.entries {
        if !selected_categories.contains(&e.category) {
            report.skipped_files += 1;
            continue;
        }
        let bp = blob_path(backup_dir, &e.sha256);
        let Ok(bytes) = fs::read(&bp) else {
            report.failed_files += 1;
            report.errors.push(format!("缺少备份块：{}", e.rel_path));
            continue;
        };
        let actual = import_trash::sha256_bytes(&bytes);
        if actual != e.sha256 {
            report.failed_files += 1;
            report
                .errors
                .push(format!("校验失败（源块损坏）：{}", e.rel_path));
            continue;
        }
        let dst = match e.root_kind {
            BackupRootKind::Vault => target_dir.join("PaperShelf").join(&e.rel_path),
            BackupRootKind::Native => target_dir.join("native").join(&e.rel_path),
        };
        if let Some(par) = dst.parent() {
            if let Err(err) = fs::create_dir_all(par) {
                report.failed_files += 1;
                report
                    .errors
                    .push(format!("创建目录失败（{}）：{err}", e.rel_path));
                continue;
            }
        }
        if let Err(err) = markdown::write_atomic_file(&dst, &bytes) {
            report.failed_files += 1;
            report
                .errors
                .push(format!("写入文件失败（{}）：{err}", e.rel_path));
            continue;
        }
        // Per-item read-back SHA-256 verification.
        match fs::read(&dst) {
            Ok(written) if import_trash::sha256_bytes(&written) == e.sha256 => {
                report.verified_files += 1;
                report.total_bytes = report.total_bytes.saturating_add(e.size);
                *report.by_category.entry(e.category).or_insert(0) += 1;
            }
            _ => {
                report.failed_files += 1;
                report
                    .errors
                    .push(format!("落盘回读校验失败：{}", e.rel_path));
            }
        }
    }

    Ok(report)
}

fn fmt_bytes(n: u64) -> String {
    if n >= 1024 * 1024 * 1024 {
        format!("{:.2} GB", n as f64 / (1024. * 1024. * 1024.))
    } else if n >= 1024 * 1024 {
        format!("{:.1} MB", n as f64 / (1024. * 1024.))
    } else if n >= 1024 {
        format!("{:.1} KB", n as f64 / 1024.)
    } else {
        format!("{n} B")
    }
}

impl Shelf {
    pub(super) fn effective_backup_dir(&self) -> PathBuf {
        let raw = self.tools.prefs.backup_dir.trim();
        if raw.is_empty() {
            default_backup_dir()
        } else {
            PathBuf::from(raw)
        }
    }

    pub(super) fn refresh_backup_status_async(&mut self, cx: &mut Context<Self>) {
        if self.backup.running {
            return;
        }
        let vault_dir = library::root();
        let native_dir = native_data_dir();
        let backup_dir = self.effective_backup_dir();
        let include_tr = self.tools.prefs.backup_include_translations;
        self.backup.running = true;
        self.backup.stage = "正在扫描未备份变更…".into();
        cx.spawn(async move |this, cx| {
            let (tx, rx) = async_channel::bounded(1);
            std::thread::spawn(move || {
                let snaps = list_snapshots(&backup_dir);
                let diff = compute_backup_diff(&vault_dir, &native_dir, &backup_dir, include_tr);
                let _ = tx.send_blocking((snaps, diff));
            });
            if let Ok((snaps, diff)) = rx.recv().await {
                let _ = this.update(cx, |s, cx| {
                    s.backup.running = false;
                    s.backup.stage.clear();
                    if s.backup
                        .selected_snapshot
                        .as_ref()
                        .is_none_or(|id| !snaps.iter().any(|m| &m.id == id))
                    {
                        s.backup.selected_snapshot = snaps.first().map(|m| m.id.clone());
                    }
                    s.backup.snapshots = snaps;
                    s.backup.diff = Some(diff);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn open_backup_modal(&mut self, cx: &mut Context<Self>) {
        self.backup.modal_open = true;
        self.backup.hover_badge = false;
        self.refresh_backup_status_async(cx);
        cx.notify();
    }

    pub(super) fn start_manual_backup(&mut self, cx: &mut Context<Self>) {
        if self.backup.running {
            return;
        }
        let vault_dir = library::root();
        let native_dir = native_data_dir();
        let backup_dir = self.effective_backup_dir();
        let include_tr = self.tools.prefs.backup_include_translations;
        let max_snaps = self.tools.prefs.backup_max_snapshots.max(1);
        self.backup.running = true;
        self.backup.stage = "正在执行手动增量备份…".into();
        self.backup.status.clear();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let (tx, rx) = async_channel::bounded(1);
            std::thread::spawn(move || {
                let res = run_incremental_backup(
                    &vault_dir,
                    &native_dir,
                    &backup_dir,
                    include_tr,
                    max_snaps,
                    "",
                );
                let snaps = list_snapshots(&backup_dir);
                let diff = compute_backup_diff(&vault_dir, &native_dir, &backup_dir, include_tr);
                let _ = tx.send_blocking((res, snaps, diff));
            });
            if let Ok((res, snaps, diff)) = rx.recv().await {
                let _ = this.update(cx, |s, cx| {
                    s.backup.running = false;
                    s.backup.stage.clear();
                    s.backup.snapshots = snaps;
                    s.backup.diff = Some(diff);
                    match res {
                        Ok(m) => {
                            s.backup.selected_snapshot = Some(m.id.clone());
                            s.backup.status = format!(
                                "备份完成：{}（共 {} 个文件，本次 +{} ~{} -{}）",
                                m.id, m.total_files, m.added_files, m.changed_files, m.removed_files
                            );
                        }
                        Err(e) => {
                            s.backup.status = format!("备份失败：{e}");
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn prompt_backup_dir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("选择备份目标目录（支持外接移动硬盘）".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(dir) = paths.into_iter().next() {
                    let _ = this.update(cx, |s, cx| {
                        s.tools.prefs.backup_dir = dir.to_string_lossy().to_string();
                        s.backup.status = format!("备份目录已切换为：{}", dir.display());
                        s.refresh_backup_status_async(cx);
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub(super) fn prompt_portable_export(&mut self, cx: &mut Context<Self>) {
        if self.backup.running {
            return;
        }
        let vault_dir = library::root();
        let native_dir = native_data_dir();
        let include_tr = self.tools.prefs.backup_include_translations;
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("选择便携导出包保存目录（不含密钥/索引/模型）".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let Some(dest) = paths.into_iter().next() else {
                    return;
                };
                let _ = this.update(cx, |s, cx| {
                    s.backup.running = true;
                    s.backup.stage = "正在生成便携导出包…".into();
                    cx.notify();
                });
                let (tx, done_rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let res = export_portable_bundle(&vault_dir, &native_dir, &dest, include_tr);
                    let _ = tx.send_blocking(res);
                });
                if let Ok(res) = done_rx.recv().await {
                    let _ = this.update(cx, |s, cx| {
                        s.backup.running = false;
                        s.backup.stage.clear();
                        match res {
                            Ok((dir, m)) => {
                                s.backup.status = format!(
                                    "便携导出完成：{}（{} 个文件，{}）",
                                    dir.display(),
                                    m.total_files,
                                    fmt_bytes(m.total_bytes)
                                );
                            }
                            Err(e) => {
                                s.backup.status = format!("便携导出失败：{e}");
                            }
                        }
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub(super) fn prompt_restore_to_new_dir(&mut self, cx: &mut Context<Self>) {
        if self.backup.running {
            return;
        }
        let Some(snap_id) = self.backup.selected_snapshot.clone() else {
            self.backup.status = "请先选择一个恢复点".into();
            return;
        };
        if self.backup.restore_cats.is_empty() {
            self.backup.status = "请至少勾选一项要恢复的类别".into();
            return;
        }
        let backup_dir = self.effective_backup_dir();
        let cats = self.backup.restore_cats.clone();
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("选择新的空目录用于恢复并逐项校验（不会覆盖主库）".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let Some(dest) = paths.into_iter().next() else {
                    return;
                };
                let _ = this.update(cx, |s, cx| {
                    s.backup.running = true;
                    s.backup.stage = format!("正在恢复 {snap_id} 并逐项校验 SHA-256…");
                    cx.notify();
                });
                let (tx, done_rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let res = restore_snapshot_to_dir(&backup_dir, &snap_id, &dest, &cats);
                    let _ = tx.send_blocking(res);
                });
                if let Ok(res) = done_rx.recv().await {
                    let _ = this.update(cx, |s, cx| {
                        s.backup.running = false;
                        s.backup.stage.clear();
                        match res {
                            Ok(rep) => {
                                s.backup.status = format!(
                                    "恢复校验完成：通过 {} 项，失败 {} 项，跳过 {} 项（目标：{}）",
                                    rep.verified_files,
                                    rep.failed_files,
                                    rep.skipped_files,
                                    rep.target_dir
                                );
                                s.backup.last_restore = Some(rep);
                            }
                            Err(e) => {
                                s.backup.status = format!("恢复失败：{e}");
                            }
                        }
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub(super) fn backup_status_badge(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let pending = self
            .backup
            .diff
            .as_ref()
            .map_or(0, BackupDiff::pending_total);
        let label = if self.backup.running {
            "⛨ 扫描中…".to_owned()
        } else if pending == 0 {
            "⛨".to_owned()
        } else {
            format!("⛨ {pending} 项未备份")
        };
        row()
            .id("backup-status-badge")
            .cursor_pointer()
            .flex_shrink_0()
            .px_2()
            .h_full()
            .mr_2()
            .rounded_sm()
            .hover(|d| d.bg(theme::color(SOFT)))
            .child(
                div()
                    .text_size(theme::font(-1.))
                    .text_color(if pending > 0 {
                        theme::color(ACC)
                    } else {
                        theme::color(SUB)
                    })
                    .child(label),
            )
            .on_hover(cx.listener(|s, hovered: &bool, _, cx| {
                if s.backup.hover_badge != *hovered {
                    s.backup.hover_badge = *hovered;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(|s, _, _, cx| {
                s.open_backup_modal(cx);
            }))
    }

    pub(super) fn backup_hover_popover(&self) -> Option<Div> {
        if !self.backup.hover_badge || self.backup.modal_open {
            return None;
        }
        let line = self
            .backup
            .diff
            .as_ref()
            .map_or_else(|| "点击打开迁移与备份".into(), BackupDiff::summary_line);
        let snap_cnt = self.backup.snapshots.len();
        Some(
            col()
                .absolute()
                .left(px(12.))
                .bottom(px(36.))
                .max_w(px(380.))
                .p_2()
                .gap_1()
                .rounded_md()
                .bg(theme::surface())
                .border_1()
                .border_color(theme::color(LINE))
                .shadow_md()
                .child(
                    div()
                        .text_size(theme::font(-1.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(format!("手动增量备份（现有 {snap_cnt} 个恢复点）")),
                )
                .child(muted(line)),
        )
    }

    pub(super) fn backup_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        let backup_dir_str = self.effective_backup_dir().to_string_lossy().to_string();
        let max_snaps = self.tools.prefs.backup_max_snapshots.max(1);
        let include_tr = self.tools.prefs.backup_include_translations;
        let running = self.backup.running;

        let mut body = col()
            .id("backup-modal-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_3();

        // 1. Diff preview card
        let mut diff_card = col()
            .p_3()
            .gap_1()
            .rounded_md()
            .bg(theme::color(BG))
            .border_1()
            .border_color(theme::color(LINE));
        if let Some(d) = &self.backup.diff {
            diff_card = diff_card
                .child(
                    row()
                        .justify_between()
                        .child(
                            div()
                                .text_size(theme::font(0.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(format!(
                                    "变更预览：新增 {} · 修改 {} · 删除 {} · 未变 {}",
                                    d.added, d.modified, d.removed, d.unchanged
                                )),
                        )
                        .child(muted(format!("预计增量 {}", fmt_bytes(d.incremental_bytes)))),
                )
                .child(muted(d.summary_line()));
            for sample in d.sample_changes.iter().take(6) {
                diff_card = diff_card.child(muted(sample.clone()));
            }
        } else {
            diff_card = diff_card.child(muted("尚未扫描变更，点击上方「刷新差异」查看。"));
        }
        body = body.child(diff_card);

        // 2. Restore points list
        let mut snap_section = col().gap_2().child(
            div()
                .text_size(theme::font(0.))
                .font_weight(FontWeight::MEDIUM)
                .child(format!(
                    "恢复点列表（{} / {}，自动保护最后一个）",
                    self.backup.snapshots.len(),
                    max_snaps
                )),
        );
        if self.backup.snapshots.is_empty() {
            snap_section = snap_section.child(muted("暂无恢复点，点击上方「立即增量备份」创建首个恢复点。"));
        } else {
            let can_delete = self.backup.snapshots.len() > 1;
            for (ix, snap) in self.backup.snapshots.iter().enumerate() {
                let selected = self.backup.selected_snapshot.as_deref() == Some(snap.id.as_str());
                let sid_sel = snap.id.clone();
                let sid_del = snap.id.clone();
                let tr_tag = if snap.include_translations {
                    "含译文"
                } else {
                    "不含译文"
                };
                snap_section = snap_section.child(
                    row()
                        .id(("backup-snap-row", ix))
                        .p_2()
                        .gap_2()
                        .rounded_md()
                        .border_1()
                        .border_color(if selected {
                            theme::color(ACC)
                        } else {
                            theme::color(LINE)
                        })
                        .bg(if selected {
                            theme::color(SOFT)
                        } else {
                            theme::surface()
                        })
                        .cursor_pointer()
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.backup.selected_snapshot = Some(sid_sel.clone());
                            cx.notify();
                        }))
                        .child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(theme::font(-1.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(format!(
                                            "{} · {} 个文件 · {} · {}",
                                            snap.id,
                                            snap.total_files,
                                            fmt_bytes(snap.total_bytes),
                                            tr_tag
                                        )),
                                )
                                .child(muted(format!(
                                    "增量 +{} ~{} -{}",
                                    snap.added_files, snap.changed_files, snap.removed_files
                                ))),
                        )
                        .when(can_delete, |d| {
                            d.child(button(cx, ("backup-snap-del", ix), "删除", false, move |s, cx| {
                                let dir = s.effective_backup_dir();
                                match delete_snapshot(&dir, &sid_del) {
                                    Ok(()) => {
                                        s.backup.status = format!("已删除恢复点 {sid_del}");
                                        s.refresh_backup_status_async(cx);
                                    }
                                    Err(e) => {
                                        s.backup.status = e;
                                    }
                                }
                            }))
                        })
                        .when(!can_delete, |d| d.child(muted("受保护"))),
                );
            }
        }
        body = body.child(snap_section);

        // 3. Selective restore categories & last report
        let mut cat_row = row().flex_wrap().gap_1();
        for (i, cat) in BackupCategory::ALL.iter().copied().enumerate() {
            let checked = self.backup.restore_cats.contains(&cat);
            cat_row = cat_row.child(button(
                cx,
                ("backup-rcat", i),
                if checked {
                    format!("✓ {}", cat.label())
                } else {
                    cat.label().to_owned()
                },
                checked,
                move |s, _| {
                    if !s.backup.restore_cats.remove(&cat) {
                        s.backup.restore_cats.insert(cat);
                    }
                },
            ));
        }
        body = body
            .child(
                col()
                    .gap_1()
                    .child(muted("恢复选项（勾选要恢复到新目录的类别，逐项 SHA-256 校验）："))
                    .child(cat_row),
            );

        if let Some(rep) = &self.backup.last_restore {
            body = body.child(
                col()
                    .p_2()
                    .gap_1()
                    .rounded_md()
                    .bg(theme::color(SOFT))
                    .child(
                        div()
                            .text_size(theme::font(-1.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!(
                                "最近恢复校验（{}）：通过 {} 项 · 失败 {} 项 · 跳过 {} 项 · {}",
                                rep.snapshot_id,
                                rep.verified_files,
                                rep.failed_files,
                                rep.skipped_files,
                                fmt_bytes(rep.total_bytes)
                            )),
                    )
                    .child(muted(format!("目标目录：{}", rep.target_dir))),
            );
        }

        let mut cap_row = row().gap_1().child(muted("保留恢复点："));
        for cap in [2usize, 4, 8, 16] {
            cap_row = cap_row.child(button(
                cx,
                ("backup-cap", cap),
                format!("{cap}"),
                max_snaps == cap,
                move |s, _| {
                    s.tools.prefs.backup_max_snapshots = cap;
                },
            ));
        }

        let modal = col()
            .id("backup-modal-card")
            .w(px(740.))
            .h(px(580.))
            .p_5()
            .gap_3()
            .rounded_xl()
            .bg(theme::surface())
            .border_1()
            .border_color(theme::color(LINE))
            .shadow_lg()
            .occlude()
            .child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .text_size(theme::font(4.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("迁移与备份（手动增量 · 排除密钥/索引/模型/缓存）"),
                    )
                    .child(button(cx, "backup-close", "关闭", false, |s, _| {
                        s.backup.modal_open = false;
                    })),
            )
            .child(
                row()
                    .gap_2()
                    .items_center()
                    .child(muted(format!("备份目录：{backup_dir_str}")).truncate().flex_1().min_w_0())
                    .child(button(cx, "backup-pick-dir", "更换目录 / 外盘", false, |s, cx| {
                        s.prompt_backup_dir(cx);
                    }))
                    .child(button(cx, "backup-refresh", "刷新差异", false, |s, cx| {
                        s.refresh_backup_status_async(cx);
                    })),
            )
            .child(
                row()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(cap_row)
                    .child(button(
                        cx,
                        "backup-toggle-tr",
                        if include_tr {
                            "✓ 含译文 PDF"
                        } else {
                            "不含译文 PDF（可选）"
                        },
                        include_tr,
                        |s, cx| {
                            s.tools.prefs.backup_include_translations =
                                !s.tools.prefs.backup_include_translations;
                            s.refresh_backup_status_async(cx);
                        },
                    )),
            )
            .child(
                row()
                    .gap_2()
                    .flex_wrap()
                    .child(button(cx, "backup-run-now", "立即增量备份", true, |s, cx| {
                        s.start_manual_backup(cx);
                    }))
                    .child(button(cx, "backup-portable", "便携导出", false, |s, cx| {
                        s.prompt_portable_export(cx);
                    }))
                    .child(button(
                        cx,
                        "backup-restore-new",
                        "恢复到新目录并校验",
                        false,
                        |s, cx| {
                            s.prompt_restore_to_new_dir(cx);
                        },
                    )),
            )
            .when(running && !self.backup.stage.is_empty(), |d| {
                d.child(muted(self.backup.stage.clone()))
            })
            .when(!self.backup.status.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(theme::font(-1.))
                        .text_color(theme::color(ACC))
                        .child(self.backup.status.clone()),
                )
            })
            .child(body);

        div()
            .id("backup-modal-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000044))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.backup.modal_open = false;
                    cx.notify();
                }),
            )
            .child(modal.on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BackupCategory, blob_path, compute_backup_diff, delete_snapshot, export_portable_bundle,
        list_snapshots, restore_snapshot_to_dir, run_incremental_backup,
    };
    use std::collections::HashSet;
    use std::fs;
    use std::path::PathBuf;

    fn tmp_root(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "ps-v098-{tag}-{}-{}",
            std::process::id(),
            super::now_unix()
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn seed_fixture(root: &PathBuf) -> (PathBuf, PathBuf, PathBuf) {
        let vault = root.join("PaperShelf");
        let native = root.join("native");
        let backups = root.join("backups");
        let pdir = vault.join("论文").join("DemoPaper");
        fs::create_dir_all(pdir.join("assets")).unwrap();
        fs::create_dir_all(pdir.join(".papershelf-history")).unwrap();
        fs::create_dir_all(pdir.join(".papershelf-annot-bak")).unwrap();
        fs::create_dir_all(vault.join("概念与专题")).unwrap();
        fs::create_dir_all(vault.join("logs")).unwrap();
        fs::create_dir_all(vault.join(".trash")).unwrap();
        fs::create_dir_all(native.join("skills").join("my-skill")).unwrap();
        fs::create_dir_all(native.join("sessions")).unwrap();
        fs::create_dir_all(native.join("models")).unwrap();

        // Included files across all categories
        fs::write(vault.join("papers.db"), b"sqlite-demo").unwrap();
        fs::write(vault.join("settings.json"), b"{}").unwrap();
        fs::write(vault.join("概念与专题").join("BCI.md"), b"# BCI").unwrap();
        fs::write(pdir.join("原文.pdf"), b"%PDF-1.4-orig").unwrap();
        fs::write(pdir.join("DemoPaper.md"), b"# Notes").unwrap();
        fs::write(pdir.join(".papershelf-excerpts.json"), b"[]").unwrap();
        fs::write(pdir.join("assets").join("fig1.png"), b"PNGDATA").unwrap();
        fs::write(pdir.join("资料信息.json"), b"{\"title\":\"Demo\"}").unwrap();
        fs::write(pdir.join("原文-双语版.pdf"), b"%PDF-1.4-dual").unwrap();
        fs::write(native.join("session-v1.json"), b"{}").unwrap();
        fs::write(native.join("rankings-v1.json"), b"{}").unwrap();
        fs::write(native.join("glossary.json"), b"[]").unwrap();
        fs::write(native.join("sessions").join("s1.json"), b"{}").unwrap();
        fs::write(native.join("skills").join("my-skill").join("SKILL.md"), b"# S").unwrap();

        // Strictly excluded files: secrets, indexes, models, caches, history, backups
        fs::write(native.join("auth.json"), b"{\"api_key\":\"sk-secret\"}").unwrap();
        fs::write(vault.join("library-index.json"), b"{}").unwrap();
        fs::write(native.join("models").join("llm.gguf"), b"weights").unwrap();
        fs::write(native.join("ecdict.db"), b"dict").unwrap();
        fs::write(pdir.join(".papershelf-draft.md"), b"draft").unwrap();
        fs::write(pdir.join(".papershelf-history").join("v1.md"), b"old").unwrap();
        fs::write(pdir.join(".papershelf-annot-bak").join("原文.pdf.bak"), b"bak").unwrap();
        fs::write(vault.join("logs").join("app.log"), b"log").unwrap();
        fs::write(vault.join(".trash").join("del.pdf"), b"trash").unwrap();

        (vault, native, backups)
    }

    #[test]
    fn backup_incremental_dedup_excludes_secrets_indexes_models_and_caches() {
        let root = tmp_root("inc");
        let (vault, native, backups) = seed_fixture(&root);

        let diff0 = compute_backup_diff(&vault, &native, &backups, false);
        assert!(diff0.pending_total() >= 12);

        let m1 = run_incremental_backup(&vault, &native, &backups, false, 4, "first").unwrap();
        assert!(!m1.entries.iter().any(|e| e.rel_path.contains("auth.json")));
        assert!(!m1.entries.iter().any(|e| e.rel_path.contains("library-index")));
        assert!(!m1.entries.iter().any(|e| e.rel_path.contains("llm.gguf")));
        assert!(!m1.entries.iter().any(|e| e.rel_path.contains("ecdict")));
        assert!(!m1.entries.iter().any(|e| e.rel_path.contains("draft")));
        assert!(!m1.entries.iter().any(|e| e.rel_path.contains(".papershelf-history")));
        assert!(!m1.entries.iter().any(|e| e.rel_path.contains(".papershelf-annot-bak")));
        assert!(!m1.entries.iter().any(|e| e.rel_path.contains("双语版")));

        // Second check with no edits -> 0 pending
        let diff1 = compute_backup_diff(&vault, &native, &backups, false);
        assert_eq!(diff1.pending_total(), 0);

        // Enabling translations detects the bilingual PDF
        let diff_tr = compute_backup_diff(&vault, &native, &backups, true);
        assert_eq!(diff_tr.added, 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn backup_retention_prunes_oldest_and_protects_last_snapshot() {
        let root = tmp_root("ret");
        let (vault, native, backups) = seed_fixture(&root);

        let m1 = run_incremental_backup(&vault, &native, &backups, false, 2, "s1").unwrap();
        fs::write(vault.join("论文").join("DemoPaper").join("DemoPaper.md"), b"# Notes v2").unwrap();
        let _m2 = run_incremental_backup(&vault, &native, &backups, false, 2, "s2").unwrap();
        fs::write(vault.join("论文").join("DemoPaper").join("DemoPaper.md"), b"# Notes v3").unwrap();
        let _m3 = run_incremental_backup(&vault, &native, &backups, false, 2, "s3").unwrap();

        let snaps = list_snapshots(&backups);
        assert_eq!(snaps.len(), 2, "must cap snapshots to max_snapshots=2");
        assert!(!snaps.iter().any(|s| s.id == m1.id), "oldest snapshot must be pruned");

        // Delete one of the 2 -> 1 left
        delete_snapshot(&backups, &snaps[1].id).unwrap();
        assert_eq!(list_snapshots(&backups).len(), 1);
        // Deleting the last remaining restore point MUST be refused
        let err = delete_snapshot(&backups, &snaps[0].id).unwrap_err();
        assert!(err.contains("保护最后一个"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn backup_portable_export_and_restore_to_new_dir_verifies_sha256() {
        let root = tmp_root("res");
        let (vault, native, backups) = seed_fixture(&root);

        let m1 = run_incremental_backup(&vault, &native, &backups, true, 4, "full").unwrap();

        // Portable export works and excludes auth.json
        let port_parent = root.join("portable_out");
        fs::create_dir_all(&port_parent).unwrap();
        let (bundle, pm) = export_portable_bundle(&vault, &native, &port_parent, false).unwrap();
        assert!(bundle.join("portable-manifest.json").is_file());
        assert!(!bundle.join("native").join("auth.json").exists());
        assert_eq!(pm.total_files, pm.entries.len());

        // Refuses to overwrite existing live vault
        let refused = restore_snapshot_to_dir(
            &backups,
            &m1.id,
            &root,
            &BackupCategory::ALL.into_iter().collect(),
        );
        assert!(refused.is_err());

        // Selective restore to new empty dir verifies every file via SHA-256
        let restore_dir = root.join("restored_new");
        let mut cats: HashSet<BackupCategory> = BackupCategory::ALL.into_iter().collect();
        cats.remove(&BackupCategory::Translations);
        let rep = restore_snapshot_to_dir(&backups, &m1.id, &restore_dir, &cats).unwrap();
        assert_eq!(rep.failed_files, 0);
        assert_eq!(rep.skipped_files, 1);
        assert!(rep.verified_files >= 12);
        assert!(restore_dir.join("PaperShelf").join("papers.db").is_file());
        assert!(!restore_dir.join("native").join("auth.json").exists());

        // Corrupt a blob and verify restore detects corruption
        let victim = &m1.entries[0];
        fs::write(blob_path(&backups, &victim.sha256), b"CORRUPTED").unwrap();
        let restore_dir2 = root.join("restored_corrupt");
        let rep2 = restore_snapshot_to_dir(
            &backups,
            &m1.id,
            &restore_dir2,
            &BackupCategory::ALL.into_iter().collect(),
        )
        .unwrap();
        assert!(rep2.failed_files >= 1);

        let _ = fs::remove_dir_all(&root);
    }
}
