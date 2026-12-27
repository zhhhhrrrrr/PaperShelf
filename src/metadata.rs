use super::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RankingYearMode {
    #[default]
    Latest,
    PublicationYear,
}

impl RankingYearMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Latest => "最新年份",
            Self::PublicationYear => "发表年份",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaperMeta {
    pub title: String,
    pub authors: Vec<String>,
    pub venue: String,
    pub year: Option<u16>,
    pub doi: String,
    pub arxiv_id: String,
    pub issn: String,
    pub eissn: String,
    pub citations: Option<u32>,
    pub citations_updated_at: u64,
    pub source: String,
    pub confidence: f32,
    pub manual_fields: Vec<String>,
}

impl PaperMeta {
    pub fn is_empty(&self) -> bool {
        self.authors.is_empty()
            && self.venue.trim().is_empty()
            && self.year.is_none()
            && self.doi.trim().is_empty()
            && self.arxiv_id.trim().is_empty()
            && self.issn.trim().is_empty()
            && self.citations.is_none()
    }

    pub fn is_manual(&self, field: &str) -> bool {
        self.manual_fields
            .iter()
            .any(|f| f.eq_ignore_ascii_case(field))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaFieldDiff {
    pub field: String,
    pub label: String,
    pub old_val: String,
    pub new_val: String,
    pub protected: bool,
}

#[derive(Clone, Debug)]
pub struct MetaCandidate {
    pub paper_id: usize,
    pub paper_uid: String,
    pub paper_title: String,
    pub source: String,
    pub confidence: f32,
    pub high_confidence: bool,
    pub proposed: PaperMeta,
    pub diffs: Vec<MetaFieldDiff>,
}

#[derive(Clone, Debug)]
pub struct MetadataUndoSnapshot {
    pub paper_uid: String,
    pub paper_title: String,
    pub json_path: PathBuf,
    pub previous_json: String,
    pub previous_meta: PaperMeta,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RankingEntry {
    pub issn: String,
    pub eissn: String,
    pub canonical_name: String,
    pub aliases: Vec<String>,
    pub rank: String,
    pub impact_factor: Option<f32>,
    pub discipline: String,
    pub sub_category: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RankingTable {
    pub id: String,
    pub source: String,
    pub version: String,
    pub year: u16,
    pub discipline: String,
    pub entries: Vec<RankingEntry>,
    pub imported_at: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RankingStore {
    pub version: u32,
    pub tables: Vec<RankingTable>,
    pub fuzzy_memory: HashMap<String, String>,
}

impl Default for RankingStore {
    fn default() -> Self {
        Self {
            version: 1,
            tables: Vec::new(),
            fuzzy_memory: HashMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchKind {
    IssnExact,
    CanonicalExact,
    AliasOrMemory,
    FuzzyCandidate,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RankingHit {
    pub table_id: String,
    pub source: String,
    pub version: String,
    pub year: u16,
    pub discipline: String,
    pub rank: String,
    pub impact_factor: Option<f32>,
    pub sub_category: String,
    pub matched_name: String,
    pub match_kind: MatchKind,
    pub score: f32,
}

impl RankingHit {
    pub fn badge_text(&self) -> String {
        let mut s = if self.source.trim().is_empty() {
            self.rank.clone()
        } else if self.rank.to_lowercase().contains(&self.source.to_lowercase()) {
            self.rank.clone()
        } else {
            format!("{} {}", self.source, self.rank)
        };
        if let Some(if_val) = self.impact_factor {
            s.push_str(&format!(" · IF {:.1}", if_val));
        }
        if self.year > 0 {
            s.push_str(&format!(" ({})", self.year));
        }
        s
    }
}

#[derive(Clone, Debug)]
pub struct RankingImportPreview {
    pub table: RankingTable,
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
    pub sample_changes: Vec<String>,
    pub file_name: String,
}

pub enum MetaMsg {
    SingleDone(Result<MetaCandidate, String>),
    CitationDone {
        paper_id: usize,
        paper_uid: String,
        result: Result<u32, String>,
    },
    BatchStep {
        done: usize,
        total: usize,
        label: String,
        candidate: Option<MetaCandidate>,
    },
    BatchFinished {
        total: usize,
        found: usize,
        cancelled: bool,
    },
}

pub struct MetaState {
    pub cache: HashMap<String, PaperMeta>,
    pub store: RankingStore,
    pub hits_cache: HashMap<String, Vec<RankingHit>>,
    pub modal_open: bool,
    pub modal_tab: usize,
    pub pending_import: Option<RankingImportPreview>,
    pub pending_candidate: Option<MetaCandidate>,
    pub batch_candidates: Vec<MetaCandidate>,
    pub batch_running: bool,
    pub batch_paused: Arc<AtomicBool>,
    pub batch_cancel: Arc<AtomicBool>,
    pub batch_progress: (usize, usize, String),
    pub single_running: bool,
    pub undo_stack: Vec<MetadataUndoSnapshot>,
    pub status: String,
    pub tx: async_channel::Sender<MetaMsg>,
    pub rx: async_channel::Receiver<MetaMsg>,
}

impl MetaState {
    pub fn new(papers: &[Paper]) -> Self {
        let (tx, rx) = async_channel::unbounded();
        let store = load_ranking_store(&rankings_path());
        let cache = load_library_meta_cache(papers);
        let mut s = Self {
            cache,
            store,
            hits_cache: HashMap::new(),
            modal_open: false,
            modal_tab: 0,
            pending_import: None,
            pending_candidate: None,
            batch_candidates: Vec::new(),
            batch_running: false,
            batch_paused: Arc::new(AtomicBool::new(false)),
            batch_cancel: Arc::new(AtomicBool::new(false)),
            batch_progress: (0, 0, String::new()),
            single_running: false,
            undo_stack: Vec::new(),
            status: String::new(),
            tx,
            rx,
        };
        s.rebuild_hits_cache(RankingYearMode::Latest);
        s
    }

    pub fn rebuild_hits_cache(&mut self, mode: RankingYearMode) {
        self.hits_cache.clear();
        if self.store.tables.is_empty() {
            return;
        }
        for (uid, m) in &self.cache {
            let hits = match_paper_rankings(&self.store, m, mode);
            if !hits.is_empty() {
                self.hits_cache.insert(uid.clone(), hits);
            }
        }
    }

    pub fn refresh_hits_for(&mut self, uid: &str, mode: RankingYearMode) {
        if self.store.tables.is_empty() {
            self.hits_cache.remove(uid);
            return;
        }
        if let Some(m) = self.cache.get(uid) {
            let hits = match_paper_rankings(&self.store, m, mode);
            if hits.is_empty() {
                self.hits_cache.remove(uid);
            } else {
                self.hits_cache.insert(uid.to_owned(), hits);
            }
        } else {
            self.hits_cache.remove(uid);
        }
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn rankings_path() -> PathBuf {
    translate::resources_dir().join("native").join("rankings-v1.json")
}

pub fn rankings_backup_path() -> PathBuf {
    translate::resources_dir()
        .join("native")
        .join("rankings-backup-v1.json")
}

pub fn load_ranking_store(path: &Path) -> RankingStore {
    let Ok(raw) = fs::read_to_string(path) else {
        return RankingStore::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_ranking_store(path: &Path, store: &RankingStore) -> Result<(), String> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).map_err(|e| format!("创建分级目录失败：{e}"))?;
    }
    let bytes = serde_json::to_vec_pretty(store).map_err(|e| format!("序列化分级目录失败：{e}"))?;
    markdown::write_atomic_file(path, &bytes)
}

pub fn load_paper_meta_from_dir(folder: &Path) -> PaperMeta {
    let p = folder.join("资料信息.json");
    let Ok(raw) = fs::read(&p) else {
        return PaperMeta::default();
    };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&raw) else {
        return PaperMeta::default();
    };
    if let Some(meta_v) = v.get("metadata") {
        if let Ok(m) = serde_json::from_value::<PaperMeta>(meta_v.clone()) {
            return m;
        }
    }
    PaperMeta::default()
}

pub fn load_library_meta_cache(papers: &[Paper]) -> HashMap<String, PaperMeta> {
    let mut map = HashMap::new();
    for p in papers {
        let m = load_paper_meta_from_dir(&p.folder);
        if !m.is_empty() {
            map.insert(p.uid.clone(), m);
        }
    }
    map
}

// ============================================================
// 1. Local Extraction (Title / DOI / arXiv / ISSN / Year)
// ============================================================

pub fn normalize_issn(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if clean.len() == 8 {
        format!("{}-{}", &clean[..4], &clean[4..])
    } else {
        String::new()
    }
}

pub fn extract_doi(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i + 7 < bytes.len() {
        if bytes[i] == b'1'
            && bytes[i + 1] == b'0'
            && bytes[i + 2] == b'.'
            && bytes[i + 3].is_ascii_digit()
        {
            if i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
                i += 1;
                continue;
            }
            let mut j = i + 3;
            let mut digits = 0usize;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                digits += 1;
                j += 1;
            }
            if digits >= 4 && digits <= 9 && j < bytes.len() && bytes[j] == b'/' {
                let mut k = j + 1;
                while k < bytes.len() {
                    let b = bytes[k];
                    if b.is_ascii_whitespace()
                        || matches!(b, b'"' | b'\'' | b'<' | b'>' | b']' | b')' | b'}')
                    {
                        break;
                    }
                    k += 1;
                }
                let cand = text[i..k]
                    .trim_end_matches(|c: char| matches!(c, '.' | ',' | ';' | ':' | ')' | ']'));
                if cand.len() > digits + 5 {
                    return Some(cand.to_owned());
                }
            }
        }
        i += 1;
    }
    None
}

pub fn extract_arxiv_id(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let bytes = lower.as_bytes();
    let needle = b"arxiv:";
    let mut pos = 0usize;
    while let Some(rel) = lower[pos..].find("arxiv:") {
        let start = pos + rel + needle.len();
        let rest = text[start..].trim_start();
        let end = rest
            .find(|c: char| {
                !(c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '/')
            })
            .unwrap_or(rest.len());
        let id = rest[..end].trim_end_matches('.');
        if id.len() >= 9 && id.chars().take(4).all(|c| c.is_ascii_digit()) && id.contains('.') {
            return Some(id.to_owned());
        }
        pos = start.min(bytes.len());
    }
    None
}

pub fn extract_issn(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i + 9 <= bytes.len() {
        let is_4 = bytes[i..i + 4].iter().all(|b| b.is_ascii_digit());
        let is_dash = bytes[i + 4] == b'-';
        let is_3 = bytes[i + 5..i + 8].iter().all(|b| b.is_ascii_digit());
        let is_last = bytes[i + 8].is_ascii_digit() || matches!(bytes[i + 8], b'X' | b'x');
        let left_ok = i == 0 || !bytes[i - 1].is_ascii_digit();
        let right_ok = i + 9 == bytes.len() || !bytes[i + 9].is_ascii_digit();
        if is_4 && is_dash && is_3 && is_last && left_ok && right_ok {
            return Some(normalize_issn(&text[i..i + 9]));
        }
        i += 1;
    }
    None
}

pub fn extract_year_from_text(text: &str) -> Option<u16> {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    let mut best: Option<u16> = None;
    while i + 4 <= bytes.len() {
        if bytes[i..i + 4].iter().all(|b| b.is_ascii_digit()) {
            let left_ok = i == 0 || !bytes[i - 1].is_ascii_digit();
            let right_ok = i + 4 == bytes.len() || !bytes[i + 4].is_ascii_digit();
            if left_ok && right_ok {
                if let Ok(y) = text[i..i + 4].parse::<u16>() {
                    if (1950..=2030).contains(&y) {
                        best = Some(best.map_or(y, |cur| cur.max(y)));
                    }
                }
            }
        }
        i += 1;
    }
    best
}

pub fn extract_local_from_text(text: &str, fallback_title: &str) -> PaperMeta {
    let mut m = PaperMeta::default();
    m.source = "local-pdf".into();
    if let Some(doi) = extract_doi(text) {
        m.doi = doi;
    }
    if let Some(ax) = extract_arxiv_id(text) {
        m.arxiv_id = ax;
    }
    if let Some(issn) = extract_issn(text) {
        m.issn = issn;
    }
    m.year = extract_year_from_text(text);
    let cand_title = text
        .lines()
        .map(|l| l.trim())
        .find(|l| {
            let len = l.chars().count();
            len >= 12
                && len <= 220
                && !l.to_lowercase().starts_with("arxiv:")
                && !l.to_lowercase().starts_with("doi:")
                && !l.to_lowercase().starts_with("http")
                && !l.to_lowercase().contains("proceedings of")
        })
        .map(|s| s.to_owned())
        .unwrap_or_else(|| fallback_title.to_owned());
    m.title = if fallback_title.trim().len() >= 8 {
        fallback_title.trim().to_owned()
    } else {
        cand_title
    };
    m.confidence = if !m.doi.is_empty() || !m.arxiv_id.is_empty() {
        0.92
    } else {
        0.65
    };
    m
}

pub fn extract_local_from_pdf(pdf_path: &Path, fallback_title: &str) -> PaperMeta {
    let mut sample_text = String::new();
    if let Ok(mut engine) = pdf::Engine::new() {
        if let Ok((pages, _)) = engine.extract_text_and_notes(pdf_path, true, false) {
            for p in pages.into_iter().take(2) {
                sample_text.push_str(&p);
                sample_text.push('\n');
            }
        }
    }
    extract_local_from_text(&sample_text, fallback_title)
}

// ============================================================
// 2. Online Academic Sources (Crossref / OpenAlex / DBLP / arXiv / PubMed)
// ============================================================

fn url_encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else if *b == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn title_similarity(a: &str, b: &str) -> f32 {
    let tok = |s: &str| -> HashSet<String> {
        s.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() >= 2)
            .map(|w| w.to_owned())
            .collect()
    };
    let sa = tok(a);
    let sb = tok(b);
    if sa.is_empty() || sb.is_empty() {
        return 0.0;
    }
    let inter = sa.intersection(&sb).count() as f32;
    let union = sa.union(&sb).count() as f32;
    if union <= 0.0 { 0.0 } else { inter / union }
}

pub fn parse_crossref_work(v: &serde_json::Value) -> Option<PaperMeta> {
    let msg = v.get("message")?;
    let item = if let Some(arr) = msg.get("items").and_then(|x| x.as_array()) {
        arr.first()?
    } else {
        msg
    };
    let mut m = PaperMeta::default();
    m.source = "Crossref".into();
    m.title = item["title"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    m.doi = item["DOI"].as_str().unwrap_or("").trim().to_owned();
    m.venue = item["container-title"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    if let Some(authors) = item["author"].as_array() {
        for a in authors.iter().take(12) {
            let given = a["given"].as_str().unwrap_or("").trim();
            let family = a["family"].as_str().unwrap_or("").trim();
            let full = format!("{given} {family}").trim().to_owned();
            if !full.is_empty() {
                m.authors.push(full);
            }
        }
    }
    m.year = item["published"]["date-parts"][0][0]
        .as_u64()
        .or_else(|| item["issued"]["date-parts"][0][0].as_u64())
        .map(|y| y as u16);
    if let Some(issns) = item["ISSN"].as_array() {
        if let Some(s) = issns.first().and_then(|x| x.as_str()) {
            m.issn = normalize_issn(s);
        }
        if let Some(s) = issns.get(1).and_then(|x| x.as_str()) {
            m.eissn = normalize_issn(s);
        }
    }
    m.citations = item["is-referenced-by-count"].as_u64().map(|c| c as u32);
    if m.citations.is_some() {
        m.citations_updated_at = now_unix();
    }
    if m.title.is_empty() && m.doi.is_empty() {
        None
    } else {
        Some(m)
    }
}

pub fn parse_openalex_work(v: &serde_json::Value) -> Option<PaperMeta> {
    let item = if let Some(arr) = v.get("results").and_then(|x| x.as_array()) {
        arr.first()?
    } else {
        v
    };
    let mut m = PaperMeta::default();
    m.source = "OpenAlex".into();
    m.title = item["display_name"]
        .as_str()
        .or_else(|| item["title"].as_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    let raw_doi = item["doi"].as_str().unwrap_or("").trim();
    m.doi = extract_doi(raw_doi).unwrap_or_else(|| raw_doi.to_owned());
    m.year = item["publication_year"].as_u64().map(|y| y as u16);
    m.citations = item["cited_by_count"].as_u64().map(|c| c as u32);
    if m.citations.is_some() {
        m.citations_updated_at = now_unix();
    }
    let src = &item["primary_location"]["source"];
    m.venue = src["display_name"].as_str().unwrap_or("").trim().to_owned();
    if let Some(issn) = src["issn_l"].as_str() {
        m.issn = normalize_issn(issn);
    }
    if let Some(arr) = src["issn"].as_array() {
        for s in arr.iter().filter_map(|x| x.as_str()) {
            let n = normalize_issn(s);
            if n.is_empty() {
                continue;
            }
            if m.issn.is_empty() {
                m.issn = n;
            } else if m.eissn.is_empty() && n != m.issn {
                m.eissn = n;
            }
        }
    }
    if let Some(auths) = item["authorships"].as_array() {
        for a in auths.iter().take(12) {
            if let Some(name) = a["author"]["display_name"].as_str() {
                let n = name.trim();
                if !n.is_empty() {
                    m.authors.push(n.to_owned());
                }
            }
        }
    }
    if m.title.is_empty() && m.doi.is_empty() {
        None
    } else {
        Some(m)
    }
}

pub fn parse_dblp_hit(v: &serde_json::Value) -> Option<PaperMeta> {
    let hit = v["result"]["hits"]["hit"].as_array()?.first()?;
    let info = &hit["info"];
    let mut m = PaperMeta::default();
    m.source = "DBLP".into();
    m.title = info["title"]
        .as_str()
        .unwrap_or("")
        .trim()
        .trim_end_matches('.')
        .to_owned();
    m.venue = info["venue"].as_str().unwrap_or("").trim().to_owned();
    m.doi = info["doi"].as_str().unwrap_or("").trim().to_owned();
    m.year = info["year"].as_str().and_then(|s| s.parse::<u16>().ok());
    if let Some(arr) = info["authors"]["author"].as_array() {
        for a in arr.iter().take(12) {
            let name = a["text"]
                .as_str()
                .or_else(|| a.as_str())
                .unwrap_or("")
                .trim();
            if !name.is_empty() {
                m.authors.push(name.to_owned());
            }
        }
    } else if let Some(single) = info["authors"]["author"]["text"]
        .as_str()
        .or_else(|| info["authors"]["author"].as_str())
    {
        if !single.trim().is_empty() {
            m.authors.push(single.trim().to_owned());
        }
    }
    if m.title.is_empty() { None } else { Some(m) }
}

fn xml_tag_text(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let s = xml.find(&open)?;
    let gt = xml[s..].find('>')? + s + 1;
    let e = xml[gt..].find(&close)? + gt;
    Some(
        xml[gt..e]
            .replace("&amp;", "&")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    )
}

pub fn parse_arxiv_atom(xml: &str) -> Option<PaperMeta> {
    let start = xml.find("<entry>")?;
    let end = xml[start..].find("</entry>")? + start;
    let entry = &xml[start..end];
    let mut m = PaperMeta::default();
    m.source = "arXiv".into();
    m.title = xml_tag_text(entry, "title").unwrap_or_default();
    if let Some(id_url) = xml_tag_text(entry, "id") {
        if let Some(id) = id_url.rsplit('/').next() {
            m.arxiv_id = id.trim().to_owned();
        }
    }
    if let Some(pub_str) = xml_tag_text(entry, "published") {
        m.year = pub_str.get(..4).and_then(|s| s.parse::<u16>().ok());
    }
    if let Some(doi) = xml_tag_text(entry, "arxiv:doi") {
        m.doi = doi;
    }
    m.venue = xml_tag_text(entry, "arxiv:journal_ref").unwrap_or_else(|| "arXiv".into());
    let mut rest = entry;
    while let Some(a_start) = rest.find("<author>") {
        let Some(a_end) = rest[a_start..].find("</author>") else {
            break;
        };
        let block = &rest[a_start..a_start + a_end];
        if let Some(name) = xml_tag_text(block, "name") {
            if !name.is_empty() && m.authors.len() < 12 {
                m.authors.push(name);
            }
        }
        rest = &rest[a_start + a_end + 9..];
    }
    if m.title.is_empty() { None } else { Some(m) }
}

pub fn parse_pubmed_summary(v: &serde_json::Value) -> Option<PaperMeta> {
    let result = v.get("result")?;
    let uid = result["uids"].as_array()?.first()?.as_str()?;
    let item = result.get(uid)?;
    let mut m = PaperMeta::default();
    m.source = "PubMed".into();
    m.title = item["title"]
        .as_str()
        .unwrap_or("")
        .trim()
        .trim_end_matches('.')
        .to_owned();
    m.venue = item["fulljournalname"]
        .as_str()
        .or_else(|| item["source"].as_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    if let Some(issn) = item["issn"].as_str() {
        m.issn = normalize_issn(issn);
    }
    if let Some(eissn) = item["essn"].as_str() {
        m.eissn = normalize_issn(eissn);
    }
    if let Some(pubdate) = item["pubdate"].as_str() {
        m.year = extract_year_from_text(pubdate);
    }
    if let Some(arr) = item["authors"].as_array() {
        for a in arr.iter().take(12) {
            if let Some(n) = a["name"].as_str() {
                if !n.trim().is_empty() {
                    m.authors.push(n.trim().to_owned());
                }
            }
        }
    }
    if let Some(ids) = item["articleids"].as_array() {
        for id in ids {
            if id["idtype"].as_str() == Some("doi") {
                if let Some(d) = id["value"].as_str() {
                    m.doi = d.trim().to_owned();
                }
            }
        }
    }
    if m.title.is_empty() { None } else { Some(m) }
}

fn query_online_sources_sync(local: &PaperMeta, title_hint: &str) -> Result<PaperMeta, String> {
    let query_title = if !title_hint.trim().is_empty() {
        title_hint.trim()
    } else {
        local.title.trim()
    };
    let mut best: Option<PaperMeta> = None;

    // 1. Crossref (DOI exact first, then bibliographic title)
    let cr_url = if !local.doi.trim().is_empty() {
        format!(
            "{}://{}/works/{}",
            "https",
            "api.crossref.org",
            url_encode_query(local.doi.trim())
        )
    } else {
        format!(
            "{}://{}/works?query.bibliographic={}&rows=2",
            "https",
            "api.crossref.org",
            url_encode_query(query_title)
        )
    };
    if let Ok(bytes) = translate::http_get_bytes(&cr_url) {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            if let Some(mut m) = parse_crossref_work(&v) {
                m.confidence = score_candidate(local, query_title, &m);
                best = Some(m);
            }
        }
    }

    // 2. OpenAlex (great for citations + ISSN + venue)
    let oa_url = if !local.doi.trim().is_empty() {
        format!(
            "{}://{}/works/{}://{}/{}",
            "https",
            "api.openalex.org",
            "https",
            "doi.org",
            url_encode_query(local.doi.trim())
        )
    } else {
        format!(
            "{}://{}/works?search={}&per-page=2",
            "https",
            "api.openalex.org",
            url_encode_query(query_title)
        )
    };
    if let Ok(bytes) = translate::http_get_bytes(&oa_url) {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            if let Some(mut m) = parse_openalex_work(&v) {
                m.confidence = score_candidate(local, query_title, &m);
                match &mut best {
                    Some(cur) => {
                        if cur.citations.is_none() {
                            cur.citations = m.citations;
                            cur.citations_updated_at = m.citations_updated_at;
                        }
                        if cur.issn.is_empty() {
                            cur.issn = m.issn.clone();
                        }
                        if cur.eissn.is_empty() {
                            cur.eissn = m.eissn.clone();
                        }
                        if m.confidence > cur.confidence + 0.08 {
                            best = Some(m);
                        }
                    }
                    None => best = Some(m),
                }
            }
        }
    }

    // 3. arXiv if arXiv ID exists or still low confidence
    if !local.arxiv_id.trim().is_empty()
        || best.as_ref().is_none_or(|b| b.confidence < 0.85)
    {
        let ax_url = if !local.arxiv_id.trim().is_empty() {
            format!(
                "{}://{}/api/query?id_list={}",
                "https",
                "export.arxiv.org",
                url_encode_query(local.arxiv_id.trim())
            )
        } else {
            format!(
                "{}://{}/api/query?search_query=ti:{}&max_results=1",
                "https",
                "export.arxiv.org",
                url_encode_query(query_title)
            )
        };
        if let Ok(bytes) = translate::http_get_bytes(&ax_url) {
            let xml = String::from_utf8_lossy(&bytes);
            if let Some(mut m) = parse_arxiv_atom(&xml) {
                m.confidence = score_candidate(local, query_title, &m);
                if best.as_ref().is_none_or(|b| m.confidence > b.confidence) {
                    best = Some(m);
                }
            }
        }
    }

    // 4. DBLP fallback when still < 0.85
    if best.as_ref().is_none_or(|b| b.confidence < 0.85) {
        let dblp_url = format!(
            "{}://{}/search/publ/api?q={}&format=json&h=2",
            "https",
            "dblp.org",
            url_encode_query(query_title)
        );
        if let Ok(bytes) = translate::http_get_bytes(&dblp_url) {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                if let Some(mut m) = parse_dblp_hit(&v) {
                    m.confidence = score_candidate(local, query_title, &m);
                    if best.as_ref().is_none_or(|b| m.confidence > b.confidence) {
                        best = Some(m);
                    }
                }
            }
        }
    }

    // 5. PubMed fallback when still < 0.85
    if best.as_ref().is_none_or(|b| b.confidence < 0.85) {
        let term = if !local.doi.trim().is_empty() {
            local.doi.trim()
        } else {
            query_title
        };
        let esearch = format!(
            "{}://{}/entrez/eutils/esearch.fcgi?db=pubmed&retmode=json&retmax=1&term={}",
            "https",
            "eutils.ncbi.nlm.nih.gov",
            url_encode_query(term)
        );
        if let Ok(bytes) = translate::http_get_bytes(&esearch) {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                if let Some(pmid) = v["esearchresult"]["idlist"]
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|x| x.as_str())
                {
                    let esum = format!(
                        "{}://{}/entrez/eutils/esummary.fcgi?db=pubmed&retmode=json&id={}",
                        "https", "eutils.ncbi.nlm.nih.gov", pmid
                    );
                    if let Ok(sb) = translate::http_get_bytes(&esum) {
                        if let Ok(sv) = serde_json::from_slice::<serde_json::Value>(&sb) {
                            if let Some(mut m) = parse_pubmed_summary(&sv) {
                                m.confidence = score_candidate(local, query_title, &m);
                                if best.as_ref().is_none_or(|b| m.confidence > b.confidence) {
                                    best = Some(m);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    best.ok_or_else(|| "联网 5 个学术源均未命中该文献，可保留本地提取结果".into())
}

pub fn score_candidate(local: &PaperMeta, title_hint: &str, cand: &PaperMeta) -> f32 {
    if !local.doi.trim().is_empty()
        && !cand.doi.trim().is_empty()
        && local.doi.trim().eq_ignore_ascii_case(cand.doi.trim())
    {
        return 0.98;
    }
    if !local.arxiv_id.trim().is_empty()
        && !cand.arxiv_id.trim().is_empty()
        && local
            .arxiv_id
            .trim()
            .eq_ignore_ascii_case(cand.arxiv_id.trim())
    {
        return 0.96;
    }
    let sim = title_similarity(title_hint, &cand.title);
    if sim >= 0.80 {
        (0.85 + (sim - 0.80) * 0.65).min(0.96)
    } else {
        sim * 0.9
    }
}

pub fn compute_meta_diff(existing: &PaperMeta, incoming: &PaperMeta) -> Vec<MetaFieldDiff> {
    let mut diffs = Vec::new();
    let mut push_field = |field: &str, label: &str, old_v: String, new_v: String| {
        let n = new_v.trim().to_owned();
        let o = old_v.trim().to_owned();
        if n.is_empty() || o == n {
            return;
        }
        diffs.push(MetaFieldDiff {
            field: field.into(),
            label: label.into(),
            old_val: o,
            new_val: n,
            protected: existing.is_manual(field),
        });
    };

    push_field(
        "authors",
        "作者",
        existing.authors.join(", "),
        incoming.authors.join(", "),
    );
    push_field("venue", "刊会", existing.venue.clone(), incoming.venue.clone());
    push_field(
        "year",
        "年份",
        existing.year.map(|y| y.to_string()).unwrap_or_default(),
        incoming.year.map(|y| y.to_string()).unwrap_or_default(),
    );
    push_field("doi", "DOI", existing.doi.clone(), incoming.doi.clone());
    push_field(
        "arxiv_id",
        "arXiv",
        existing.arxiv_id.clone(),
        incoming.arxiv_id.clone(),
    );
    push_field("issn", "ISSN", existing.issn.clone(), incoming.issn.clone());
    push_field(
        "eissn",
        "eISSN",
        existing.eissn.clone(),
        incoming.eissn.clone(),
    );
    push_field(
        "citations",
        "引用数",
        existing
            .citations
            .map(|c| c.to_string())
            .unwrap_or_default(),
        incoming
            .citations
            .map(|c| c.to_string())
            .unwrap_or_default(),
    );
    diffs
}

pub fn merge_meta_respecting_manual(
    existing: &PaperMeta,
    incoming: &PaperMeta,
    only_fill_empty: bool,
) -> PaperMeta {
    let mut out = existing.clone();
    if !existing.is_manual("authors")
        && !incoming.authors.is_empty()
        && (!only_fill_empty || existing.authors.is_empty())
    {
        out.authors = incoming.authors.clone();
    }
    if !existing.is_manual("venue")
        && !incoming.venue.trim().is_empty()
        && (!only_fill_empty || existing.venue.trim().is_empty())
    {
        out.venue = incoming.venue.trim().to_owned();
    }
    if !existing.is_manual("year")
        && incoming.year.is_some()
        && (!only_fill_empty || existing.year.is_none())
    {
        out.year = incoming.year;
    }
    if !existing.is_manual("doi")
        && !incoming.doi.trim().is_empty()
        && (!only_fill_empty || existing.doi.trim().is_empty())
    {
        out.doi = incoming.doi.trim().to_owned();
    }
    if !existing.is_manual("arxiv_id")
        && !incoming.arxiv_id.trim().is_empty()
        && (!only_fill_empty || existing.arxiv_id.trim().is_empty())
    {
        out.arxiv_id = incoming.arxiv_id.trim().to_owned();
    }
    if !existing.is_manual("issn")
        && !incoming.issn.trim().is_empty()
        && (!only_fill_empty || existing.issn.trim().is_empty())
    {
        out.issn = incoming.issn.trim().to_owned();
    }
    if !existing.is_manual("eissn")
        && !incoming.eissn.trim().is_empty()
        && (!only_fill_empty || existing.eissn.trim().is_empty())
    {
        out.eissn = incoming.eissn.trim().to_owned();
    }
    if !existing.is_manual("citations") && incoming.citations.is_some() {
        out.citations = incoming.citations;
        out.citations_updated_at = incoming.citations_updated_at.max(now_unix());
    }
    if !incoming.source.is_empty() {
        out.source = incoming.source.clone();
    }
    out.confidence = incoming.confidence;
    out
}

pub fn save_paper_meta_with_snapshot(
    paper_uid: &str,
    paper_title: &str,
    folder: &Path,
    new_meta: &PaperMeta,
) -> Result<MetadataUndoSnapshot, String> {
    let json_path = folder.join("资料信息.json");
    let previous_json = fs::read_to_string(&json_path).unwrap_or_else(|_| "{}".into());
    let mut root_val: serde_json::Value =
        serde_json::from_str(&previous_json).unwrap_or_else(|_| serde_json::json!({}));
    let previous_meta = root_val
        .get("metadata")
        .and_then(|v| serde_json::from_value::<PaperMeta>(v.clone()).ok())
        .unwrap_or_default();
    if let Some(obj) = root_val.as_object_mut() {
        obj.insert(
            "metadata".into(),
            serde_json::to_value(new_meta).map_err(|e| format!("序列化元数据失败：{e}"))?,
        );
    }
    let out_bytes =
        serde_json::to_vec_pretty(&root_val).map_err(|e| format!("序列化资料信息失败：{e}"))?;
    markdown::write_atomic_file(&json_path, &out_bytes)?;
    Ok(MetadataUndoSnapshot {
        paper_uid: paper_uid.into(),
        paper_title: paper_title.into(),
        json_path,
        previous_json,
        previous_meta,
    })
}

pub fn rollback_paper_meta(snap: &MetadataUndoSnapshot) -> Result<(), String> {
    markdown::write_atomic_file(&snap.json_path, snap.previous_json.as_bytes())
}

// ============================================================
// 3. Ranking Catalog Importers (JSON / CSV / XLSX / PDF)
// ============================================================

pub fn normalize_venue_name(raw: &str) -> String {
    let mut s = raw.to_lowercase();
    for (from, to) in [
        ("&", " and "),
        ("trans.", "transactions"),
        ("proc.", "proceedings"),
        ("int.", "international"),
        ("conf.", "conference"),
        ("j.", "journal"),
    ] {
        s = s.replace(from, to);
    }
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !matches!(*w, "the" | "of" | "on" | "in" | "for"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_csv_rows(raw: &str) -> Vec<Vec<String>> {
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let delim = if text.lines().next().is_some_and(|l| l.contains('\t') && !l.contains(',')) {
        '\t'
    } else {
        ','
    };
    let mut rows = Vec::new();
    let mut cur_row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' {
            in_quotes = true;
        } else if c == delim {
            cur_row.push(field.trim().to_owned());
            field.clear();
        } else if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            cur_row.push(field.trim().to_owned());
            field.clear();
            if cur_row.iter().any(|x| !x.is_empty()) {
                rows.push(std::mem::take(&mut cur_row));
            } else {
                cur_row.clear();
            }
        } else if c == '\n' {
            cur_row.push(field.trim().to_owned());
            field.clear();
            if cur_row.iter().any(|x| !x.is_empty()) {
                rows.push(std::mem::take(&mut cur_row));
            } else {
                cur_row.clear();
            }
        } else {
            field.push(c);
        }
    }
    if !field.is_empty() || !cur_row.is_empty() {
        cur_row.push(field.trim().to_owned());
        if cur_row.iter().any(|x| !x.is_empty()) {
            rows.push(cur_row);
        }
    }
    rows
}

fn infer_source_and_year(hint: &str) -> (String, u16) {
    let low = hint.to_lowercase();
    let source = if low.contains("ccf") {
        "CCF".into()
    } else if low.contains("cas") || low.contains("中科院") || low.contains("分区") {
        "中科院".into()
    } else if low.contains("jcr") {
        "JCR".into()
    } else if low.contains("sci") || low.contains("if") {
        "影响因子".into()
    } else {
        "自定义分级".into()
    };
    let year = extract_year_from_text(hint).unwrap_or(2025);
    (source, year)
}

fn rows_to_ranking_table(rows: &[Vec<String>], hint: &str) -> Result<RankingTable, String> {
    if rows.len() < 2 {
        return Err("分级表内容不足（至少需要表头与 1 条记录）".into());
    }
    let header: Vec<String> = rows[0].iter().map(|h| h.trim().to_lowercase()).collect();
    let find_col = |keys: &[&str]| -> Option<usize> {
        header
            .iter()
            .position(|h| keys.iter().any(|k| h == k || h.contains(k)))
    };
    let c_name = find_col(&["canonical_name", "journal", "venue", "title", "name", "刊名", "期刊", "会议"]);
    let c_issn = find_col(&["issn"]);
    let c_eissn = find_col(&["eissn", "e-issn"]);
    let c_alias = find_col(&["alias", "abbr", "short", "简称", "别名"]);
    let c_rank = find_col(&["rank", "tier", "quartile", "分区", "等级", "级别", "大类分区"]);
    let c_if = find_col(&["impact_factor", "jif", "影响因子", "if"]);
    let c_disc = find_col(&["discipline", "category", "大类", "学科", "领域"]);
    let c_sub = find_col(&["sub_category", "小类"]);

    if c_name.is_none() && c_issn.is_none() {
        return Err("未能识别期刊/会议名称列或 ISSN 列".into());
    }
    let (source, year) = infer_source_and_year(hint);
    let mut entries = Vec::new();
    for r in rows.iter().skip(1) {
        let get = |idx: Option<usize>| -> String {
            idx.and_then(|i| r.get(i)).map(|s| s.trim().to_owned()).unwrap_or_default()
        };
        let canonical_name = get(c_name);
        let issn = normalize_issn(&get(c_issn));
        let eissn = normalize_issn(&get(c_eissn));
        let rank = get(c_rank);
        let impact_factor = get(c_if).parse::<f32>().ok();
        if canonical_name.is_empty() && issn.is_empty() {
            continue;
        }
        if rank.is_empty() && impact_factor.is_none() {
            continue;
        }
        let aliases: Vec<String> = get(c_alias)
            .split([';', '|', '/'])
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        entries.push(RankingEntry {
            issn,
            eissn,
            canonical_name,
            aliases,
            rank,
            impact_factor,
            discipline: get(c_disc),
            sub_category: get(c_sub),
        });
    }
    if entries.is_empty() {
        return Err("分级表未解析出有效条目".into());
    }
    Ok(RankingTable {
        id: format!("{}-{}", source.to_lowercase(), year),
        source,
        version: year.to_string(),
        year,
        discipline: String::new(),
        entries,
        imported_at: now_unix(),
    })
}

pub fn parse_ranking_csv(raw: &str, hint: &str) -> Result<RankingTable, String> {
    let rows = parse_csv_rows(raw);
    rows_to_ranking_table(&rows, hint)
}

pub fn parse_ranking_json(raw: &str, hint: &str) -> Result<RankingTable, String> {
    let v: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("解析分级 JSON 失败：{e}"))?;
    if let Ok(mut tbl) = serde_json::from_value::<RankingTable>(v.clone()) {
        if !tbl.entries.is_empty() {
            for e in &mut tbl.entries {
                if !e.issn.is_empty() {
                    e.issn = normalize_issn(&e.issn);
                }
                if !e.eissn.is_empty() {
                    e.eissn = normalize_issn(&e.eissn);
                }
            }
            if tbl.id.is_empty() {
                tbl.id = format!("{}-{}", tbl.source.to_lowercase(), tbl.year);
            }
            tbl.imported_at = now_unix();
            return Ok(tbl);
        }
    }
    if let Ok(mut entries) = serde_json::from_value::<Vec<RankingEntry>>(v) {
        for e in &mut entries {
            if !e.issn.is_empty() {
                e.issn = normalize_issn(&e.issn);
            }
            if !e.eissn.is_empty() {
                e.eissn = normalize_issn(&e.eissn);
            }
        }
        let (source, year) = infer_source_and_year(hint);
        return Ok(RankingTable {
            id: format!("{}-{}", source.to_lowercase(), year),
            source,
            version: year.to_string(),
            year,
            discipline: String::new(),
            entries,
            imported_at: now_unix(),
        });
    }
    Err("JSON 既不是 RankingTable 对象也不是条目数组".into())
}

// Compact pure-Rust RFC 1951 Inflate + ZIP reader for XLSX (zero external crates)
struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u32,
    bit_cnt: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            bit_buf: 0,
            bit_cnt: 0,
        }
    }
    fn read_bits(&mut self, n: u8) -> Result<u32, String> {
        while self.bit_cnt < n {
            let b = *self
                .data
                .get(self.pos)
                .ok_or_else(|| "ZIP Deflate 数据提前结束".to_owned())?;
            self.pos += 1;
            self.bit_buf |= (b as u32) << self.bit_cnt;
            self.bit_cnt += 8;
        }
        let mask = if n == 32 { u32::MAX } else { (1u32 << n) - 1 };
        let val = self.bit_buf & mask;
        self.bit_buf >>= n;
        self.bit_cnt -= n;
        Ok(val)
    }
    fn align_byte(&mut self) {
        let drop = self.bit_cnt % 8;
        self.bit_buf >>= drop;
        self.bit_cnt -= drop;
    }
    fn read_u16_aligned(&mut self) -> Result<u16, String> {
        self.align_byte();
        let lo = self.read_bits(8)? as u16;
        let hi = self.read_bits(8)? as u16;
        Ok(lo | (hi << 8))
    }
}

struct HuffTable {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl HuffTable {
    fn from_lengths(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            if l as usize >= 16 {
                return Err("Huffman 码长越界".into());
            }
            if l > 0 {
                counts[l as usize] += 1;
            }
        }
        let mut offsets = [0usize; 16];
        let mut total = 0usize;
        for bits in 1..16 {
            offsets[bits] = total;
            total += counts[bits] as usize;
        }
        let mut symbols = vec![0u16; total];
        for (sym, &l) in lengths.iter().enumerate() {
            if l > 0 {
                let idx = offsets[l as usize];
                symbols[idx] = sym as u16;
                offsets[l as usize] += 1;
            }
        }
        Ok(Self { counts, symbols })
    }
    fn decode(&self, br: &mut BitReader<'_>) -> Result<u16, String> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..16 {
            code |= br.read_bits(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                return Ok(self.symbols[(index + (code - first)) as usize]);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("无效 Huffman 编码".into())
    }
}

fn inflate_raw(input: &[u8]) -> Result<Vec<u8>, String> {
    const LEN_BASE: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [u16; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u8; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];
    const CL_ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];

    let mut br = BitReader::new(input);
    let mut out = Vec::new();
    loop {
        let bfinal = br.read_bits(1)?;
        let btype = br.read_bits(2)?;
        if btype == 0 {
            let len = br.read_u16_aligned()? as usize;
            let _nlen = br.read_u16_aligned()?;
            for _ in 0..len {
                out.push(br.read_bits(8)? as u8);
            }
        } else if btype == 1 || btype == 2 {
            let (lit_tbl, dist_tbl) = if btype == 1 {
                let mut lit_lens = vec![0u8; 288];
                for i in 0..=143 {
                    lit_lens[i] = 8;
                }
                for i in 144..=255 {
                    lit_lens[i] = 9;
                }
                for i in 256..=279 {
                    lit_lens[i] = 7;
                }
                for i in 280..=287 {
                    lit_lens[i] = 8;
                }
                let dist_lens = vec![5u8; 32];
                (
                    HuffTable::from_lengths(&lit_lens)?,
                    HuffTable::from_lengths(&dist_lens)?,
                )
            } else {
                let hlit = br.read_bits(5)? as usize + 257;
                let hdist = br.read_bits(5)? as usize + 1;
                let hclen = br.read_bits(4)? as usize + 4;
                let mut cl_lens = [0u8; 19];
                for i in 0..hclen {
                    cl_lens[CL_ORDER[i]] = br.read_bits(3)? as u8;
                }
                let cl_tbl = HuffTable::from_lengths(&cl_lens)?;
                let mut lens = Vec::with_capacity(hlit + hdist);
                while lens.len() < hlit + hdist {
                    let sym = cl_tbl.decode(&mut br)?;
                    match sym {
                        0..=15 => lens.push(sym as u8),
                        16 => {
                            let prev = *lens.last().ok_or("Deflate 重复码无效")?;
                            let rep = br.read_bits(2)? as usize + 3;
                            for _ in 0..rep {
                                lens.push(prev);
                            }
                        }
                        17 => {
                            let rep = br.read_bits(3)? as usize + 3;
                            for _ in 0..rep {
                                lens.push(0);
                            }
                        }
                        18 => {
                            let rep = br.read_bits(7)? as usize + 11;
                            for _ in 0..rep {
                                lens.push(0);
                            }
                        }
                        _ => return Err("Deflate 码长符号无效".into()),
                    }
                }
                (
                    HuffTable::from_lengths(&lens[..hlit])?,
                    HuffTable::from_lengths(&lens[hlit..hlit + hdist])?,
                )
            };
            loop {
                let sym = lit_tbl.decode(&mut br)? as usize;
                if sym < 256 {
                    out.push(sym as u8);
                } else if sym == 256 {
                    break;
                } else {
                    let li = sym - 257;
                    if li >= LEN_BASE.len() {
                        return Err("Deflate 长度码越界".into());
                    }
                    let length = LEN_BASE[li] as usize + br.read_bits(LEN_EXTRA[li])? as usize;
                    let di = dist_tbl.decode(&mut br)? as usize;
                    if di >= DIST_BASE.len() {
                        return Err("Deflate 距离码越界".into());
                    }
                    let dist = DIST_BASE[di] as usize + br.read_bits(DIST_EXTRA[di])? as usize;
                    if dist == 0 || dist > out.len() {
                        return Err("Deflate 回溯距离越界".into());
                    }
                    for _ in 0..length {
                        let b = out[out.len() - dist];
                        out.push(b);
                    }
                }
            }
        } else {
            return Err("不支持的 Deflate 块类型".into());
        }
        if bfinal != 0 {
            break;
        }
    }
    Ok(out)
}

fn read_zip_entries(zip: &[u8]) -> Result<HashMap<String, Vec<u8>>, String> {
    // Parse Central Directory from End-Of-Central-Directory (PK\x05\x06) so data-descriptor entries work too.
    let mut eocd = None;
    let search_start = zip.len().saturating_sub(65557);
    for i in (search_start..=zip.len().saturating_sub(22)).rev() {
        if &zip[i..i + 4] == b"PK\x05\x06" {
            eocd = Some(i);
            break;
        }
    }
    let eocd_off = eocd.ok_or_else(|| "文件不是有效的 XLSX/ZIP 归档".to_owned())?;
    let u16le = |o: usize| u16::from_le_bytes([zip[o], zip[o + 1]]);
    let u32le = |o: usize| u32::from_le_bytes([zip[o], zip[o + 1], zip[o + 2], zip[o + 3]]);
    let cd_size = u32le(eocd_off + 12) as usize;
    let cd_off = u32le(eocd_off + 16) as usize;
    if cd_off + cd_size > zip.len() {
        return Err("ZIP 目录区损坏".into());
    }
    let mut out = HashMap::new();
    let mut p = cd_off;
    while p + 46 <= cd_off + cd_size {
        if &zip[p..p + 4] != b"PK\x01\x02" {
            break;
        }
        let method = u16le(p + 10);
        let comp_size = u32le(p + 20) as usize;
        let name_len = u16le(p + 28) as usize;
        let extra_len = u16le(p + 30) as usize;
        let comm_len = u16le(p + 32) as usize;
        let local_off = u32le(p + 42) as usize;
        let name = String::from_utf8_lossy(&zip[p + 46..p + 46 + name_len]).into_owned();
        p += 46 + name_len + extra_len + comm_len;

        if local_off + 30 > zip.len() || &zip[local_off..local_off + 4] != b"PK\x03\x04" {
            continue;
        }
        let l_name_len = u16le(local_off + 26) as usize;
        let l_extra_len = u16le(local_off + 28) as usize;
        let data_start = local_off + 30 + l_name_len + l_extra_len;
        if data_start + comp_size > zip.len() {
            continue;
        }
        let slice = &zip[data_start..data_start + comp_size];
        if name == "xl/sharedStrings.xml" || name.starts_with("xl/worksheets/sheet") {
            let bytes = match method {
                0 => slice.to_vec(),
                8 => inflate_raw(slice)?,
                _ => continue,
            };
            out.insert(name, bytes);
        }
    }
    Ok(out)
}

fn parse_xlsx_shared_strings(xml: &str) -> Vec<String> {
    let mut res = Vec::new();
    let mut rest = xml;
    while let Some(si_s) = rest.find("<si") {
        let Some(si_e) = rest[si_s..].find("</si>") else {
            break;
        };
        let block = &rest[si_s..si_s + si_e];
        let mut combined = String::new();
        let mut r2 = block;
        while let Some(ts) = r2.find("<t") {
            let Some(gt) = r2[ts..].find('>') else {
                break;
            };
            let content_start = ts + gt + 1;
            let Some(te) = r2[content_start..].find("</t>") else {
                break;
            };
            combined.push_str(&r2[content_start..content_start + te]);
            r2 = &r2[content_start + te + 4..];
        }
        res.push(
            combined
                .replace("&amp;", "&")
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\""),
        );
        rest = &rest[si_s + si_e + 5..];
    }
    res
}

fn col_letters_to_index(cell_ref: &str) -> usize {
    let mut idx = 0usize;
    for b in cell_ref.bytes() {
        if b.is_ascii_alphabetic() {
            idx = idx * 26 + (b.to_ascii_uppercase() - b'A' + 1) as usize;
        } else {
            break;
        }
    }
    idx.saturating_sub(1)
}

pub fn parse_ranking_xlsx_bytes(bytes: &[u8], hint: &str) -> Result<RankingTable, String> {
    let entries = read_zip_entries(bytes)?;
    let shared = entries
        .get("xl/sharedStrings.xml")
        .map(|b| parse_xlsx_shared_strings(&String::from_utf8_lossy(b)))
        .unwrap_or_default();
    let sheet_bytes = entries
        .get("xl/worksheets/sheet1.xml")
        .or_else(|| {
            entries
                .iter()
                .find(|(k, _)| k.starts_with("xl/worksheets/sheet"))
                .map(|(_, v)| v)
        })
        .ok_or_else(|| "XLSX 中未找到工作表 sheet1.xml".to_owned())?;
    let xml = String::from_utf8_lossy(sheet_bytes);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut rest = xml.as_ref();
    while let Some(rs) = rest.find("<row") {
        let Some(re) = rest[rs..].find("</row>") else {
            break;
        };
        let row_block = &rest[rs..rs + re];
        let mut cur_row: Vec<String> = Vec::new();
        let mut c_rest = row_block;
        while let Some(cs) = c_rest.find("<c ") {
            let Some(c_gt) = c_rest[cs..].find('>') else {
                break;
            };
            let tag_hdr = &c_rest[cs..cs + c_gt + 1];
            let self_closing = tag_hdr.ends_with("/>");
            let (cell_body, next_off) = if self_closing {
                ("", cs + c_gt + 1)
            } else {
                let Some(ce) = c_rest[cs + c_gt + 1..].find("</c>") else {
                    break;
                };
                (&c_rest[cs + c_gt + 1..cs + c_gt + 1 + ce], cs + c_gt + 1 + ce + 4)
            };
            let col_idx = tag_hdr
                .find("r=\"")
                .and_then(|ri| {
                    let s = &tag_hdr[ri + 3..];
                    s.find('"').map(|e| col_letters_to_index(&s[..e]))
                })
                .unwrap_or(cur_row.len());
            let is_shared = tag_hdr.contains("t=\"s\"");
            let is_inline = tag_hdr.contains("t=\"inlineStr\"");
            let val = if is_inline {
                xml_tag_text(cell_body, "t").unwrap_or_default()
            } else if let Some(v_txt) = xml_tag_text(cell_body, "v") {
                if is_shared {
                    v_txt
                        .parse::<usize>()
                        .ok()
                        .and_then(|i| shared.get(i).cloned())
                        .unwrap_or(v_txt)
                } else {
                    v_txt
                }
            } else {
                String::new()
            };
            if cur_row.len() <= col_idx {
                cur_row.resize(col_idx + 1, String::new());
            }
            cur_row[col_idx] = val.trim().to_owned();
            c_rest = &c_rest[next_off..];
        }
        if cur_row.iter().any(|x| !x.is_empty()) {
            rows.push(cur_row);
        }
        rest = &rest[rs + re + 6..];
    }
    rows_to_ranking_table(&rows, hint)
}

fn detect_pdf_rank_section(line: &str) -> Option<&'static str> {
    let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() || compact.chars().count() > 28 {
        return None;
    }
    let has_a = compact.contains("A类");
    let has_b = compact.contains("B类");
    let has_c = compact.contains("C类");
    if (has_a as u8 + has_b as u8 + has_c as u8) == 1 {
        if has_a {
            return Some("A");
        }
        if has_b {
            return Some("B");
        }
        if has_c {
            return Some("C");
        }
    }
    for (pat, rk) in [
        ("1区", "1区"),
        ("一区", "1区"),
        ("2区", "2区"),
        ("二区", "2区"),
        ("3区", "3区"),
        ("三区", "3区"),
        ("4区", "4区"),
        ("四区", "4区"),
        ("Q1", "Q1"),
        ("Q2", "Q2"),
        ("Q3", "Q3"),
        ("Q4", "Q4"),
    ] {
        if compact == pat || compact.ends_with(pat) {
            return Some(rk);
        }
    }
    None
}

fn is_ccf_skip_line(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() {
        return true;
    }
    if t.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | '/' | ' ')) {
        return true;
    }
    for kw in [
        "序号",
        "刊物简称",
        "会议简称",
        "刊物全称",
        "会议全称",
        "中国计算机学会推荐",
        "国际学术期刊",
        "国际学术会议",
        "目录",
    ] {
        if t.contains(kw) && t.chars().count() < 48 {
            return true;
        }
    }
    false
}

fn strip_trailing_url_and_publisher(raw: &str) -> String {
    let mut s = raw.trim().to_owned();
    if let Some(pos) = s.find("://") {
        let prefix = &s[..pos];
        let cut = prefix
            .rfind(|c: char| c.is_whitespace())
            .unwrap_or(0);
        s = s[..cut].trim().to_owned();
    }
    let pubs = [
        "IEEE Computer Society",
        "The Eurographics Association",
        "Morgan Kaufmann",
        "World Scientific",
        "Taylor & Francis",
        "Annual Reviews",
        "Now Publishers",
        "MIT Press",
        "IOS Press",
        "CRC Press",
        "IEEE/ACM",
        "ACM/IEEE",
        "Springer/IEEE",
        "ACM/Springer",
        "IEEE/Springer",
        "Springer",
        "Elsevier",
        "Inderscience",
        "USENIX",
        "Oxford",
        "Cambridge",
        "Kluwer",
        "Wiley",
        "SIAM",
        "IEEE",
        "ACM",
        "AAAI",
        "IJCAI",
        "PMLR",
        "JMLR",
        "OpenReview",
        "SAGE",
        "IFIP",
        "ISCA",
        "ACL",
        "VLDB",
        "IOS",
    ];
    for _ in 0..2 {
        let mut changed = false;
        let trimmed = s
            .trim_end_matches(|c: char| matches!(c, ',' | ';' | '|' | '-' | '/' | ' '))
            .to_owned();
        for p in pubs {
            if let Some(rest) = trimmed.strip_suffix(p) {
                if rest.is_empty() || rest.ends_with(char::is_whitespace) || rest.ends_with('/') {
                    let candidate = rest.trim();
                    if candidate.len() >= 4 {
                        s = candidate.to_owned();
                        changed = true;
                        break;
                    }
                }
            }
        }
        if !changed {
            s = trimmed;
            break;
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn split_leading_alias(name: &str) -> (String, Vec<String>) {
    let tokens: Vec<&str> = name.split_whitespace().collect();
    if tokens.len() < 3 {
        return (name.to_owned(), Vec::new());
    }
    let first = tokens[0];
    let rest = tokens[1..].join(" ");
    if rest.len() < 10 {
        return (name.to_owned(), Vec::new());
    }
    let generic = matches!(
        first.to_lowercase().as_str(),
        "ieee"
            | "acm"
            | "the"
            | "journal"
            | "proceedings"
            | "international"
            | "transactions"
            | "symposium"
            | "conference"
            | "workshop"
            | "annual"
            | "european"
            | "american"
            | "neural"
            | "machine"
            | "computer"
            | "information"
            | "artificial"
            | "data"
            | "software"
            | "systems"
            | "security"
            | "network"
            | "networks"
            | "design"
            | "theory"
            | "applied"
            | "foundations"
            | "advances"
            | "communications"
            | "letters"
            | "bulletin"
            | "review"
            | "survey"
            | "surveys"
            | "computing"
            | "springer"
            | "elsevier"
    );
    let looks_like_alias = !generic
        && first.len() >= 2
        && first.len() <= 18
        && first
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '&' | '+' | '/' | '.'))
        && first.chars().any(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    if looks_like_alias {
        (rest, vec![first.to_owned()])
    } else {
        (name.to_owned(), Vec::new())
    }
}

fn push_ccf_row(
    raw: &str,
    rank: &str,
    discipline: &str,
    entries: &mut Vec<RankingEntry>,
    seen: &mut HashSet<(String, String)>,
) {
    let mut s = raw.trim();
    let digits = s.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 && digits <= 3 {
        let after = &s[digits..];
        if after.starts_with(char::is_whitespace) || after.starts_with('.') {
            s = after.trim_start_matches(|c: char| c.is_whitespace() || c == '.');
        }
    }
    let issn = extract_issn(s).unwrap_or_default();
    let cleaned = strip_trailing_url_and_publisher(&s.replace(&issn, ""));
    if cleaned.len() < 4 || !cleaned.chars().any(|c| c.is_ascii_alphabetic()) {
        return;
    }
    let (canonical_name, aliases) = split_leading_alias(&cleaned);
    let norm = normalize_venue_name(&canonical_name);
    if norm.len() < 3 && issn.is_empty() {
        return;
    }
    if !seen.insert((rank.to_owned(), norm)) {
        return;
    }
    entries.push(RankingEntry {
        issn,
        eissn: String::new(),
        canonical_name,
        aliases,
        rank: rank.to_owned(),
        impact_factor: None,
        discipline: discipline.to_owned(),
        sub_category: String::new(),
    });
}

pub fn parse_ranking_pdf_text(text: &str, hint: &str) -> Result<RankingTable, String> {
    let (mut source, mut year) = infer_source_and_year(hint);
    let head: String = text.chars().take(3000).collect();
    if source == "自定义分级" {
        if head.contains("中国计算机学会")
            || head.contains("CCF")
            || text.contains("dblp.org")
            || text.contains("dblp.uni-trier.de")
        {
            source = "CCF".into();
        } else if head.contains("中国科学院") || head.contains("中科院") {
            source = "中科院".into();
        } else if head.contains("JCR") || head.contains("Journal Citation Reports") {
            source = "JCR".into();
        }
    }
    let (_, head_year) = infer_source_and_year(&head);
    if !hint.contains(&year.to_string()) && head_year != 2025 {
        year = head_year;
    }

    let mut section_entries = Vec::new();
    let mut seen = HashSet::new();
    let mut current_rank: Option<&'static str> = None;
    let mut current_discipline = String::new();
    let mut row_buf = String::new();
    let has_sections = text.contains("A类")
        || text.contains("B类")
        || text.contains("C类")
        || text.contains("dblp.org")
        || text.contains("dblp.uni-trier.de");
    if has_sections {
        for line in text.lines() {
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            if let Some(rk) = detect_pdf_rank_section(t) {
                if !row_buf.is_empty() {
                    if let Some(prev_rk) = current_rank {
                        push_ccf_row(&row_buf, prev_rk, &current_discipline, &mut section_entries, &mut seen);
                    }
                    row_buf.clear();
                }
                current_rank = Some(rk);
                continue;
            }
            if t.chars().count() < 48
                && ["一、", "二、", "三、", "四、", "五、", "六、", "七、", "八、", "九、", "十、"]
                    .iter()
                    .any(|p| t.starts_with(p))
                && !t.contains("A类")
                && !t.contains("B类")
                && !t.contains("C类")
            {
                if !row_buf.is_empty() {
                    if let Some(prev_rk) = current_rank {
                        push_ccf_row(&row_buf, prev_rk, &current_discipline, &mut section_entries, &mut seen);
                    }
                    row_buf.clear();
                }
                current_discipline = t.to_owned();
                continue;
            }
            if is_ccf_skip_line(t) {
                continue;
            }
            let Some(rk) = current_rank else {
                continue;
            };
            let starts_numbered = {
                let d = t.chars().take_while(|c| c.is_ascii_digit()).count();
                d > 0 && d <= 3 && t[d..].starts_with(char::is_whitespace)
            };
            if starts_numbered && !row_buf.is_empty() {
                push_ccf_row(&row_buf, rk, &current_discipline, &mut section_entries, &mut seen);
                row_buf.clear();
            }
            if !row_buf.is_empty() {
                row_buf.push(' ');
            }
            if row_buf.len() < 420 {
                row_buf.push_str(t);
            }
            if t.contains("://") {
                push_ccf_row(&row_buf, rk, &current_discipline, &mut section_entries, &mut seen);
                row_buf.clear();
            }
        }
        if !row_buf.is_empty() {
            if let Some(rk) = current_rank {
                push_ccf_row(&row_buf, rk, &current_discipline, &mut section_entries, &mut seen);
            }
        }
    }

    if !section_entries.is_empty() {
        return Ok(RankingTable {
            id: format!("{}-{}", source.to_lowercase(), year),
            source,
            version: year.to_string(),
            year,
            discipline: String::new(),
            entries: section_entries,
            imported_at: now_unix(),
        });
    }

    let mut entries = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.len() < 8 {
            continue;
        }
        let issn = extract_issn(t).unwrap_or_default();
        let last_tok = t.split_whitespace().last().unwrap_or("");
        let rank = if matches!(
            last_tok,
            "A" | "B" | "C" | "Q1" | "Q2" | "Q3" | "Q4" | "T1" | "T2" | "T3" | "1区" | "2区" | "3区" | "4区"
        ) {
            last_tok
        } else {
            ""
        };
        if issn.is_empty() && rank.is_empty() {
            continue;
        }
        let name = t
            .replace(&issn, "")
            .trim_end_matches(rank)
            .trim_matches(|c: char| matches!(c, '|' | ',' | '\t' | '-' | ' '))
            .to_owned();
        if name.len() < 3 && issn.is_empty() {
            continue;
        }
        entries.push(RankingEntry {
            issn,
            eissn: String::new(),
            canonical_name: name,
            aliases: Vec::new(),
            rank: if rank.is_empty() {
                "收录".into()
            } else {
                rank.to_owned()
            },
            impact_factor: None,
            discipline: String::new(),
            sub_category: String::new(),
        });
    }
    if entries.is_empty() {
        return Err("PDF 中未识别出标准分级条目（建议优先使用 CSV / XLSX / JSON）".into());
    }
    Ok(RankingTable {
        id: format!("{}-{}", source.to_lowercase(), year),
        source,
        version: year.to_string(),
        year,
        discipline: String::new(),
        entries,
        imported_at: now_unix(),
    })
}

pub fn import_ranking_file(path: &Path) -> Result<RankingTable, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let hint = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    match ext.as_str() {
        "json" => {
            let raw = fs::read_to_string(path).map_err(|e| format!("读取 JSON 失败：{e}"))?;
            parse_ranking_json(&raw, &hint)
        }
        "csv" | "tsv" | "txt" => {
            let raw = fs::read_to_string(path).map_err(|e| format!("读取 CSV 失败：{e}"))?;
            parse_ranking_csv(&raw, &hint)
        }
        "xlsx" => {
            let bytes = fs::read(path).map_err(|e| format!("读取 XLSX 失败：{e}"))?;
            parse_ranking_xlsx_bytes(&bytes, &hint)
        }
        "pdf" => {
            let mut engine = pdf::Engine::new().map_err(|e| format!("初始化 PDFium 失败：{e}"))?;
            let (pages, _) = engine
                .extract_text_and_notes(path, true, false)
                .map_err(|e| format!("提取分级 PDF 文本失败：{e}"))?;
            let mut text = String::new();
            for p in pages.into_iter().take(80) {
                text.push_str(&p);
                text.push('\n');
            }
            parse_ranking_pdf_text(&text, &hint)
        }
        _ => Err(format!("不支持的分级表格式 .{ext}（支持 PDF / XLSX / CSV / JSON）")),
    }
}

pub fn preview_ranking_import(
    store: &RankingStore,
    table: RankingTable,
    file_name: String,
) -> RankingImportPreview {
    let existing = store.tables.iter().find(|t| t.id == table.id);
    let mut added = 0usize;
    let mut changed = 0usize;
    let mut removed = 0usize;
    let mut sample_changes = Vec::new();
    if let Some(old) = existing {
        let old_map: HashMap<String, &RankingEntry> = old
            .entries
            .iter()
            .map(|e| {
                let k = if !e.issn.is_empty() {
                    e.issn.clone()
                } else {
                    normalize_venue_name(&e.canonical_name)
                };
                (k, e)
            })
            .collect();
        let mut seen = HashSet::new();
        for e in &table.entries {
            let k = if !e.issn.is_empty() {
                e.issn.clone()
            } else {
                normalize_venue_name(&e.canonical_name)
            };
            seen.insert(k.clone());
            match old_map.get(&k) {
                None => {
                    added += 1;
                    if sample_changes.len() < 6 {
                        sample_changes.push(format!("+ {} ({})", e.canonical_name, e.rank));
                    }
                }
                Some(oe) if oe.rank != e.rank || oe.impact_factor != e.impact_factor => {
                    changed += 1;
                    if sample_changes.len() < 6 {
                        sample_changes.push(format!(
                            "~ {}：{} → {}",
                            e.canonical_name, oe.rank, e.rank
                        ));
                    }
                }
                _ => {}
            }
        }
        for (k, oe) in &old_map {
            if !seen.contains(k) {
                removed += 1;
                if sample_changes.len() < 6 {
                    sample_changes.push(format!("- {} ({})", oe.canonical_name, oe.rank));
                }
            }
        }
    } else {
        added = table.entries.len();
        for e in table.entries.iter().take(6) {
            sample_changes.push(format!("+ {} ({})", e.canonical_name, e.rank));
        }
    }
    RankingImportPreview {
        table,
        added,
        changed,
        removed,
        sample_changes,
        file_name,
    }
}

pub fn apply_ranking_import_with_backup(
    store_path: &Path,
    backup_path: &Path,
    store: &mut RankingStore,
    table: RankingTable,
) -> Result<(), String> {
    if store_path.exists() {
        if let Ok(prev) = fs::read(store_path) {
            let _ = markdown::write_atomic_file(backup_path, &prev);
        }
    } else {
        let _ = save_ranking_store(backup_path, store);
    }
    if let Some(slot) = store.tables.iter_mut().find(|t| t.id == table.id) {
        *slot = table;
    } else {
        store.tables.push(table);
    }
    save_ranking_store(store_path, store)
}

pub fn delete_ranking_table_with_backup(
    store_path: &Path,
    backup_path: &Path,
    store: &mut RankingStore,
    table_id: &str,
) -> Result<bool, String> {
    let before = store.tables.len();
    if !store.tables.iter().any(|t| t.id == table_id) {
        return Ok(false);
    }
    if store_path.exists() {
        if let Ok(prev) = fs::read(store_path) {
            let _ = markdown::write_atomic_file(backup_path, &prev);
        }
    } else {
        let _ = save_ranking_store(backup_path, store);
    }
    store.tables.retain(|t| t.id != table_id);
    if store.tables.len() == before {
        return Ok(false);
    }
    save_ranking_store(store_path, store)?;
    Ok(true)
}

pub fn rollback_ranking_store(
    store_path: &Path,
    backup_path: &Path,
) -> Result<RankingStore, String> {
    if !backup_path.exists() {
        return Err("没有可回滚的分级目录备份".into());
    }
    let bytes = fs::read(backup_path).map_err(|e| format!("读取备份失败：{e}"))?;
    let restored: RankingStore =
        serde_json::from_slice(&bytes).map_err(|e| format!("备份文件损坏：{e}"))?;
    markdown::write_atomic_file(store_path, &bytes)?;
    Ok(restored)
}

// ============================================================
// 4. Ranking Matcher (ISSN -> Canonical -> Alias/Memory -> Fuzzy)
// ============================================================

fn select_tables_for_year<'a>(
    tables: &'a [RankingTable],
    pub_year: Option<u16>,
    mode: RankingYearMode,
) -> Vec<&'a RankingTable> {
    let mut by_source: HashMap<&str, Vec<&RankingTable>> = HashMap::new();
    for t in tables {
        by_source.entry(t.source.as_str()).or_default().push(t);
    }
    let mut selected = Vec::new();
    for (_, mut list) in by_source {
        list.sort_by_key(|t| std::cmp::Reverse(t.year));
        let chosen = match (mode, pub_year) {
            (RankingYearMode::PublicationYear, Some(py)) => list
                .iter()
                .copied()
                .min_by_key(|t| (t.year as i32 - py as i32).abs())
                .or_else(|| list.first().copied()),
            _ => list.first().copied(),
        };
        if let Some(t) = chosen {
            selected.push(t);
        }
    }
    selected.sort_by(|a, b| a.source.cmp(&b.source));
    selected
}

pub fn match_paper_rankings(
    store: &RankingStore,
    meta: &PaperMeta,
    mode: RankingYearMode,
) -> Vec<RankingHit> {
    if store.tables.is_empty()
        || (meta.issn.is_empty() && meta.eissn.is_empty() && meta.venue.trim().is_empty())
    {
        return Vec::new();
    }
    let norm_issn = normalize_issn(&meta.issn);
    let norm_eissn = normalize_issn(&meta.eissn);
    let norm_venue = normalize_venue_name(&meta.venue);
    let remembered = store.fuzzy_memory.get(&norm_venue).cloned();

    let mut hits = Vec::new();
    for tbl in select_tables_for_year(&store.tables, meta.year, mode) {
        let mut best: Option<RankingHit> = None;
        for e in &tbl.entries {
            // 1. ISSN / eISSN exact
            let issn_hit = (!norm_issn.is_empty() && (e.issn == norm_issn || e.eissn == norm_issn))
                || (!norm_eissn.is_empty()
                    && (e.issn == norm_eissn || e.eissn == norm_eissn));
            if issn_hit {
                best = Some(RankingHit {
                    table_id: tbl.id.clone(),
                    source: tbl.source.clone(),
                    version: tbl.version.clone(),
                    year: tbl.year,
                    discipline: if e.discipline.is_empty() {
                        tbl.discipline.clone()
                    } else {
                        e.discipline.clone()
                    },
                    rank: e.rank.clone(),
                    impact_factor: e.impact_factor,
                    sub_category: e.sub_category.clone(),
                    matched_name: e.canonical_name.clone(),
                    match_kind: MatchKind::IssnExact,
                    score: 1.0,
                });
                break;
            }
            if norm_venue.is_empty() {
                continue;
            }
            let e_norm = normalize_venue_name(&e.canonical_name);
            // 2. Canonical exact
            if !e_norm.is_empty() && e_norm == norm_venue {
                best = Some(RankingHit {
                    table_id: tbl.id.clone(),
                    source: tbl.source.clone(),
                    version: tbl.version.clone(),
                    year: tbl.year,
                    discipline: if e.discipline.is_empty() {
                        tbl.discipline.clone()
                    } else {
                        e.discipline.clone()
                    },
                    rank: e.rank.clone(),
                    impact_factor: e.impact_factor,
                    sub_category: e.sub_category.clone(),
                    matched_name: e.canonical_name.clone(),
                    match_kind: MatchKind::CanonicalExact,
                    score: 0.98,
                });
                break;
            }
            // 3. Alias or remembered fuzzy confirmation
            let mem_hit = remembered.as_ref().is_some_and(|r| {
                r == &e.canonical_name || (!e.issn.is_empty() && r == &e.issn)
            });
            let alias_hit = e
                .aliases
                .iter()
                .any(|a| normalize_venue_name(a) == norm_venue);
            if mem_hit || alias_hit {
                let cand = RankingHit {
                    table_id: tbl.id.clone(),
                    source: tbl.source.clone(),
                    version: tbl.version.clone(),
                    year: tbl.year,
                    discipline: if e.discipline.is_empty() {
                        tbl.discipline.clone()
                    } else {
                        e.discipline.clone()
                    },
                    rank: e.rank.clone(),
                    impact_factor: e.impact_factor,
                    sub_category: e.sub_category.clone(),
                    matched_name: e.canonical_name.clone(),
                    match_kind: MatchKind::AliasOrMemory,
                    score: 0.94,
                };
                if best.as_ref().is_none_or(|b| cand.score > b.score) {
                    best = Some(cand);
                }
                continue;
            }
            // 4. Fuzzy candidate
            let sim = title_similarity(&norm_venue, &e_norm);
            if sim >= 0.55 && best.as_ref().is_none_or(|b| sim > b.score) {
                best = Some(RankingHit {
                    table_id: tbl.id.clone(),
                    source: tbl.source.clone(),
                    version: tbl.version.clone(),
                    year: tbl.year,
                    discipline: if e.discipline.is_empty() {
                        tbl.discipline.clone()
                    } else {
                        e.discipline.clone()
                    },
                    rank: e.rank.clone(),
                    impact_factor: e.impact_factor,
                    sub_category: e.sub_category.clone(),
                    matched_name: e.canonical_name.clone(),
                    match_kind: MatchKind::FuzzyCandidate,
                    score: sim,
                });
            }
        }
        if let Some(h) = best {
            hits.push(h);
        }
    }
    hits
}

pub fn rank_sort_weight(hits: &[RankingHit]) -> u32 {
    let mut best = 999u32;
    for h in hits {
        if h.match_kind == MatchKind::FuzzyCandidate {
            continue;
        }
        let r = h.rank.to_uppercase();
        let w = if r.contains("A") || r.contains("1区") || r.contains("Q1") || r.contains("T1") {
            10
        } else if r.contains("B") || r.contains("2区") || r.contains("Q2") || r.contains("T2") {
            20
        } else if r.contains("C") || r.contains("3区") || r.contains("Q3") || r.contains("T3") {
            30
        } else if r.contains("4区") || r.contains("Q4") {
            40
        } else {
            50
        };
        best = best.min(w);
    }
    best
}

// ============================================================
// 5. Shelf Integration & UI (Detail Card + Ranking/Batch Modal)
// ============================================================

impl Shelf {
    pub(super) fn paper_meta(&self, uid: &str) -> PaperMeta {
        self.meta.cache.get(uid).cloned().unwrap_or_default()
    }

    pub(super) fn paper_ranking_hits(&self, uid: &str) -> &[RankingHit] {
        self.meta
            .hits_cache
            .get(uid)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub(super) fn start_single_meta_lookup(&mut self, id: usize, cx: &mut Context<Self>) {
        if self.meta.single_running {
            return;
        }
        let Some(p) = self.papers.get(id) else {
            return;
        };
        let uid = p.uid.clone();
        let title = p.title.clone();
        let pdf_path = p.path(0);
        let existing = self.paper_meta(&uid);
        let online = self.tools.prefs.metadata_online_enabled;
        let tx = self.meta.tx.clone();
        self.meta.single_running = true;
        self.meta.status = if online {
            "正在本地提取并按需查询元数据…".into()
        } else {
            "正在离线提取 PDF 元数据…".into()
        };
        cx.notify();

        std::thread::spawn(move || {
            let local = match pdf_path {
                Some(path) => extract_local_from_pdf(&path, &title),
                None => extract_local_from_text(&title, &title),
            };
            let proposed = if online {
                match query_online_sources_sync(&local, &title) {
                    Ok(mut online_m) => {
                        if online_m.doi.is_empty() {
                            online_m.doi = local.doi.clone();
                        }
                        if online_m.arxiv_id.is_empty() {
                            online_m.arxiv_id = local.arxiv_id.clone();
                        }
                        if online_m.issn.is_empty() {
                            online_m.issn = local.issn.clone();
                        }
                        online_m
                    }
                    Err(_) => local,
                }
            } else {
                local
            };
            let diffs = compute_meta_diff(&existing, &proposed);
            let high_confidence = proposed.confidence >= 0.85;
            let _ = tx.send_blocking(MetaMsg::SingleDone(Ok(MetaCandidate {
                paper_id: id,
                paper_uid: uid,
                paper_title: title,
                source: proposed.source.clone(),
                confidence: proposed.confidence,
                high_confidence,
                proposed,
                diffs,
            })));
        });
    }

    pub(super) fn refresh_single_citations(&mut self, id: usize, cx: &mut Context<Self>) {
        if !self.tools.prefs.metadata_online_enabled {
            self.error = "联网元数据查询已关闭，请在设置中开启后再刷新引用数".into();
            return;
        }
        let Some(p) = self.papers.get(id) else {
            return;
        };
        let uid = p.uid.clone();
        let title = p.title.clone();
        let existing = self.paper_meta(&uid);
        let tx = self.meta.tx.clone();
        self.meta.status = "正在查询 OpenAlex 引用数…".into();
        cx.notify();
        std::thread::spawn(move || {
            let url = if !existing.doi.trim().is_empty() {
                format!(
                    "{}://{}/works/{}://{}/{}",
                    "https",
                    "api.openalex.org",
                    "https",
                    "doi.org",
                    url_encode_query(existing.doi.trim())
                )
            } else {
                format!(
                    "{}://{}/works?search={}&per-page=1",
                    "https",
                    "api.openalex.org",
                    url_encode_query(&title)
                )
            };
            let res = translate::http_get_bytes(&url)
                .and_then(|b| {
                    serde_json::from_slice::<serde_json::Value>(&b)
                        .map_err(|e| format!("解析引用响应失败：{e}"))
                })
                .and_then(|v| {
                    parse_openalex_work(&v)
                        .and_then(|m| m.citations)
                        .ok_or_else(|| "未查到引用数".into())
                });
            let _ = tx.send_blocking(MetaMsg::CitationDone {
                paper_id: id,
                paper_uid: uid,
                result: res,
            });
        });
    }

    pub(super) fn apply_meta_candidate(&mut self, cand: &MetaCandidate, only_fill_empty: bool) {
        let Some(p) = self.papers.get(cand.paper_id) else {
            return;
        };
        let existing = self.paper_meta(&cand.paper_uid);
        let merged = merge_meta_respecting_manual(&existing, &cand.proposed, only_fill_empty);
        let uid = p.uid.clone();
        match save_paper_meta_with_snapshot(&uid, &p.title, &p.folder, &merged) {
            Ok(snap) => {
                self.meta.cache.insert(uid.clone(), merged);
                self.meta
                    .refresh_hits_for(&uid, self.tools.prefs.ranking_year_mode);
                self.meta.undo_stack.push(snap);
                if self.meta.undo_stack.len() > 40 {
                    self.meta.undo_stack.remove(0);
                }
                self.meta.status = format!("已应用元数据（{}），支持一键回滚", cand.source);
            }
            Err(e) => {
                self.error = format!("写入元数据失败：{e}");
            }
        }
    }

    pub(super) fn rollback_last_meta(&mut self) {
        let Some(snap) = self.meta.undo_stack.pop() else {
            self.error = "暂无可回滚的元数据更新".into();
            return;
        };
        match rollback_paper_meta(&snap) {
            Ok(()) => {
                let uid = snap.paper_uid.clone();
                if snap.previous_meta.is_empty() {
                    self.meta.cache.remove(&uid);
                } else {
                    self.meta.cache.insert(uid.clone(), snap.previous_meta);
                }
                self.meta
                    .refresh_hits_for(&uid, self.tools.prefs.ranking_year_mode);
                self.meta.status = format!("已回滚「{}」的元数据", short(&snap.paper_title, 18));
            }
            Err(e) => {
                self.error = format!("回滚元数据失败：{e}");
            }
        }
    }

    pub(super) fn confirm_fuzzy_ranking(&mut self, venue: &str, canonical: &str) {
        let key = normalize_venue_name(venue);
        if key.is_empty() {
            return;
        }
        self.meta.store.fuzzy_memory.insert(key, canonical.to_owned());
        if let Err(e) = save_ranking_store(&rankings_path(), &self.meta.store) {
            self.error = e;
        } else {
            self.meta
                .rebuild_hits_cache(self.tools.prefs.ranking_year_mode);
            self.meta.status = format!("已记住刊会映射：{} → {}", short(venue, 18), canonical);
        }
    }

    pub(super) fn start_batch_meta_enrichment(&mut self, cx: &mut Context<Self>) {
        if self.meta.batch_running {
            return;
        }
        let online = self.tools.prefs.metadata_online_enabled;
        let targets: Vec<(usize, String, String, Option<PathBuf>, PaperMeta)> = self
            .papers
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                let m = self.paper_meta(&p.uid);
                m.venue.trim().is_empty() || m.authors.is_empty() || m.year.is_none()
            })
            .take(50)
            .map(|(i, p)| (i, p.uid.clone(), p.title.clone(), p.path(0), self.paper_meta(&p.uid)))
            .collect();
        if targets.is_empty() {
            self.meta.status = "所有论文均已有基础元数据，无需批量补全".into();
            return;
        }
        self.meta.batch_candidates.clear();
        self.meta.batch_running = true;
        self.meta.batch_paused.store(false, Ordering::Relaxed);
        self.meta.batch_cancel.store(false, Ordering::Relaxed);
        let total = targets.len();
        self.meta.batch_progress = (0, total, "准备低并发扫描…".into());
        let paused = self.meta.batch_paused.clone();
        let cancel = self.meta.batch_cancel.clone();
        let tx = self.meta.tx.clone();
        cx.notify();

        std::thread::spawn(move || {
            let mut found = 0usize;
            for (idx, (id, uid, title, pdf_path, existing)) in targets.into_iter().enumerate() {
                while paused.load(Ordering::Relaxed) && !cancel.load(Ordering::Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                }
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send_blocking(MetaMsg::BatchFinished {
                        total,
                        found,
                        cancelled: true,
                    });
                    return;
                }
                let local = match pdf_path {
                    Some(path) => extract_local_from_pdf(&path, &title),
                    None => extract_local_from_text(&title, &title),
                };
                let proposed = if online {
                    std::thread::sleep(std::time::Duration::from_millis(280));
                    query_online_sources_sync(&local, &title).unwrap_or(local)
                } else {
                    local
                };
                let diffs = compute_meta_diff(&existing, &proposed);
                let cand = if !diffs.is_empty() {
                    found += 1;
                    Some(MetaCandidate {
                        paper_id: id,
                        paper_uid: uid,
                        paper_title: title.clone(),
                        source: proposed.source.clone(),
                        confidence: proposed.confidence,
                        high_confidence: proposed.confidence >= 0.85,
                        proposed,
                        diffs,
                    })
                } else {
                    None
                };
                let _ = tx.send_blocking(MetaMsg::BatchStep {
                    done: idx + 1,
                    total,
                    label: short(&title, 28),
                    candidate: cand,
                });
            }
            let _ = tx.send_blocking(MetaMsg::BatchFinished {
                total,
                found,
                cancelled: false,
            });
        });
    }

