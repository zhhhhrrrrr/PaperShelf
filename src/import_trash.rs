use super::*;
use rusqlite::{Connection, types::Value as SqlValue};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportMode {
    Copy,
    Move,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DuplicateKind {
    ExactHash(String),
    SimilarTitle(String),
}

#[derive(Clone, Debug)]
pub struct ImportCandidate {
    pub source: PathBuf,
    pub title: String,
    pub sha256: String,
    pub suggested_topic: Option<String>,
    pub duplicate: Option<DuplicateKind>,
    pub selected: bool,
}

pub struct ImportDialog {
    pub mode: ImportMode,
    pub map_subfolders: bool,
    pub from_directory: bool,
    pub candidates: Vec<ImportCandidate>,
    pub running: bool,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrashMeta {
    pub uid: String,
    pub title: String,
    pub folder_name: String,
    pub deleted_at: String,
    pub db_row: serde_json::Map<String, serde_json::Value>,
}

#[derive(Clone, Debug)]
pub struct TrashItem {
    pub uid: String,
    pub title: String,
    pub folder_name: String,
    pub deleted_at: String,
    pub has_folder: bool,
}

// Pure-Rust SHA-256 (FIPS 180-4) so offline --locked builds need zero extra crates.
const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256_bytes(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(((data.len() + 9 + 63) / 64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in padded.chunks_exact(64) {
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K256[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = fs::File::open(path).map_err(|e| format!("无法读取文件 {}: {e}", path.display()))?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)
        .map_err(|e| format!("读取文件失败 {}: {e}", path.display()))?;
    Ok(sha256_bytes(&buf))
}

fn utc_date_and_iso() -> (String, String) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;
    // Howard Hinnant civil-from-days algorithm
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    let date = format!("{y:04}-{m:02}-{d:02}");
    let iso = format!("{date}T{hh:02}:{mm:02}:{ss:02}");
    (date, iso)
}

fn strip_numeric_prefix(raw: &str) -> &str {
    let mut s = raw.trim();
    loop {
        if let Some(rest) = s.strip_prefix('[') {
            if let Some(end) = rest.find(']') {
                let inside = rest[..end].trim();
                if !inside.is_empty() && inside.chars().all(|c| c.is_ascii_digit() || c == '-') {
                    s = rest[end + 1..].trim_start_matches([' ', '_', '-', '.']);
                    continue;
                }
            }
        }
        let digit_len = s.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digit_len > 0 && digit_len < s.len() {
            let after = &s[digit_len..];
            if after.starts_with(['_', '-', '.', ' ']) {
                s = after.trim_start_matches([' ', '_', '-', '.']);
                continue;
            }
        }
        break;
    }
    s
}

pub fn safe_folder_name(title: &str, papers_dir: &Path) -> String {
    let cleaned = strip_numeric_prefix(title);
    let mut ascii = String::new();
    let mut prev_space = false;
    for ch in cleaned.chars() {
        if ch.is_ascii_alphanumeric() {
            ascii.push(ch);
            prev_space = false;
        } else if matches!(ch, ' ' | '-' | '_' | ':' | '/' | '\\') {
            if !prev_space && !ascii.is_empty() {
                ascii.push(' ');
                prev_space = true;
            }
        }
    }
    let mut base = ascii.trim().to_owned();
    if base.is_empty() {
        base = "Paper".to_owned();
    }
    if base.len() > 72 {
        if let Some(sp) = base[..72].rfind(' ') {
            if sp >= 20 {
                base.truncate(sp);
            } else {
                base.truncate(72);
            }
        } else {
            base.truncate(72);
        }
        base = base.trim().to_owned();
    }
    // Avoid Windows reserved names
    let upper = base.to_uppercase();
    if matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "LPT1"
    ) {
        base.push_str(" Paper");
    }
    if !papers_dir.join(&base).exists() {
        return base;
    }
    for n in 2..=999 {
        let cand = format!("{base} ({n})");
        if !papers_dir.join(&cand).exists() {
            return cand;
        }
    }
    format!("{base}-{}", SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0))
}

fn normalize_tokens(s: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut buf = String::new();
    for ch in s.to_lowercase().chars() {
        if ch.is_alphanumeric() {
            if ch.is_ascii() {
                buf.push(ch);
            } else {
                if !buf.is_empty() {
                    out.insert(std::mem::take(&mut buf));
                }
                out.insert(ch.to_string());
            }
        } else if !buf.is_empty() {
            out.insert(std::mem::take(&mut buf));
        }
    }
    if !buf.is_empty() {
        out.insert(buf);
    }
    out
}

pub fn title_similarity(a: &str, b: &str) -> f32 {
    let ta = normalize_tokens(a);
    let tb = normalize_tokens(b);
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let inter = ta.intersection(&tb).count() as f32;
    let union = ta.union(&tb).count() as f32;
    inter / union
}

fn existing_hashes_and_titles(vault_root: &Path) -> (HashMap<String, String>, Vec<String>) {
    let mut hashes = HashMap::new();
    let mut titles = Vec::new();
    let db = vault_root.join("papers.db");
    if let Ok(c) = Connection::open(&db) {
        let has_hash = c.prepare("SELECT pdf_hash FROM papers LIMIT 0").is_ok();
        let sql = if has_hash {
            "SELECT title, coalesce(pdf_hash, ''), folder FROM papers"
        } else {
            "SELECT title, '', folder FROM papers"
        };
        if let Ok(mut stmt) = c.prepare(sql) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            }) {
                for row in rows.flatten() {
                    let (title, db_hash, folder) = row;
                    titles.push(title.clone());
                    if !db_hash.is_empty() {
                        hashes.insert(db_hash.to_lowercase(), title.clone());
                    } else {
                        let meta = vault_root.join("论文").join(&folder).join("资料信息.json");
                        if let Ok(b) = fs::read(meta) {
                            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&b) {
                                if let Some(h) = v["pdfHash"].as_str().filter(|s| !s.is_empty()) {
                                    hashes.insert(h.to_lowercase(), title.clone());
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    (hashes, titles)
}

fn collect_pdfs_recursive(dir: &Path, root: &Path, out: &mut Vec<(PathBuf, Option<String>)>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let p = entry.path();
        if p.is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with('.') {
                collect_pdfs_recursive(&p, root, out);
            }
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
            let topic = p
                .parent()
                .and_then(|parent| parent.strip_prefix(root).ok())
                .and_then(|rel| rel.components().next())
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .filter(|s| !s.is_empty());
            out.push((p, topic));
        }
    }
}

pub fn scan_candidates(
    vault_root: &Path,
    paths: &[PathBuf],
    from_dir: bool,
) -> Vec<ImportCandidate> {
    let (mut existing_hashes, mut existing_titles) = existing_hashes_and_titles(vault_root);
    let mut raw_files: Vec<(PathBuf, Option<String>)> = Vec::new();
    for p in paths {
        if p.is_dir() {
            collect_pdfs_recursive(p, p, &mut raw_files);
        } else if p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
            raw_files.push((p.clone(), None));
        }
    }
    let mut out = Vec::new();
    for (src, suggested_topic) in raw_files {
        let stem = src
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Untitled Paper".into());
        let title = strip_numeric_prefix(&stem)
            .replace('_', " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let title = if title.is_empty() { stem } else { title };
        let Ok(sha) = sha256_file(&src) else {
            continue;
        };
        let dup = if let Some(prev) = existing_hashes.get(&sha) {
            Some(DuplicateKind::ExactHash(prev.clone()))
        } else {
            existing_titles
                .iter()
                .find(|t| title_similarity(t, &title) >= 0.82)
                .map(|t| DuplicateKind::SimilarTitle(t.clone()))
        };
        let selected = dup.is_none();
        if dup.is_none() {
            existing_hashes.insert(sha.clone(), title.clone());
            existing_titles.push(title.clone());
        }
        out.push(ImportCandidate {
            source: src,
            title,
            sha256: sha,
            suggested_topic: if from_dir { suggested_topic } else { None },
            duplicate: dup,
            selected,
        });
    }
    out
}

fn copy_and_verify(src: &Path, dst: &Path, expected_sha: &str, mode: ImportMode) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目标目录失败: {e}"))?;
    }
    fs::copy(src, dst).map_err(|e| format!("复制 PDF 失败: {e}"))?;
    let actual_sha = sha256_file(dst)?;
    if actual_sha != expected_sha {
        let _ = fs::remove_file(dst);
        return Err("复制后 SHA-256 校验不一致，已中止操作".into());
    }
    if mode == ImportMode::Move {
        fs::remove_file(src).map_err(|e| format!("已复制到库但删除源文件失败: {e}"))?;
    }
    Ok(())
}

fn table_columns(conn: &Connection) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(papers)")
        .map_err(|e| format!("读取数据库结构失败: {e}"))?;
    let cols = stmt
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| format!("查询列信息失败: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("解析列信息失败: {e}"))?;
    Ok(cols)
}

fn json_to_sql(v: &serde_json::Value) -> SqlValue {
    match v {
        serde_json::Value::Null => SqlValue::Null,
        serde_json::Value::Bool(b) => SqlValue::Integer(if *b { 1 } else { 0 }),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                SqlValue::Integer(i)
            } else if let Some(f) = n.as_f64() {
                SqlValue::Real(f)
            } else {
                SqlValue::Text(n.to_string())
            }
        }
        serde_json::Value::String(s) => SqlValue::Text(s.clone()),
        other => SqlValue::Text(other.to_string()),
    }
}

fn sql_to_json(v: SqlValue) -> serde_json::Value {
    match v {
        SqlValue::Null => serde_json::Value::Null,
        SqlValue::Integer(i) => serde_json::Value::Number(i.into()),
        SqlValue::Real(f) => serde_json::Number::from_f64(f)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        SqlValue::Text(s) => serde_json::Value::String(s),
        SqlValue::Blob(_) => serde_json::Value::Null,
    }
}

fn insert_row_map(
    conn: &Connection,
    row_map: &serde_json::Map<String, serde_json::Value>,
) -> Result<(), String> {
    let valid_cols: HashSet<String> = table_columns(conn)?.into_iter().collect();
    let mut cols = Vec::new();
    let mut vals = Vec::new();
    for (k, v) in row_map {
        if valid_cols.contains(k) {
            cols.push(k.clone());
            vals.push(json_to_sql(v));
        }
    }
    if cols.is_empty() {
        return Err("无有效可写列".into());
    }
    let col_list = cols
        .iter()
        .map(|c| format!("\"{}\"", c.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(", ");
    let placeholders = (1..=cols.len())
        .map(|i| format!("?{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!("INSERT INTO papers ({col_list}) VALUES ({placeholders})");
    conn.execute(&sql, rusqlite::params_from_iter(vals))
        .map_err(|e| format!("写入 papers.db 失败: {e}"))?;
    Ok(())
}

pub fn import_one_paper(
    vault_root: &Path,
    cand: &ImportCandidate,
    mode: ImportMode,
    topic: Option<&str>,
    pdf_engine: Option<&mut pdf::Engine>,
) -> Result<String, String> {
    let papers_dir = vault_root.join("论文");
    fs::create_dir_all(&papers_dir).map_err(|e| format!("创建论文目录失败: {e}"))?;

    let folder_name = safe_folder_name(&cand.title, &papers_dir);
    let target_dir = papers_dir.join(&folder_name);
    fs::create_dir_all(&target_dir).map_err(|e| format!("创建文献文件夹失败: {e}"))?;

    let pdf_file = "原文.pdf";
    let pdf_dst = target_dir.join(pdf_file);
    if let Err(e) = copy_and_verify(&cand.source, &pdf_dst, &cand.sha256, mode) {
        let _ = fs::remove_dir_all(&target_dir);
        return Err(e);
    }

    let mut page_count = 0i32;
    let mut local_paper_meta: Option<metadata::PaperMeta> = None;
    if let Some(eng) = pdf_engine {
        page_count = eng.page_count(&pdf_dst).unwrap_or(0) as i32;
        if let Ok((pages, _)) = eng.extract_text_and_notes(&pdf_dst, true, false) {
            let mut sample = String::new();
            for p in pages.into_iter().take(2) {
                sample.push_str(&p);
                sample.push('\n');
            }
            let extracted = metadata::extract_local_from_text(&sample, &cand.title);
            if !extracted.doi.is_empty()
                || !extracted.arxiv_id.is_empty()
                || !extracted.issn.is_empty()
                || extracted.year.is_some()
            {
                local_paper_meta = Some(extracted);
            }
        }
    }

    let (date, iso) = utc_date_and_iso();
    let uid_seed = format!("{}:{}:{folder_name}", cand.sha256, iso);
    let uid = sha256_bytes(uid_seed.as_bytes())[..32].to_owned();
    let note_file = format!("{folder_name}.md");
    let topics: Vec<String> = topic
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
        .into_iter()
        .collect();

    let mut meta = serde_json::json!({
        "id": uid,
        "title": cand.title,
        "archiveName": folder_name,
        "keywords": [],
        "topics": topics,
        "relatedPapers": [],
        "status": "unread",
        "starred": false,
        "summary": "",
        "addedAt": date,
        "updatedAt": iso,
        "folder": folder_name,
        "pdfFile": pdf_file,
        "zoteroKey": "",
        "noteFile": note_file,
        "pdfHash": cand.sha256,
        "pageCount": page_count,
        "coverFile": "",
        "translations": {}
    });
    if let Some(pm) = local_paper_meta {
        if let (Some(obj), Ok(val)) = (meta.as_object_mut(), serde_json::to_value(pm)) {
            obj.insert("metadata".into(), val);
        }
    }
    let meta_bytes =
        serde_json::to_vec_pretty(&meta).map_err(|e| format!("序列化资料信息失败: {e}"))?;
    fs::write(target_dir.join("资料信息.json"), meta_bytes)
        .map_err(|e| format!("写入资料信息.json 失败: {e}"))?;

    let md = markdown::build_standard_note_template(
        &uid,
        &cand.title,
        &folder_name,
        &topics,
        &date,
        page_count.max(0) as usize,
    );
    fs::write(target_dir.join(&note_file), md).map_err(|e| format!("写入笔记文件失败: {e}"))?;

    let db_path = vault_root.join("papers.db");
    let conn = Connection::open(&db_path).map_err(|e| format!("打开 papers.db 失败: {e}"))?;
    let mut row = serde_json::Map::new();
    row.insert("id".into(), serde_json::Value::String(uid.clone()));
    row.insert("title".into(), serde_json::Value::String(cand.title.clone()));
    row.insert("archive_name".into(), serde_json::Value::String(folder_name.clone()));
    row.insert("topics".into(), serde_json::Value::String(serde_json::to_string(&topics).unwrap_or_else(|_| "[]".into())));
    row.insert("keywords".into(), serde_json::Value::String("[]".into()));
    row.insert("status".into(), serde_json::Value::String("unread".into()));
    row.insert("starred".into(), serde_json::Value::Number(0.into()));
    row.insert("summary".into(), serde_json::Value::String(String::new()));
    row.insert("added_at".into(), serde_json::Value::String(date));
    row.insert("updated_at".into(), serde_json::Value::String(iso));
    row.insert("folder".into(), serde_json::Value::String(folder_name));
    row.insert("pdf_file".into(), serde_json::Value::String(pdf_file.into()));
    row.insert("note_file".into(), serde_json::Value::String(note_file));
    row.insert("pdf_hash".into(), serde_json::Value::String(cand.sha256.clone()));
    row.insert("page_count".into(), serde_json::Value::Number(page_count.into()));
    insert_row_map(&conn, &row)?;
    Ok(uid)
}

pub fn reconnect_missing_pdf(
    vault_root: &Path,
    uid: &str,
    source_pdf: &Path,
    mode: ImportMode,
    pdf_engine: Option<&mut pdf::Engine>,
) -> Result<(), String> {
    if !source_pdf.is_file() {
        return Err("所选 PDF 文件不存在".into());
    }
    let sha = sha256_file(source_pdf)?;
    let db_path = vault_root.join("papers.db");
    let conn = Connection::open(&db_path).map_err(|e| format!("打开 papers.db 失败: {e}"))?;
    let (folder_name, pdf_file): (String, String) = conn
        .query_row(
            "SELECT folder, pdf_file FROM papers WHERE id = ?1",
            [uid],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| format!("未找到对应文献记录: {e}"))?;
    let pdf_name = if pdf_file.trim().is_empty() {
        "原文.pdf".to_owned()
    } else {
        pdf_file
    };
    let folder = vault_root.join("论文").join(&folder_name);
    let dst = folder.join(&pdf_name);
    copy_and_verify(source_pdf, &dst, &sha, mode)?;

    let pages = pdf_engine
        .and_then(|eng| eng.page_count(&dst).ok())
        .map(|n| n as i32);

    let (_, iso) = utc_date_and_iso();
    let meta_path = folder.join("资料信息.json");
    if let Ok(bytes) = fs::read(&meta_path) {
        if let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            v["pdfFile"] = serde_json::Value::String(pdf_name.clone());
            v["pdfHash"] = serde_json::Value::String(sha.clone());
            v["updatedAt"] = serde_json::Value::String(iso.clone());
            if let Some(n) = pages {
                v["pageCount"] = serde_json::Value::Number(n.into());
            }
            if let Ok(out) = serde_json::to_vec_pretty(&v) {
                let _ = fs::write(&meta_path, out);
            }
        }
    }

    let cols: HashSet<String> = table_columns(&conn)?.into_iter().collect();
    if cols.contains("pdf_hash") {
        let _ = conn.execute(
            "UPDATE papers SET pdf_file = ?1, pdf_hash = ?2 WHERE id = ?3",
            rusqlite::params![pdf_name, sha, uid],
        );
    } else {
        let _ = conn.execute(
            "UPDATE papers SET pdf_file = ?1 WHERE id = ?2",
            rusqlite::params![pdf_name, uid],
        );
    }
    if let Some(n) = pages {
        if cols.contains("page_count") {
            let _ = conn.execute(
                "UPDATE papers SET page_count = ?1 WHERE id = ?2",
                rusqlite::params![n, uid],
            );
        }
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("创建目录失败 {}: {e}", dst.display()))?;
    for entry in fs::read_dir(src)
        .map_err(|e| format!("读取目录失败 {}: {e}", src.display()))?
        .flatten()
    {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| format!("复制文件失败 {}: {e}", from.display()))?;
        }
    }
    Ok(())
}

fn move_dir(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目标父目录失败: {e}"))?;
    }
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    copy_dir_recursive(src, dst)?;
    fs::remove_dir_all(src).map_err(|e| format!("清理源目录失败: {e}"))?;
    Ok(())
}