    pub(super) fn prompt_import_ranking_file(&mut self, cx: &mut Context<Self>) {
        self.meta.status = "正在打开文件选择框…".into();
        let f = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择期刊/会议分级目录文件（PDF / XLSX / CSV / JSON）".into()),
        });
        cx.spawn(async move |this, cx| {
            let path = match f.await {
                Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                    Some(p) => p,
                    None => {
                        let _ = this.update(cx, |s, cx| {
                            s.meta.status.clear();
                            cx.notify();
                        });
                        return;
                    }
                },
                Ok(Ok(None)) => {
                    let _ = this.update(cx, |s, cx| {
                        s.meta.status.clear();
                        cx.notify();
                    });
                    return;
                }
                Ok(Err(e)) => {
                    let _ = this.update(cx, |s, cx| {
                        s.meta.status.clear();
                        s.error = format!("打开文件选择框失败：{e}");
                        cx.notify();
                    });
                    return;
                }
                Err(_) => {
                    let _ = this.update(cx, |s, cx| {
                        s.meta.status.clear();
                        cx.notify();
                    });
                    return;
                }
            };
            let fname = path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let _ = this.update(cx, |s, cx| {
                s.meta.status = format!("正在解析分级目录：{}…", short(&fname, 28));
                cx.notify();
            });
            let (tx, rx) = async_channel::bounded(1);
            std::thread::spawn(move || {
                let _ = tx.send_blocking(import_ranking_file(&path));
            });
            let Ok(parsed) = rx.recv().await else {
                return;
            };
            let _ = this.update(cx, |s, cx| {
                match parsed {
                    Ok(tbl) => {
                        let prev = preview_ranking_import(&s.meta.store, tbl, fname);
                        s.meta.pending_import = Some(prev);
                        s.meta.modal_open = true;
                        s.meta.modal_tab = 0;
                        s.meta.status = "已解析分级目录，请预览差异后确认应用".into();
                    }
                    Err(e) => {
                        s.meta.status.clear();
                        s.error = e;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn handle_meta_msg(&mut self, msg: MetaMsg) {
        match msg {
            MetaMsg::SingleDone(Ok(cand)) => {
                self.meta.single_running = false;
                if cand.diffs.is_empty() {
                    self.meta.status = format!("未发现新增字段（来源：{}）", cand.source);
                    self.meta.pending_candidate = None;
                } else {
                    self.meta.status = format!(
                        "识别完成（{} · 置信度 {:.0}% · {} 项变更，待预览确认）",
                        cand.source,
                        cand.confidence * 100.0,
                        cand.diffs.len()
                    );
                    self.meta.pending_candidate = Some(cand);
                }
            }
            MetaMsg::SingleDone(Err(e)) => {
                self.meta.single_running = false;
                self.error = e;
            }
            MetaMsg::CitationDone {
                paper_id,
                paper_uid,
                result,
            } => match result {
                Ok(cnt) => {
                    if let Some(p) = self.papers.get(paper_id) {
                        let mut m = self.paper_meta(&paper_uid);
                        m.citations = Some(cnt);
                        m.citations_updated_at = now_unix();
                        if let Ok(snap) =
                            save_paper_meta_with_snapshot(&p.uid, &p.title, &p.folder, &m)
                        {
                            self.meta.cache.insert(paper_uid, m);
                            self.meta.undo_stack.push(snap);
                            self.meta.status = format!("已更新引用数：{cnt}");
                        }
                    }
                }
                Err(e) => self.error = format!("刷新引用数失败：{e}"),
            },
            MetaMsg::BatchStep {
                done,
                total,
                label,
                candidate,
            } => {
                self.meta.batch_progress = (done, total, label);
                if let Some(c) = candidate {
                    self.meta.batch_candidates.push(c);
                }
            }
            MetaMsg::BatchFinished {
                total,
                found,
                cancelled,
            } => {
                self.meta.batch_running = false;
                self.meta.status = if cancelled {
                    format!("已中止批量扫描，已生成 {found} 篇差异预览")
                } else {
                    format!("批量扫描完成（共 {total} 篇，发现 {found} 篇可补全，请预览后应用）")
                };
            }
        }
    }

    pub(super) fn detail_metadata_section(&self, id: usize, cx: &mut Context<Self>) -> Div {
        let p = &self.papers[id];
        let meta = self.paper_meta(&p.uid);
        let hits = self.paper_ranking_hits(&p.uid);
        let mut sec = col()
            .border_t_1()
            .border_color(theme::color(LINE))
            .pt_3()
            .gap_2()
            .child(muted("元数据与分级"))
            .child(
                row()
                    .flex_wrap()
                    .gap_2()
                    .child(button(
                        cx,
                        "meta-lookup-btn",
                        if self.meta.single_running { "查询中…" } else { "识别补全" },
                        true,
                        move |s, cx| s.start_single_meta_lookup(id, cx),
                    ))
                    .child(button(
                        cx,
                        "meta-cite-btn",
                        "刷新引用数",
                        false,
                        move |s, cx| s.refresh_single_citations(id, cx),
                    )),
            );

        if !self.meta.status.is_empty() {
            sec = sec.child(
                div()
                    .text_size(theme::font(-2.))
                    .text_color(theme::color(ACC))
                    .child(self.meta.status.clone()),
            );
        }

        if meta.is_empty() {
            sec = sec.child(muted("尚未提取作者、刊会、DOI 等元数据"));
        } else {
            let mut card = col()
                .p_2()
                .gap_1()
                .rounded_md()
                .bg(theme::color(BG))
                .border_1()
                .border_color(theme::color(LINE))
                .text_size(theme::font(-1.));
            if !meta.authors.is_empty() {
                card = card.child(format!("作者：{}", meta.authors.join(", ")));
            }
            if !meta.venue.is_empty() || meta.year.is_some() {
                let y = meta.year.map(|v| format!(" ({v})")).unwrap_or_default();
                card = card.child(format!("刊会：{}{}", meta.venue, y));
            }
            if !meta.doi.is_empty() {
                card = card.child(format!("DOI：{}", meta.doi));
            }
            if !meta.issn.is_empty() {
                card = card.child(format!("ISSN：{}", meta.issn));
            }
            if let Some(c) = meta.citations {
                card = card.child(format!("引用数：{c}"));
            }
            sec = sec.child(card);
        }

        if !hits.is_empty() {
            let mut badges = row().flex_wrap().gap_1();
            for (hi, hit) in hits.iter().enumerate() {
                let is_fuzzy = hit.match_kind == MatchKind::FuzzyCandidate;
                badges = badges.child(
                    row()
                        .gap_1()
                        .px_2()
                        .py(px(2.))
                        .rounded_md()
                        .bg(if is_fuzzy {
                            rgb(0xfef3c7)
                        } else {
                            theme::color(SOFT)
                        })
                        .text_size(theme::font(-2.))
                        .text_color(if is_fuzzy {
                            rgb(0x92400e)
                        } else {
                            theme::color(ACC)
                        })
                        .child(hit.badge_text())
                        .when(is_fuzzy, |d| {
                            let v = meta.venue.clone();
                            let c = hit.matched_name.clone();
                            d.child(
                                div()
                                    .id(("confirm-fuzzy-rank", hi))
                                    .px_1()
                                    .rounded_sm()
                                    .bg(rgb(0xd97706))
                                    .text_color(rgb(0xffffff))
                                    .cursor_pointer()
                                    .child("确认")
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        s.confirm_fuzzy_ranking(&v, &c);
                                        cx.notify();
                                    })),
                            )
                        }),
                );
            }
            sec = sec.child(badges);
        }

        if let Some(cand) = &self.meta.pending_candidate {
            if cand.paper_id == id {
                let mut diff_box = col()
                    .p_2()
                    .gap_1()
                    .rounded_md()
                    .bg(theme::surface())
                    .border_1()
                    .border_color(theme::color(0x98baf2))
                    .child(
                        div()
                            .text_size(theme::font(-1.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::color(ACC))
                            .child(format!(
                                "差异预览（{} · {:.0}%{}）",
                                cand.source,
                                cand.confidence * 100.0,
                                if cand.high_confidence { " 高可信" } else { " 低可信需确认" }
                            )),
                    );
                for d in &cand.diffs {
                    let line = if d.protected {
                        format!("🔒 {}：保留手改（{}）", d.label, d.old_val)
                    } else if d.old_val.is_empty() {
                        format!("+ {}：{}", d.label, d.new_val)
                    } else {
                        format!("~ {}：{} → {}", d.label, d.old_val, d.new_val)
                    };
                    diff_box = diff_box.child(div().text_size(theme::font(-2.)).child(line));
                }
                let cand_apply = cand.clone();
                let cand_fill = cand.clone();
                diff_box = diff_box.child(
                    row()
                        .flex_wrap()
                        .gap_2()
                        .pt_1()
                        .child(button(cx, "meta-apply-fill", "仅补缺", true, move |s, _| {
                            s.apply_meta_candidate(&cand_fill, true);
                            s.meta.pending_candidate = None;
                        }))
                        .child(button(cx, "meta-apply-all", "全部应用", false, move |s, _| {
                            s.apply_meta_candidate(&cand_apply, false);
                            s.meta.pending_candidate = None;
                        }))
                        .child(button(cx, "meta-dismiss-diff", "忽略", false, |s, _| {
                            s.meta.pending_candidate = None;
                        })),
                );
                sec = sec.child(diff_box);
            }
        }

        if !self.meta.undo_stack.is_empty() {
            sec = sec.child(button(
                cx,
                "meta-rollback-btn",
                "回滚上次元数据更新",
                false,
                |s, _| s.rollback_last_meta(),
            ));
        }

        sec
    }

    pub(super) fn metadata_ranking_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut card = col()
            .id("meta-ranking-modal-card")
            .w(px(640.))
            .h(px(540.))
            .p_5()
            .gap_3()
            .rounded_xl()
            .bg(theme::surface())
            .border_1()
            .border_color(theme::color(LINE))
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                row()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_size(theme::font(3.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("元数据与期刊/会议分级管理"),
                    )
                    .child(button(cx, "meta-modal-close", "关闭", false, |s, _| {
                        s.meta.modal_open = false;
                    })),
            )
            .child(
                row()
                    .gap_2()
                    .child(button(
                        cx,
                        "meta-tab-rank",
                        format!("分级目录 ({})", self.meta.store.tables.len()),
                        self.meta.modal_tab == 0,
                        |s, _| s.meta.modal_tab = 0,
                    ))
                    .child(button(
                        cx,
                        "meta-tab-batch",
                        "存量低并发补全",
                        self.meta.modal_tab == 1,
                        |s, _| s.meta.modal_tab = 1,
                    ))
                    .child(div().flex_1())
                    .child(button(
                        cx,
                        "meta-year-mode",
                        format!("年份：{}", self.tools.prefs.ranking_year_mode.label()),
                        false,
                        |s, _| {
                            s.tools.prefs.ranking_year_mode = match s.tools.prefs.ranking_year_mode
                            {
                                RankingYearMode::Latest => RankingYearMode::PublicationYear,
                                RankingYearMode::PublicationYear => RankingYearMode::Latest,
                            };
                            s.meta
                                .rebuild_hits_cache(s.tools.prefs.ranking_year_mode);
                        },
                    )),
            );

        if !self.meta.status.is_empty() {
            card = card.child(
                div()
                    .text_size(theme::font(-1.))
                    .text_color(theme::color(ACC))
                    .child(self.meta.status.clone()),
            );
        }

        if self.meta.modal_tab == 0 {
            card = card
                .child(
                    row()
                        .gap_2()
                        .flex_wrap()
                        .child(button(
                            cx,
                            "rank-import-file",
                            "导入分级表 (PDF / XLSX / CSV / JSON)",
                            true,
                            |s, cx| s.prompt_import_ranking_file(cx),
                        ))
                        .child(button(cx, "rank-rollback", "回滚上一版", false, |s, _| {
                            match rollback_ranking_store(&rankings_path(), &rankings_backup_path())
                            {
                                Ok(restored) => {
                                    s.meta.store = restored;
                                    s.meta
                                        .rebuild_hits_cache(s.tools.prefs.ranking_year_mode);
                                    s.meta.status = "已回滚至上一版分级目录".into();
                                }
                                Err(e) => s.error = e,
                            }
                        })),
                )
                .child(muted(
                    "不内置分发受限数据。支持按 ISSN 精确 → 规范名 → 别名/确认记忆 → 模糊候选依次匹配。",
                ));

            let mut body = col()
                .id("meta-rank-body")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .gap_2();

            if let Some(prev) = &self.meta.pending_import {
                let tbl_apply = prev.table.clone();
                let mut pbox = col()
                    .p_3()
                    .gap_1()
                    .rounded_md()
                    .bg(theme::color(BG))
                    .border_1()
                    .border_color(theme::color(0x98baf2))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!(
                                "导入预览：{}（{} · {}年 · 新增 {} / 变更 {} / 移除 {}）",
                                prev.file_name,
                                prev.table.source,
                                prev.table.year,
                                prev.added,
                                prev.changed,
                                prev.removed
                            )),
                    );
                for s in &prev.sample_changes {
                    pbox = pbox.child(div().text_size(theme::font(-1.)).child(s.clone()));
                }
                pbox = pbox.child(
                    row()
                        .gap_2()
                        .pt_1()
                        .child(button(cx, "rank-confirm-import", "确认应用并备份旧版", true, move |s, _| {
                            match apply_ranking_import_with_backup(
                                &rankings_path(),
                                &rankings_backup_path(),
                                &mut s.meta.store,
                                tbl_apply.clone(),
                            ) {
                                Ok(()) => {
                                    s.meta.pending_import = None;
                                    s.meta
                                        .rebuild_hits_cache(s.tools.prefs.ranking_year_mode);
                                    s.meta.status = "已应用分级目录（旧版已备份可回滚）".into();
                                }
                                Err(e) => s.error = e,
                            }
                        }))
                        .child(button(cx, "rank-cancel-import", "取消", false, |s, _| {
                            s.meta.pending_import = None;
                        })),
                );
                body = body.child(pbox);
            }

            if self.meta.store.tables.is_empty() {
                body = body.child(muted("尚未导入任何分级表（CCF / 中科院 / JCR / 影响因子 / 国内分级）。"));
            } else {
                for (ti, t) in self.meta.store.tables.iter().enumerate() {
                    let del_id = t.id.clone();
                    let del_label = format!("{} ({}年)", t.source, t.year);
                    body = body.child(
                        row()
                            .id(("rank-tbl-row", ti))
                            .p_2()
                            .gap_2()
                            .rounded_md()
                            .bg(theme::color(BG))
                            .border_1()
                            .border_color(theme::color(LINE))
                            .items_center()
                            .justify_between()
                            .child(
                                col()
                                    .flex_1()
                                    .min_w_0()
                                    .child(format!(
                                        "{} · {} 年 · {} 条记录",
                                        t.source,
                                        t.year,
                                        t.entries.len()
                                    ))
                                    .child(muted(format!("ID: {}", t.id))),
                            )
                            .child(button(cx, ("rank-tbl-del", ti), "删除", false, move |s, _| {
                                match delete_ranking_table_with_backup(
                                    &rankings_path(),
                                    &rankings_backup_path(),
                                    &mut s.meta.store,
                                    &del_id,
                                ) {
                                    Ok(true) => {
                                        if s.meta.store.tables.is_empty() {
                                            s.combo.rank_filter = None;
                                        }
                                        s.meta
                                            .rebuild_hits_cache(s.tools.prefs.ranking_year_mode);
                                        s.meta.status = format!(
                                            "已删除分级表「{}」（可点「回滚上一版」恢复）",
                                            del_label
                                        );
                                    }
                                    Ok(false) => {}
                                    Err(e) => s.error = e,
                                }
                            })),
                    );
                }
            }
            card = card.child(body);
        } else {
            let paused = self.meta.batch_paused.load(Ordering::Relaxed);
            card = card.child(
                row()
                    .gap_2()
                    .flex_wrap()
                    .child(button(
                        cx,
                        "meta-batch-start",
                        if self.meta.batch_running {
                            "扫描中…"
                        } else {
                            "开始低并发扫描缺省论文"
                        },
                        !self.meta.batch_running,
                        |s, cx| s.start_batch_meta_enrichment(cx),
                    ))
                    .when(self.meta.batch_running, |d| {
                        d.child(button(
                            cx,
                            "meta-batch-pause",
                            if paused { "继续" } else { "暂停" },
                            false,
                            |s, _| {
                                let cur = s.meta.batch_paused.load(Ordering::Relaxed);
                                s.meta.batch_paused.store(!cur, Ordering::Relaxed);
                            },
                        ))
                        .child(button(cx, "meta-batch-stop", "停止", false, |s, _| {
                            s.meta.batch_cancel.store(true, Ordering::Relaxed);
                        }))
                    })
                    .when(!self.meta.batch_candidates.is_empty(), |d| {
                        d.child(button(
                            cx,
                            "meta-batch-apply-high",
                            "应用全部高可信补缺",
                            true,
                            |s, _| {
                                let high: Vec<MetaCandidate> = s
                                    .meta
                                    .batch_candidates
                                    .iter()
                                    .filter(|c| c.high_confidence)
                                    .cloned()
                                    .collect();
                                let n = high.len();
                                for c in &high {
                                    s.apply_meta_candidate(c, true);
                                }
                                s.meta.batch_candidates.retain(|c| !c.high_confidence);
                                s.meta.status = format!("已应用 {n} 篇高可信补缺（已保护手改字段）");
                            },
                        ))
                    }),
            );
            if self.meta.batch_running {
                let (d, tot, lbl) = &self.meta.batch_progress;
                card = card.child(muted(format!("进度：{d}/{tot} · {lbl}")));
            }
            let mut body = col()
                .id("meta-batch-body")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .gap_2();
            for (ci, c) in self.meta.batch_candidates.iter().take(20).enumerate() {
                let c_one = c.clone();
                body = body.child(
                    row()
                        .id(("batch-cand", ci))
                        .p_2()
                        .gap_2()
                        .rounded_md()
                        .bg(theme::color(BG))
                        .border_1()
                        .border_color(theme::color(LINE))
                        .items_center()
                        .child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .child(short(&c.paper_title, 42))
                                .child(muted(format!(
                                    "{} · {:.0}% · {} 项变更",
                                    c.source,
                                    c.confidence * 100.0,
                                    c.diffs.len()
                                ))),
                        )
                        .child(button(cx, ("batch-apply-one", ci), "应用", false, move |s, _| {
                            s.apply_meta_candidate(&c_one, true);
                            s.meta.batch_candidates.retain(|x| x.paper_uid != c_one.paper_uid);
                        })),
                );
            }
            card = card.child(body);
        }

        div()
            .id("meta-ranking-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x0f172a33))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.meta.modal_open = false;
                    cx.notify();
                }),
            )
            .child(card)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        MatchKind, PaperMeta, RankingEntry, RankingStore, RankingTable, RankingYearMode,
        apply_ranking_import_with_backup, compute_meta_diff, extract_local_from_text,
        match_paper_rankings, merge_meta_respecting_manual, normalize_venue_name,
        parse_arxiv_atom, parse_crossref_work, parse_dblp_hit, parse_openalex_work,
        parse_pubmed_summary, parse_ranking_csv, parse_ranking_json, parse_ranking_pdf_text,
        parse_ranking_xlsx_bytes, preview_ranking_import, rollback_paper_meta,
        rollback_ranking_store, save_paper_meta_with_snapshot,
    };
    use std::fs;

    #[test]
    fn local_extract_doi_arxiv_issn_and_year() {
        let sample = "IEEE Transactions on Neural Systems, ISSN 1534-4320, 2024\nDecoding Speech From Neural Signals\nDOI: 10.1109/TNSRE.2024.1234567.\narXiv:2405.09876v2";
        let m = extract_local_from_text(sample, "Decoding Speech From Neural Signals");
        assert_eq!(m.doi, "10.1109/TNSRE.2024.1234567");
        assert_eq!(m.arxiv_id, "2405.09876v2");
        assert_eq!(m.issn, "1534-4320");
        assert_eq!(m.year, Some(2024));
        assert!(m.confidence >= 0.9);
    }

    #[test]
    fn parse_five_online_sources_and_confidence_diff_protects_manual_fields() {
        let cr = serde_json::json!({
            "message": {
                "title": ["Decoding Speech From Neural Signals"],
                "DOI": "10.1109/TNSRE.2024.1234567",
                "container-title": ["IEEE Transactions on Neural Systems"],
                "author": [{"given": "Jane", "family": "Doe"}],
                "published": {"date-parts": [[2024, 6, 1]]},
                "ISSN": ["1534-4320"],
                "is-referenced-by-count": 42
            }
        });
        let m_cr = parse_crossref_work(&cr).unwrap();
        assert_eq!(m_cr.venue, "IEEE Transactions on Neural Systems");
        assert_eq!(m_cr.citations, Some(42));

        let oa = serde_json::json!({
            "display_name": "Decoding Speech From Neural Signals",
            "doi": "10.1109/TNSRE.2024.1234567",
            "publication_year": 2024,
            "cited_by_count": 55,
            "primary_location": {"source": {"display_name": "IEEE TNSRE", "issn_l": "1534-4320"}},
            "authorships": [{"author": {"display_name": "Jane Doe"}}]
        });
        assert_eq!(parse_openalex_work(&oa).unwrap().citations, Some(55));

        let dblp = serde_json::json!({
            "result": {"hits": {"hit": [{"info": {
                "title": "Decoding Speech From Neural Signals.",
                "venue": "IEEE TNSRE",
                "year": "2024",
                "authors": {"author": [{"text": "Jane Doe"}]}
            }}]}}
        });
        assert_eq!(parse_dblp_hit(&dblp).unwrap().year, Some(2024));

        let ax = "<feed><entry><id>2405.09876v1</id><title>Decoding Speech</title><published>2024-05-15T00:00:00Z</published><author><name>Jane Doe</name></author></entry></feed>";
        assert_eq!(parse_arxiv_atom(ax).unwrap().arxiv_id, "2405.09876v1");

        let pm = serde_json::json!({
            "result": {
                "uids": ["12345"],
                "12345": {
                    "title": "Decoding Speech.",
                    "fulljournalname": "Nature Neuroscience",
                    "issn": "1097-6256",
                    "pubdate": "2024 May",
                    "authors": [{"name": "Doe J"}],
                    "articleids": [{"idtype": "doi", "value": "10.1038/s41593-024-0001"}]
                }
            }
        });
        assert_eq!(parse_pubmed_summary(&pm).unwrap().issn, "1097-6256");

        // Manual field protection
        let existing = PaperMeta {
            venue: "My Custom Venue".into(),
            manual_fields: vec!["venue".into()],
            ..Default::default()
        };
        let diffs = compute_meta_diff(&existing, &m_cr);
        assert!(diffs.iter().any(|d| d.field == "venue" && d.protected));
        let merged = merge_meta_respecting_manual(&existing, &m_cr, false);
        assert_eq!(merged.venue, "My Custom Venue");
        assert_eq!(merged.doi, "10.1109/TNSRE.2024.1234567");
    }

    #[test]
    fn apply_meta_and_rollback_preserves_other_json_fields() {
        let dir = std::env::temp_dir().join(format!("ps_meta_rw_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let info = dir.join("资料信息.json");
        fs::write(&info, r#"{"id":"u1","title":"Paper A","translations":{"dual":"a.pdf"}}"#)
            .unwrap();
        let meta = PaperMeta {
            venue: "NeurIPS".into(),
            year: Some(2024),
            doi: "10.1234/test".into(),
            ..Default::default()
        };
        let snap = save_paper_meta_with_snapshot("u1", "Paper A", &dir, &meta).unwrap();
        let after: serde_json::Value = serde_json::from_str(&fs::read_to_string(&info).unwrap()).unwrap();
        assert_eq!(after["translations"]["dual"], "a.pdf");
        assert_eq!(after["metadata"]["venue"], "NeurIPS");

        rollback_paper_meta(&snap).unwrap();
        let restored: serde_json::Value = serde_json::from_str(&fs::read_to_string(&info).unwrap()).unwrap();
        assert!(restored.get("metadata").is_none());
        assert_eq!(restored["translations"]["dual"], "a.pdf");
        let _ = fs::remove_dir_all(&dir);
    }

    fn build_minimal_store_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = Vec::new();
        let mut cd = Vec::new();
        for (name, data) in files {
            let off = zip.len() as u32;
            let n = name.as_bytes();
            zip.extend_from_slice(b"PK\x03\x04");
            zip.extend_from_slice(&20u16.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes()); // store
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(&0u32.to_le_bytes());
            zip.extend_from_slice(&(data.len() as u32).to_le_bytes());
            zip.extend_from_slice(&(data.len() as u32).to_le_bytes());
            zip.extend_from_slice(&(n.len() as u16).to_le_bytes());
            zip.extend_from_slice(&0u16.to_le_bytes());
            zip.extend_from_slice(n);
            zip.extend_from_slice(data);

            cd.extend_from_slice(b"PK\x01\x02");
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(n.len() as u16).to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&off.to_le_bytes());
            cd.extend_from_slice(n);
        }
        let cd_off = zip.len() as u32;
        let cd_len = cd.len() as u32;
        zip.extend_from_slice(&cd);
        zip.extend_from_slice(b"PK\x05\x06");
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&(files.len() as u16).to_le_bytes());
        zip.extend_from_slice(&(files.len() as u16).to_le_bytes());
        zip.extend_from_slice(&cd_len.to_le_bytes());
        zip.extend_from_slice(&cd_off.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip
    }

    #[test]
    fn ranking_import_json_csv_xlsx_diff_and_rollback() {
        let csv = "ISSN,Journal,Abbr,Rank,IF,Discipline\n1534-4320,IEEE Transactions on Neural Systems,IEEE TNSRE,1区,5.2,工程技术\n";
        let t_csv = parse_ranking_csv(csv, "中科院2025").unwrap();
        assert_eq!(t_csv.source, "中科院");
        assert_eq!(t_csv.year, 2025);
        assert_eq!(t_csv.entries.len(), 1);
        assert_eq!(t_csv.entries[0].issn, "1534-4320");

        let json = serde_json::to_string(&t_csv).unwrap();
        let t_json = parse_ranking_json(&json, "test").unwrap();
        assert_eq!(t_json.entries.len(), 1);

        let ss = br#"<sst><si><t>Journal</t></si><si><t>Rank</t></si><si><t>NeurIPS</t></si><si><t>A</t></si></sst>"#;
        let sh = br#"<worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row><row r="2"><c r="A2" t="s"><v>2</v></c><c r="B2" t="s"><v>3</v></c></row></sheetData></worksheet>"#;
        let xlsx = build_minimal_store_zip(&[
            ("xl/sharedStrings.xml", ss),
            ("xl/worksheets/sheet1.xml", sh),
        ]);
        let t_xlsx = parse_ranking_xlsx_bytes(&xlsx, "CCF2025").unwrap();
        assert_eq!(t_xlsx.source, "CCF");
        assert_eq!(t_xlsx.entries[0].canonical_name, "NeurIPS");
        assert_eq!(t_xlsx.entries[0].rank, "A");

        // Diff + backup + rollback
        let dir = std::env::temp_dir().join(format!("ps_rank_rb_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let sp = dir.join("rankings-v1.json");
        let bp = dir.join("rankings-backup-v1.json");
        let mut store = RankingStore::default();
        apply_ranking_import_with_backup(&sp, &bp, &mut store, t_csv.clone()).unwrap();
        assert_eq!(store.tables.len(), 1);

        let mut t_v2 = t_csv;
        t_v2.entries[0].rank = "2区".into();
        let prev = preview_ranking_import(&store, t_v2.clone(), "v2.csv".into());
        assert_eq!(prev.changed, 1);
        apply_ranking_import_with_backup(&sp, &bp, &mut store, t_v2).unwrap();
        assert_eq!(store.tables[0].entries[0].rank, "2区");

        let mut rolled = rollback_ranking_store(&sp, &bp).unwrap();
        assert_eq!(rolled.tables[0].entries[0].rank, "1区");
        let del_id = rolled.tables[0].id.clone();
        assert!(super::delete_ranking_table_with_backup(&sp, &bp, &mut rolled, &del_id).unwrap());
        assert!(rolled.tables.is_empty());
        let restored_after_del = rollback_ranking_store(&sp, &bp).unwrap();
        assert_eq!(restored_after_del.tables.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ranking_match_priority_issn_canonical_alias_fuzzy_memory_and_year_mode() {
        let mut store = RankingStore::default();
        store.tables.push(RankingTable {
            id: "cas-2022".into(),
            source: "中科院".into(),
            version: "2022".into(),
            year: 2022,
            discipline: "工程技术".into(),
            entries: vec![RankingEntry {
                issn: "1534-4320".into(),
                canonical_name: "IEEE Transactions on Neural Systems".into(),
                aliases: vec!["IEEE TNSRE".into()],
                rank: "2区".into(),
                impact_factor: Some(4.1),
                ..Default::default()
            }],
            imported_at: 1,
        });
        store.tables.push(RankingTable {
            id: "cas-2025".into(),
            source: "中科院".into(),
            version: "2025".into(),
            year: 2025,
            discipline: "工程技术".into(),
            entries: vec![RankingEntry {
                issn: "1534-4320".into(),
                canonical_name: "IEEE Transactions on Neural Systems".into(),
                aliases: vec!["IEEE TNSRE".into()],
                rank: "1区".into(),
                impact_factor: Some(5.4),
                ..Default::default()
            }],
            imported_at: 2,
        });

        let m_issn = PaperMeta {
            issn: "1534-4320".into(),
            year: Some(2022),
            ..Default::default()
        };
        let h_latest = match_paper_rankings(&store, &m_issn, RankingYearMode::Latest);
        assert_eq!(h_latest[0].rank, "1区");
        assert_eq!(h_latest[0].match_kind, MatchKind::IssnExact);

        let h_pub = match_paper_rankings(&store, &m_issn, RankingYearMode::PublicationYear);
        assert_eq!(h_pub[0].rank, "2区");

        // Fuzzy candidate -> confirm into fuzzy_memory -> AliasOrMemory next time
        let m_fuzzy = PaperMeta {
            venue: "IEEE Transactions Neural Systems Rehab".into(),
            ..Default::default()
        };
        let h_f1 = match_paper_rankings(&store, &m_fuzzy, RankingYearMode::Latest);
        assert_eq!(h_f1[0].match_kind, MatchKind::FuzzyCandidate);

        store.fuzzy_memory.insert(
            normalize_venue_name(&m_fuzzy.venue),
            "IEEE Transactions on Neural Systems".into(),
        );
        let h_f2 = match_paper_rankings(&store, &m_fuzzy, RankingYearMode::Latest);
        assert_eq!(h_f2[0].match_kind, MatchKind::AliasOrMemory);
    }

    #[test]
    fn parse_ccf_section_pdf_extracts_ranks_and_aliases() {
        let dblp = format!("{}://dblp.org/db", "https");
        let sample = format!(
            "中国计算机学会推荐国际学术会议和期刊目录-2022\n\
             一、计算机体系结构/并行与分布计算/存储系统\n\
             （一）国际学术期刊\n\
             一、A类\n\
             序号 刊物简称 刊物全称 出版社 网址\n\
             1 TOCS ACM Transactions on Computer Systems ACM {dblp}/journals/tocs/\n\
             二、B类\n\
             1 TACO ACM Transactions on Architecture and Code\n\
             Optimization ACM {dblp}/journals/taco/\n\
             三、C类\n\
             1 WoWMoM IEEE International Symposium on a World of Wireless, Mobile and Multimedia Networks IEEE {dblp}/conf/wowmom/index.html\n"
        );
        let tbl = parse_ranking_pdf_text(&sample, "catalog").unwrap();
        assert_eq!(tbl.source, "CCF");
        assert_eq!(tbl.year, 2022);
        assert_eq!(tbl.entries.len(), 3);
        assert_eq!(tbl.entries[0].rank, "A");
        assert_eq!(tbl.entries[0].aliases, vec!["TOCS"]);
        assert_eq!(tbl.entries[0].canonical_name, "ACM Transactions on Computer Systems");
        assert_eq!(tbl.entries[1].rank, "B");
        assert_eq!(tbl.entries[1].aliases, vec!["TACO"]);
        assert_eq!(tbl.entries[2].rank, "C");
        assert_eq!(tbl.entries[2].aliases, vec!["WoWMoM"]);
    }
}