pub fn move_to_trash(vault_root: &Path, uid: &str) -> Result<TrashItem, String> {
    let db_path = vault_root.join("papers.db");
    let mut conn = Connection::open(&db_path).map_err(|e| format!("打开 papers.db 失败: {e}"))?;
    let cols = table_columns(&conn)?;
    let col_list = cols
        .iter()
        .map(|c| format!("\"{}\"", c.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!("SELECT {col_list} FROM papers WHERE id = ?1");
    let row_map = conn
        .query_row(&sql, [uid], |r| {
            let mut m = serde_json::Map::new();
            for (i, col) in cols.iter().enumerate() {
                let v: SqlValue = r.get(i)?;
                m.insert(col.clone(), sql_to_json(v));
            }
            Ok(m)
        })
        .map_err(|e| format!("未找到要移入回收站的文献: {e}"))?;

    let title = row_map
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("未命名文献")
        .to_owned();
    let folder_name = row_map
        .get("folder")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned();
    let (_, deleted_at) = utc_date_and_iso();

    let trash_dir = vault_root.join(".trash").join(uid);
    if trash_dir.exists() {
        fs::remove_dir_all(&trash_dir).map_err(|e| format!("清理旧回收站目录失败: {e}"))?;
    }
    fs::create_dir_all(&trash_dir).map_err(|e| format!("创建回收站目录失败: {e}"))?;

    let src_folder = vault_root.join("论文").join(&folder_name);
    let dst_folder = trash_dir.join("paper_folder");
    let has_folder = !folder_name.is_empty() && src_folder.is_dir();
    if has_folder {
        move_dir(&src_folder, &dst_folder)?;
    }

    let meta = TrashMeta {
        uid: uid.to_owned(),
        title: title.clone(),
        folder_name: folder_name.clone(),
        deleted_at: deleted_at.clone(),
        db_row: row_map,
    };
    let meta_bytes =
        serde_json::to_vec_pretty(&meta).map_err(|e| format!("序列化回收站元数据失败: {e}"))?;
    let mut f = fs::File::create(trash_dir.join("trash-meta.json"))
        .map_err(|e| format!("写入回收站元数据失败: {e}"))?;
    f.write_all(&meta_bytes)
        .and_then(|_| f.sync_all())
        .map_err(|e| format!("刷盘回收站元数据失败: {e}"))?;

    let tx = conn
        .transaction()
        .map_err(|e| format!("开启事务失败: {e}"))?;
    tx.execute("DELETE FROM papers WHERE id = ?1", [uid])
        .map_err(|e| format!("删除数据库记录失败: {e}"))?;
    tx.commit().map_err(|e| format!("提交事务失败: {e}"))?;

    Ok(TrashItem {
        uid: uid.to_owned(),
        title,
        folder_name,
        deleted_at,
        has_folder,
    })
}

pub fn list_trash(vault_root: &Path) -> Vec<TrashItem> {
    let dir = vault_root.join(".trash");
    let Ok(rd) = fs::read_dir(dir) else {
        return vec![];
    };
    let mut items = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let meta_path = p.join("trash-meta.json");
        if let Ok(bytes) = fs::read(meta_path) {
            if let Ok(meta) = serde_json::from_slice::<TrashMeta>(&bytes) {
                items.push(TrashItem {
                    uid: meta.uid,
                    title: meta.title,
                    folder_name: meta.folder_name,
                    deleted_at: meta.deleted_at,
                    has_folder: p.join("paper_folder").is_dir(),
                });
            }
        }
    }
    items.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at));
    items
}

pub fn restore_from_trash(vault_root: &Path, uid: &str) -> Result<String, String> {
    let trash_dir = vault_root.join(".trash").join(uid);
    let meta_bytes = fs::read(trash_dir.join("trash-meta.json"))
        .map_err(|e| format!("读取回收站元数据失败: {e}"))?;
    let mut meta: TrashMeta =
        serde_json::from_slice(&meta_bytes).map_err(|e| format!("解析回收站元数据失败: {e}"))?;

    let papers_dir = vault_root.join("论文");
    fs::create_dir_all(&papers_dir).map_err(|e| format!("创建论文目录失败: {e}"))?;

    let src_folder = trash_dir.join("paper_folder");
    let mut target_name = meta.folder_name.clone();
    if src_folder.is_dir() {
        if target_name.is_empty() || papers_dir.join(&target_name).exists() {
            target_name = safe_folder_name(&meta.title, &papers_dir);
        }
        let dst_folder = papers_dir.join(&target_name);
        move_dir(&src_folder, &dst_folder)?;
        if target_name != meta.folder_name {
            meta.db_row.insert(
                "folder".into(),
                serde_json::Value::String(target_name.clone()),
            );
            let info_path = dst_folder.join("资料信息.json");
            if let Ok(b) = fs::read(&info_path) {
                if let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(&b) {
                    v["folder"] = serde_json::Value::String(target_name.clone());
                    if let Ok(out) = serde_json::to_vec_pretty(&v) {
                        let _ = fs::write(info_path, out);
                    }
                }
            }
        }
    }

    let db_path = vault_root.join("papers.db");
    let conn = Connection::open(&db_path).map_err(|e| format!("打开 papers.db 失败: {e}"))?;
    insert_row_map(&conn, &meta.db_row)?;
    let _ = fs::remove_dir_all(&trash_dir);
    Ok(meta.title)
}

pub fn delete_record_keep_files(vault_root: &Path, uid: &str) -> Result<PathBuf, String> {
    let trash_dir = vault_root.join(".trash").join(uid);
    let meta_bytes = fs::read(trash_dir.join("trash-meta.json"))
        .map_err(|e| format!("读取回收站元数据失败: {e}"))?;
    let meta: TrashMeta =
        serde_json::from_slice(&meta_bytes).map_err(|e| format!("解析回收站元数据失败: {e}"))?;

    let kept_root = vault_root.join("已保留文件");
    fs::create_dir_all(&kept_root).map_err(|e| format!("创建已保留文件目录失败: {e}"))?;
    let mut name = if meta.folder_name.is_empty() {
        safe_folder_name(&meta.title, &kept_root)
    } else if kept_root.join(&meta.folder_name).exists() {
        safe_folder_name(&meta.folder_name, &kept_root)
    } else {
        meta.folder_name.clone()
    };
    if name.is_empty() {
        name = uid.to_owned();
    }
    let dst = kept_root.join(&name);
    let src_folder = trash_dir.join("paper_folder");
    if src_folder.is_dir() {
        move_dir(&src_folder, &dst)?;
    }
    fs::remove_dir_all(&trash_dir).map_err(|e| format!("清理回收站条目失败: {e}"))?;
    Ok(dst)
}

pub fn purge_from_trash(vault_root: &Path, uid: &str) -> Result<(), String> {
    let trash_dir = vault_root.join(".trash").join(uid);
    if trash_dir.exists() {
        fs::remove_dir_all(&trash_dir).map_err(|e| format!("彻底删除失败: {e}"))?;
    }
    Ok(())
}

impl Shelf {
    pub(super) fn reload_library(&mut self) {
        let old_uids: Vec<String> = self.papers.iter().map(|p| p.uid.clone()).collect();
        let map_uid = |id: usize| old_uids.get(id).cloned();
        let active_uid = self.active.and_then(&map_uid);
        let right_uid = self.right.and_then(&map_uid);
        let focus_uid = map_uid(self.focus);
        let selected_uid = self.selected.and_then(&map_uid);
        let tab_uids: Vec<String> = self.tabs.iter().filter_map(|&i| map_uid(i)).collect();
        let pin_uids: HashSet<String> = self.pins.iter().filter_map(|&i| map_uid(i)).collect();
        let lock_uids: HashSet<String> = self.locks.iter().filter_map(|&i| map_uid(i)).collect();
        let recent_uids: Vec<String> = self.recent.iter().filter_map(|&i| map_uid(i)).collect();
        let chosen_uids: HashSet<String> = self
            .list
            .chosen
            .iter()
            .filter_map(|&i| map_uid(i))
            .collect();
        let old_views: HashMap<String, View> = self
            .views
            .drain()
            .filter_map(|(i, v)| map_uid(i).map(|u| (u, v)))
            .collect();
        let current_branch = self
            .filter
            .checked_sub(6)
            .and_then(|i| self.topics.get(i).cloned());

        match library::read() {
            Ok(papers) => self.papers = papers,
            Err(e) => {
                self.error = format!("重新加载文献库失败：{e}");
                return;
            }
        }

        let uid_to_id: HashMap<String, usize> = self
            .papers
            .iter()
            .enumerate()
            .map(|(i, p)| (p.uid.clone(), i))
            .collect();

        let mut counts = HashMap::new();
        for p in &self.papers {
            for t in &p.topics {
                *counts.entry(t.clone()).or_insert(0usize) += 1;
            }
        }
        let mut counts: Vec<_> = counts.into_iter().collect();
        counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut topics: Vec<String> = counts.into_iter().map(|(s, _)| s).collect();
        for b in &self.history.custom_branches {
            if !topics.iter().any(|t| t == b) {
                topics.push(b.clone());
            }
        }
        self.topics = topics;
        self.connector.sync_topics(&self.topics);
        if let Some(b) = current_branch {
            self.filter = self
                .topics
                .iter()
                .position(|t| t == &b)
                .map(|i| i + 6)
                .unwrap_or(0);
        }
        self.keywords = filter::collect_keywords(&self.papers);
        self.translated_ids = self
            .papers
            .iter()
            .enumerate()
            .filter(|(_, p)| p.path(1).is_some() || p.path(2).is_some())
            .map(|(i, _)| i)
            .collect();
        self.trash_items = list_trash(&library::root());
        self.meta.cache = self
            .papers
            .iter()
            .filter_map(|p| {
                let m = metadata::load_paper_meta_from_dir(&p.folder);
                (!m.is_empty()).then(|| (p.uid.clone(), m))
            })
            .collect();
        self.meta
            .rebuild_hits_cache(self.tools.prefs.ranking_year_mode);
        self.modes.clear();
        self.detail_cache = None;
        self.closed.clear();

        self.tabs = tab_uids
            .into_iter()
            .filter_map(|u| uid_to_id.get(&u).copied())
            .collect();
        self.pins = pin_uids
            .into_iter()
            .filter_map(|u| uid_to_id.get(&u).copied())
            .collect();
        self.locks = lock_uids
            .into_iter()
            .filter_map(|u| uid_to_id.get(&u).copied())
            .collect();
        self.recent = recent_uids
            .into_iter()
            .filter_map(|u| uid_to_id.get(&u).copied())
            .collect();
        self.list.chosen = chosen_uids
            .into_iter()
            .filter_map(|u| uid_to_id.get(&u).copied())
            .collect();
        self.list.anchor = None;
        self.selected = selected_uid.and_then(|u| uid_to_id.get(&u).copied());
        self.active = active_uid.and_then(|u| uid_to_id.get(&u).copied());
        self.right = right_uid.and_then(|u| uid_to_id.get(&u).copied());
        self.focus = focus_uid
            .and_then(|u| uid_to_id.get(&u).copied())
            .or(self.active)
            .unwrap_or(0);
        for (u, v) in old_views {
            if let Some(&id) = uid_to_id.get(&u) {
                self.views.insert(id, v);
            } else {
                v.cancel();
            }
        }
    }

    pub(super) fn import_paths(&mut self, paths: Vec<PathBuf>, from_dir: bool, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        self.menu = None;
        self.status_popup = None;
        cx.spawn(async move |this, cx| {
            let vault_root = library::root();
            let (tx, rx) = async_channel::bounded(1);
            std::thread::spawn(move || {
                let cands = scan_candidates(&vault_root, &paths, from_dir);
                let _ = tx.send_blocking(cands);
            });
            if let Ok(cands) = rx.recv().await {
                let _ = this.update(cx, |s, cx| {
                    if cands.is_empty() {
                        s.error = "拖入或所选路径中未找到 PDF 文件".into();
                    } else {
                        let dup_n = cands.iter().filter(|c| c.duplicate.is_some()).count();
                        let sel_n = cands.iter().filter(|c| c.selected).count();
                        s.import_dialog = Some(ImportDialog {
                            mode: ImportMode::Copy,
                            map_subfolders: from_dir,
                            from_directory: from_dir,
                            candidates: cands,
                            running: false,
                            message: if dup_n > 0 {
                                format!(
                                    "共发现 {} 篇 PDF（默认勾选 {sel_n} 篇；{dup_n} 篇疑似重复已默认跳过，绝不自动合并）",
                                    sel_n + dup_n
                                )
                            } else {
                                format!("共发现 {sel_n} 篇 PDF，默认以复制模式导入")
                            },
                        });
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn prompt_import(&mut self, from_dir: bool, cx: &mut Context<Self>) {
        self.menu = None;
        self.status_popup = None;
        let f = cx.prompt_for_paths(PathPromptOptions {
            files: !from_dir,
            directories: from_dir,
            multiple: !from_dir,
            prompt: Some(
                if from_dir {
                    "选择要扫描导入的目录"
                } else {
                    "选择要导入的 PDF 文件"
                }
                .into(),
            ),
        });
        cx.spawn(async move |this, cx| {
            let paths = match f.await {
                Ok(Ok(Some(paths))) if !paths.is_empty() => paths,
                _ => return,
            };
            let _ = this.update(cx, |s, cx| {
                s.import_paths(paths, from_dir, cx);
            });
        })
        .detach();
    }

    pub(super) fn execute_import(&mut self, cx: &mut Context<Self>) {
        let Some(dlg) = &mut self.import_dialog else {
            return;
        };
        if dlg.running {
            return;
        }
        let chosen: Vec<ImportCandidate> = dlg
            .candidates
            .iter()
            .filter(|c| c.selected)
            .cloned()
            .collect();
        if chosen.is_empty() {
            dlg.message = "请至少勾选 1 篇要导入的 PDF".into();
            return;
        }
        let mode = dlg.mode;
        let map_sub = dlg.map_subfolders;
        dlg.running = true;
        dlg.message = format!("正在导入 {} 篇论文…", chosen.len());

        let vault_root = library::root();
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let mut engine = pdf::Engine::new().ok();
            let mut ok = 0usize;
            let mut errs = Vec::new();
            for cand in &chosen {
                let topic = if map_sub {
                    cand.suggested_topic.as_deref()
                } else {
                    None
                };
                match import_one_paper(&vault_root, cand, mode, topic, engine.as_mut()) {
                    Ok(_) => ok += 1,
                    Err(e) => errs.push(format!("{}: {e}", cand.title)),
                }
            }
            let _ = tx.send_blocking((ok, errs));
        });

        cx.spawn(async move |this, cx| {
            if let Ok((ok, errs)) = rx.recv().await {
                let _ = this.update(cx, |s, cx| {
                    s.import_dialog = None;
                    s.reload_library();
                    s.error = if errs.is_empty() {
                        format!(
                            "已导入 {ok} 篇文献（{}模式）",
                            if mode == ImportMode::Move { "移动" } else { "复制" }
                        )
                    } else {
                        format!("导入完成：成功 {ok} 篇，失败 {} 篇（{}）", errs.len(), errs[0])
                    };
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn prompt_reconnect_pdf(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(p) = self.papers.get(id) else {
            return;
        };
        let uid = p.uid.clone();
        let title = p.title.clone();
        let f = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(format!("为「{}」选择原文 PDF", short(&title, 28)).into()),
        });
        cx.spawn(async move |this, cx| {
            let src = match f.await {
                Ok(Ok(Some(paths))) if !paths.is_empty() => paths[0].clone(),
                _ => return,
            };
            let vault_root = library::root();
            let (tx, rx) = async_channel::bounded(1);
            std::thread::spawn(move || {
                let mut engine = pdf::Engine::new().ok();
                let res = reconnect_missing_pdf(
                    &vault_root,
                    &uid,
                    &src,
                    ImportMode::Copy,
                    engine.as_mut(),
                );
                let _ = tx.send_blocking(res);
            });
            if let Ok(res) = rx.recv().await {
                let _ = this.update(cx, |s, cx| {
                    match res {
                        Ok(()) => {
                            s.reload_library();
                            s.error = format!("已重连原文 PDF：{}", short(&title, 28));
                        }
                        Err(e) => s.error = format!("重连原文失败：{e}"),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn trash_papers(&mut self, ids: Vec<usize>) {
        let vault_root = library::root();
        let mut ok = 0usize;
        let mut first_err = None;
        let uids: Vec<String> = ids
            .into_iter()
            .filter_map(|id| self.papers.get(id).map(|p| p.uid.clone()))
            .collect();
        for uid in uids {
            match move_to_trash(&vault_root, &uid) {
                Ok(_) => ok += 1,
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
            }
        }
        self.reload_library();
        self.error = match first_err {
            None => format!("已移入回收站（{ok} 篇），可随时恢复"),
            Some(e) => format!("移入回收站：成功 {ok} 篇，失败原因：{e}"),
        };
    }

    pub(super) fn import_dialog_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(dlg) = &self.import_dialog else {
            return div().into_any_element();
        };
        let mut list = col()
            .id("import-cand-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_1();
        for (idx, c) in dlg.candidates.iter().enumerate() {
            let badge = match &c.duplicate {
                Some(DuplicateKind::ExactHash(t)) => {
                    Some(format!("重复(同SHA-256)：{}", short(t, 24)))
                }
                Some(DuplicateKind::SimilarTitle(t)) => {
                    Some(format!("疑似重名：{}", short(t, 24)))
                }
                None => None,
            };
            list = list.child(
                row()
                    .id(("import-item", idx))
                    .px_3()
                    .py_2()
                    .gap_2()
                    .rounded_md()
                    .cursor_pointer()
                    .when(c.selected, |d| d.bg(theme::color(SOFT)))
                    .when(!c.selected, |d| d.hover(|d| d.bg(theme::color(BG))))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if let Some(d) = &mut s.import_dialog {
                            if let Some(item) = d.candidates.get_mut(idx) {
                                item.selected = !item.selected;
                            }
                        }
                        cx.notify();
                    }))
                    .child(div().w(px(20.)).child(if c.selected { "☑" } else { "☐" }))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(c.title.clone()),
                            )
                            .when_some(
                                if dlg.map_subfolders {
                                    c.suggested_topic.clone()
                                } else {
                                    None
                                },
                                |d, topic| d.child(muted(format!("映射专题：{topic}"))),
                            )
                            .when_some(badge, |d, b| {
                                d.child(
                                    div()
                                        .text_size(theme::font(-1.))
                                        .text_color(theme::color(0xc2410c))
                                        .child(b),
                                )
                            }),
                    ),
            );
        }

        let card = col()
            .w(px(660.))
            .h(px(500.))
            .bg(theme::surface())
            .border_1()
            .border_color(theme::color(LINE))
            .rounded_lg()
            .shadow_lg()
            .p_4()
            .gap_3()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .text_size(theme::font(3.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(if dlg.from_directory {
                                "从目录导入 PDF"
                            } else {
                                "导入 PDF 文件"
                            }),
                    )
                    .child(button(cx, "import-cancel", "取消", false, |s, _| {
                        s.import_dialog = None;
                    })),
            )
            .child(
                row()
                    .gap_2()
                    .flex_wrap()
                    .child(muted("导入方式："))
                    .child(button(
                        cx,
                        "import-mode-copy",
                        "复制（默认，保留源文件）",
                        dlg.mode == ImportMode::Copy,
                        |s, _| {
                            if let Some(d) = &mut s.import_dialog {
                                d.mode = ImportMode::Copy;
                            }
                        },
                    ))
                    .child(button(
                        cx,
                        "import-mode-move",
                        "移动（校验哈希后删源文件）",
                        dlg.mode == ImportMode::Move,
                        |s, _| {
                            if let Some(d) = &mut s.import_dialog {
                                d.mode = ImportMode::Move;
                            }
                        },
                    ))
                    .when(dlg.from_directory, |d| {
                        d.child(button(
                            cx,
                            "import-map-sub",
                            if dlg.map_subfolders {
                                "✓ 按子目录映射专题"
                            } else {
                                "按子目录映射专题"
                            },
                            dlg.map_subfolders,
                            |s, _| {
                                if let Some(d) = &mut s.import_dialog {
                                    d.map_subfolders = !d.map_subfolders;
                                }
                            },
                        ))
                    }),
            )
            .child(muted(dlg.message.clone()))
            .child(list)
            .child(
                row()
                    .justify_between()
                    .child(muted(format!(
                        "已选 {} / {} 篇",
                        dlg.candidates.iter().filter(|c| c.selected).count(),
                        dlg.candidates.len()
                    )))
                    .child(button(
                        cx,
                        "import-confirm",
                        if dlg.running { "导入中…" } else { "开始导入" },
                        true,
                        |s, cx| s.execute_import(cx),
                    )),
            );

        div()
            .id("import-backdrop")
            .absolute()
            .inset_0()
            .bg(rgba(0x0f172a55))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    if s.import_dialog.as_ref().is_none_or(|d| !d.running) {
                        s.import_dialog = None;
                        s.keyboard.focus(w);
                        cx.notify();
                    }
                }),
            )
            .child(card)
            .into_any_element()
    }

    pub(super) fn trash_body(&self, cx: &mut Context<Self>) -> Div {
        let mut body = col().flex_1().min_w_0().h_full().px_6().pt_5().gap_3();
        body = body.child(
            row()
                .justify_between()
                .child(
                    row()
                        .gap_3()
                        .child(
                            div()
                                .text_size(theme::font(7.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("回收站"),
                        )
                        .child(muted(format!("{} 篇", self.trash_items.len()))),
                )
                .child(button(cx, "trash-back", "返回文献库", false, |s, _| {
                    s.trash_view = false;
                    s.trash_confirm = None;
                })),
        );
        body = body.child(muted(
            "回收站中的文献支持完整恢复；“仅删记录”会把原文件夹移至 PaperShelf\\已保留文件\\；“彻底删除”需二次确认。",
        ));

        if self.trash_items.is_empty() {
            return body.child(div().py_6().child(muted("回收站为空")));
        }

        let mut list = col()
            .id("trash-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_2();
        for (i, item) in self.trash_items.iter().enumerate() {
            let uid_restore = item.uid.clone();
            let uid_keep = item.uid.clone();
            let uid_purge = item.uid.clone();
            let confirming = self.trash_confirm.as_deref() == Some(item.uid.as_str());
            list = list.child(
                row()
                    .id(("trash-row", i))
                    .p_3()
                    .gap_3()
                    .bg(theme::color(BG))
                    .border_1()
                    .border_color(theme::color(LINE))
                    .rounded_md()
                    .justify_between()
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(theme::font(1.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .truncate()
                                    .child(item.title.clone()),
                            )
                            .child(muted(format!(
                                "删除时间：{} · 目录：{}{}",
                                item.deleted_at.replace('T', " "),
                                item.folder_name,
                                if item.has_folder { "" } else { "（无本地文件）" }
                            ))),
                    )
                    .child(
                        row()
                            .gap_2()
                            .child(button(
                                cx,
                                ("trash-restore", i),
                                "恢复",
                                true,
                                move |s, _| {
                                    s.trash_confirm = None;
                                    match restore_from_trash(&library::root(), &uid_restore) {
                                        Ok(t) => {
                                            s.reload_library();
                                            s.error = format!("已恢复文献：{}", short(&t, 28));
                                        }
                                        Err(e) => s.error = format!("恢复失败：{e}"),
                                    }
                                },
                            ))
                            .child(button(
                                cx,
                                ("trash-keep", i),
                                "仅删记录",
                                false,
                                move |s, _| {
                                    s.trash_confirm = None;
                                    match delete_record_keep_files(&library::root(), &uid_keep) {
                                        Ok(p) => {
                                            s.trash_items = list_trash(&library::root());
                                            s.error = format!(
                                                "已删除记录，文件已保留到 {}",
                                                p.display()
                                            );
                                        }
                                        Err(e) => s.error = format!("操作失败：{e}"),
                                    }
                                },
                            ))
                            .child(button(
                                cx,
                                ("trash-purge", i),
                                if confirming {
                                    "再次点击彻底删除"
                                } else {
                                    "彻底删除"
                                },
                                confirming,
                                move |s, _| {
                                    if s.trash_confirm.as_deref() == Some(uid_purge.as_str()) {
                                        s.trash_confirm = None;
                                        match purge_from_trash(&library::root(), &uid_purge) {
                                            Ok(()) => {
                                                s.trash_items = list_trash(&library::root());
                                                s.error = "已彻底删除该文献".into();
                                            }
                                            Err(e) => s.error = format!("彻底删除失败：{e}"),
                                        }
                                    } else {
                                        s.trash_confirm = Some(uid_purge.clone());
                                    }
                                },
                            )),
                    ),
            );
        }
        body.child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DuplicateKind, ImportMode, delete_record_keep_files, import_one_paper, list_trash,
        move_to_trash, purge_from_trash, reconnect_missing_pdf, restore_from_trash,
        safe_folder_name, scan_candidates, sha256_bytes,
    };
    use rusqlite::Connection;
    use std::fs;
    use std::path::PathBuf;

    fn make_temp_vault(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ps-v091d-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(dir.join("论文")).unwrap();
        let conn = Connection::open(dir.join("papers.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE papers (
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
        )
        .unwrap();
        dir
    }

    #[test]
    fn sha256_known_vector() {
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn folder_name_sanitizes_and_disambiguates() {
        let dir = make_temp_vault("fname");
        let papers_dir = dir.join("论文");
        let first = safe_folder_name("2024_01_Neural Speech Decoding!", &papers_dir);
        assert_eq!(first, "Neural Speech Decoding");
        fs::create_dir_all(papers_dir.join(&first)).unwrap();
        let second = safe_folder_name("[12] Neural Speech Decoding", &papers_dir);
        assert_eq!(second, "Neural Speech Decoding (2)");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_duplicate_reconnect_and_trash_recovery_drill() {
        let vault = make_temp_vault("drill");
        let inbox = vault.join("_inbox");
        fs::create_dir_all(inbox.join("BCI")).unwrap();

        let p1 = inbox.join("BCI").join("01_Alpha_Decoding.pdf");
        let p2 = inbox.join("Beta_Attention.pdf");
        fs::write(&p1, b"%PDF-1.4 alpha-content-1").unwrap();
        fs::write(&p2, b"%PDF-1.4 beta-content-2").unwrap();

        // 1. Directory scan with subfolder topic mapping
        let cands = scan_candidates(&vault, &[inbox.clone()], true);
        assert_eq!(cands.len(), 2);
        let alpha = cands.iter().find(|c| c.title.contains("Alpha")).unwrap();
        assert_eq!(alpha.suggested_topic.as_deref(), Some("BCI"));
        assert!(alpha.duplicate.is_none());
        assert!(alpha.selected);

        // 2. Copy import preserves source
        let uid1 = import_one_paper(
            &vault,
            alpha,
            ImportMode::Copy,
            alpha.suggested_topic.as_deref(),
            None,
        )
        .unwrap();
        assert!(p1.exists(), "Copy mode must keep source file");

        // 3. Move import deletes source after SHA-256 verification
        let beta = cands.iter().find(|c| c.title.contains("Beta")).unwrap();
        let uid2 = import_one_paper(&vault, beta, ImportMode::Move, None, None).unwrap();
        assert!(!p2.exists(), "Move mode must delete source after hash verify");

        // 4. Duplicate detection: exact hash & similar title default to skipped, never auto-merged
        let dup_hash = inbox.join("Renamed_Same_Bytes.pdf");
        fs::write(&dup_hash, b"%PDF-1.4 alpha-content-1").unwrap();
        let dup_title = inbox.join("Alpha Decoding.pdf");
        fs::write(&dup_title, b"%PDF-1.4 different-bytes-999").unwrap();
        let re_scan = scan_candidates(&vault, &[dup_hash, dup_title], false);
        assert_eq!(re_scan.len(), 2);
        assert!(re_scan.iter().all(|c| !c.selected));
        assert!(re_scan
            .iter()
            .any(|c| matches!(c.duplicate, Some(DuplicateKind::ExactHash(_)))));
        assert!(re_scan
            .iter()
            .any(|c| matches!(c.duplicate, Some(DuplicateKind::SimilarTitle(_)))));

        // 5. Missing file reconnect
        let conn = Connection::open(vault.join("papers.db")).unwrap();
        let folder1: String = conn
            .query_row("SELECT folder FROM papers WHERE id = ?1", [&uid1], |r| r.get(0))
            .unwrap();
        let pdf1 = vault.join("论文").join(&folder1).join("原文.pdf");
        fs::remove_file(&pdf1).unwrap();
        assert!(!pdf1.exists());
        let replacement = inbox.join("recovered.pdf");
        fs::write(&replacement, b"%PDF-1.4 recovered-bytes").unwrap();
        reconnect_missing_pdf(&vault, &uid1, &replacement, ImportMode::Copy, None).unwrap();
        assert!(pdf1.exists());
        assert_eq!(fs::read(&pdf1).unwrap(), b"%PDF-1.4 recovered-bytes");
        drop(conn);

        // 6. Trash -> Restore drill
        let trashed = move_to_trash(&vault, &uid1).unwrap();
        assert_eq!(trashed.uid, uid1);
        assert_eq!(list_trash(&vault).len(), 1);
        assert!(!vault.join("论文").join(&folder1).exists());

        let restored_title = restore_from_trash(&vault, &uid1).unwrap();
        assert!(restored_title.contains("Alpha"));
        assert!(list_trash(&vault).is_empty());
        assert!(vault.join("论文").join(&folder1).join("原文.pdf").exists());

        // 7. Trash -> Delete record keep files
        move_to_trash(&vault, &uid1).unwrap();
        let kept_path = delete_record_keep_files(&vault, &uid1).unwrap();
        assert!(kept_path.join("原文.pdf").exists());
        assert!(list_trash(&vault).is_empty());

        // 8. Trash -> Purge
        move_to_trash(&vault, &uid2).unwrap();
        assert_eq!(list_trash(&vault).len(), 1);
        purge_from_trash(&vault, &uid2).unwrap();
        assert!(list_trash(&vault).is_empty());

        let _ = fs::remove_dir_all(&vault);
    }
}
