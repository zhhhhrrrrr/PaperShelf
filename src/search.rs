use super::*;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SearchGroup {
    Metadata,
    Note,
    Annotation,
    Original,
    Translation,
    Chat,
}

impl SearchGroup {
    pub fn label(self) -> &'static str {
        match self {
            Self::Metadata => "元数据",
            Self::Note => "笔记",
            Self::Annotation => "批注",
            Self::Original => "原文全文",
            Self::Translation => "译文全文",
            Self::Chat => "对话记录",
        }
    }
    pub const ALL: [Self; 6] = [
        Self::Metadata,
        Self::Note,
        Self::Annotation,
        Self::Original,
        Self::Translation,
        Self::Chat,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchScopes {
    pub include_original: bool,
    pub include_translation: bool,
    pub include_chat: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub paper_id: usize,
    pub group: SearchGroup,
    pub page: Option<usize>,
    pub mode: usize,
    pub snippet: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PaperIndexEntry {
    pub note_mtime: u64,
    pub note_text: String,
    pub orig_mtime: u64,
    pub orig_pages: Vec<String>,
    pub orig_annots: Vec<(usize, String)>,
    pub trans_mtime: u64,
    pub trans_pages: Vec<String>,
    pub chat_mtime: u64,
    pub chat_text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchIndex {
    pub version: u32,
    pub built_at: String,
    pub entries: HashMap<String, PaperIndexEntry>,
}

impl Default for SearchIndex {
    fn default() -> Self {
        Self {
            version: 1,
            built_at: String::new(),
            entries: HashMap::new(),
        }
    }
}

pub struct GlobalSearchModal {
    pub input: Entity<input::TextInput>,
    pub cursor: usize,
    pub scopes: SearchScopes,
    pub indexing: bool,
    pub progress: Option<(usize, usize)>,
    pub notice: String,
}

pub fn index_path() -> PathBuf {
    library::base().join("PaperShelf-Resources/native/search-index-v1.json")
}

pub fn load_index(path: &Path) -> SearchIndex {
    fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<SearchIndex>(&b).ok())
        .filter(|idx| idx.version == 1)
        .unwrap_or_default()
}

pub fn save_index(path: &Path, index: &SearchIndex) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建索引目录失败: {e}"))?;
    }
    let data = serde_json::to_vec(index).map_err(|e| format!("序列化索引失败: {e}"))?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut f = fs::File::create(&tmp).map_err(|e| format!("写入临时索引失败: {e}"))?;
    f.write_all(&data)
        .and_then(|_| f.sync_all())
        .map_err(|e| format!("刷盘临时索引失败: {e}"))?;
    drop(f);
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("替换索引文件失败: {e}")
    })?;
    Ok(())
}

fn file_mtime(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

fn find_chat_text(folder: &Path, uid: &str, resources_dir: &Path) -> (u64, String) {
    let mut best_mtime = 0u64;
    let mut chunks = Vec::new();
    if let Ok(rd) = fs::read_dir(folder) {
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let is_chat = name.contains("chat")
                || name.contains("对话")
                || name.ends_with(".chat.json");
            if is_chat && (name.ends_with(".json") || name.ends_with(".md") || name.ends_with(".txt"))
            {
                best_mtime = best_mtime.max(file_mtime(&p));
                if let Ok(s) = fs::read_to_string(&p) {
                    chunks.push(s);
                }
            }
        }
    }
    let ext_chat = resources_dir.join("chats").join(format!("{uid}.json"));
    if ext_chat.is_file() {
        best_mtime = best_mtime.max(file_mtime(&ext_chat));
        if let Ok(s) = fs::read_to_string(&ext_chat) {
            chunks.push(s);
        }
    }
    (best_mtime, chunks.join("\n"))
}

fn make_snippet(text: &str, terms: &[&str]) -> String {
    let lower = text.to_lowercase();
    let hit_pos = terms
        .iter()
        .filter_map(|t| lower.find(*t))
        .min()
        .unwrap_or(0);
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    if chars.is_empty() {
        return String::new();
    }
    let char_ix = chars
        .iter()
        .position(|(b, _)| *b >= hit_pos)
        .unwrap_or(0);
    let start = char_ix.saturating_sub(24);
    let end = (char_ix + 68).min(chars.len());
    let mut s: String = chars[start..end]
        .iter()
        .map(|(_, c)| if c.is_control() { ' ' } else { *c })
        .collect();
    s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if start > 0 {
        s.insert(0, '…');
    }
    if end < chars.len() {
        s.push('…');
    }
    s
}

fn contains_all(haystack_lower: &str, terms: &[&str]) -> bool {
    terms.iter().all(|t| haystack_lower.contains(*t))
}

pub fn search_hits(
    papers: &[Paper],
    index: &SearchIndex,
    query: &str,
    scopes: SearchScopes,
) -> Vec<SearchHit> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let terms: Vec<&str> = q.split_whitespace().collect();
    if terms.is_empty() {
        return vec![];
    }
    const GROUP_CAP: usize = 12;
    let mut meta_hits = Vec::new();
    let mut note_hits = Vec::new();
    let mut annot_hits = Vec::new();
    let mut orig_hits = Vec::new();
    let mut trans_hits = Vec::new();
    let mut chat_hits = Vec::new();

    for (id, p) in papers.iter().enumerate() {
        if meta_hits.len() < GROUP_CAP && contains_all(&p.terms, &terms) {
            let mut detail = Vec::new();
            if !p.topics.is_empty() {
                detail.push(p.topics.join(" / "));
            }
            if !p.keywords.is_empty() {
                detail.push(p.keywords.join(" · "));
            }
            if !p.summary.trim().is_empty() {
                detail.push(p.summary.trim().to_owned());
            }
            let raw = if detail.is_empty() {
                p.title.clone()
            } else {
                detail.join(" · ")
            };
            meta_hits.push(SearchHit {
                paper_id: id,
                group: SearchGroup::Metadata,
                page: None,
                mode: 0,
                snippet: make_snippet(&raw, &terms),
            });
        }

        let entry = index.entries.get(&p.uid);

        if note_hits.len() < GROUP_CAP {
            let note_text = entry
                .filter(|e| !e.note_text.is_empty())
                .map(|e| e.note_text.clone())
                .or_else(|| p.note_path().and_then(|np| fs::read_to_string(np).ok()))
                .unwrap_or_default();
            if !note_text.is_empty() && contains_all(&note_text.to_lowercase(), &terms) {
                note_hits.push(SearchHit {
                    paper_id: id,
                    group: SearchGroup::Note,
                    page: None,
                    mode: 0,
                    snippet: make_snippet(&note_text, &terms),
                });
            }
        }

        if let Some(e) = entry {
            if annot_hits.len() < GROUP_CAP {
                for (page, text) in &e.orig_annots {
                    if contains_all(&text.to_lowercase(), &terms) {
                        annot_hits.push(SearchHit {
                            paper_id: id,
                            group: SearchGroup::Annotation,
                            page: Some(*page),
                            mode: 0,
                            snippet: format!("第 {page} 页 · {}", make_snippet(text, &terms)),
                        });
                        break;
                    }
                }
            }
            if scopes.include_original && orig_hits.len() < GROUP_CAP {
                for (ix, page_text) in e.orig_pages.iter().enumerate() {
                    if contains_all(&page_text.to_lowercase(), &terms) {
                        let page = ix + 1;
                        orig_hits.push(SearchHit {
                            paper_id: id,
                            group: SearchGroup::Original,
                            page: Some(page),
                            mode: 0,
                            snippet: format!("第 {page} 页 · {}", make_snippet(page_text, &terms)),
                        });
                        break;
                    }
                }
            }
            if scopes.include_translation && trans_hits.len() < GROUP_CAP {
                for (ix, page_text) in e.trans_pages.iter().enumerate() {
                    if contains_all(&page_text.to_lowercase(), &terms) {
                        let page = ix + 1;
                        let mode = if p.path(1).is_some() { 1 } else { 2 };
                        trans_hits.push(SearchHit {
                            paper_id: id,
                            group: SearchGroup::Translation,
                            page: Some(page),
                            mode,
                            snippet: format!("第 {page} 页 · {}", make_snippet(page_text, &terms)),
                        });
                        break;
                    }
                }
            }
            if scopes.include_chat
                && chat_hits.len() < GROUP_CAP
                && !e.chat_text.is_empty()
                && contains_all(&e.chat_text.to_lowercase(), &terms)
            {
                chat_hits.push(SearchHit {
                    paper_id: id,
                    group: SearchGroup::Chat,
                    page: None,
                    mode: 0,
                    snippet: make_snippet(&e.chat_text, &terms),
                });
            }
        }
    }

    let mut out = Vec::new();
    out.extend(meta_hits);
    out.extend(note_hits);
    out.extend(annot_hits);
    out.extend(orig_hits);
    out.extend(trans_hits);
    out.extend(chat_hits);
    out
}

struct IndexJobItem {
    uid: String,
    folder: PathBuf,
    note_path: Option<PathBuf>,
    orig_path: Option<PathBuf>,
    trans_path: Option<PathBuf>,
}

enum IndexEvent {
    Progress(usize, usize),
    Finished(Result<(SearchIndex, usize), String>),
}

impl Shelf {
    pub(super) fn open_global_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.status_popup = None;
        self.branch_menu = None;
        self.picker = None;
        self.tools.palette = false;
        let inp = input::new(cx, "全局检索：标题 / 笔记 / 批注 / 全文…");
        cx.observe(&inp, |s, _, cx| {
            if let Some(m) = &mut s.global_search {
                m.cursor = 0;
            }
            cx.notify();
        })
        .detach();
        inp.focus_handle(cx).focus(w);
        self.global_search = Some(GlobalSearchModal {
            input: inp,
            cursor: 0,
            scopes: SearchScopes::default(),
            indexing: false,
            progress: None,
            notice: if self.global_index.entries.is_empty() {
                "元数据与笔记可即时检索；点击“重建索引”可扫描 PDF 批注、全文与对话记录。".into()
            } else {
                format!("已加载索引（{} 篇文献）", self.global_index.entries.len())
            },
        });
        cx.notify();
    }

    pub(super) fn close_global_search(&mut self, w: &mut Window) {
        self.global_search = None;
        self.keyboard.focus(w);
    }

    pub(super) fn rebuild_global_index(&mut self, force: bool, cx: &mut Context<Self>) {
        let Some(modal) = &mut self.global_search else {
            return;
        };
        if modal.indexing {
            return;
        }
        let scopes = modal.scopes;
        modal.indexing = true;
        modal.progress = Some((0, self.papers.len()));
        modal.notice = "正在后台建立全局索引…".into();

        let items: Vec<IndexJobItem> = self
            .papers
            .iter()
            .map(|p| IndexJobItem {
                uid: p.uid.clone(),
                folder: p.folder.clone(),
                note_path: p.note_path(),
                orig_path: p.path(0),
                trans_path: p.path(1).or_else(|| p.path(2)),
            })
            .collect();
        let existing = if force {
            SearchIndex::default()
        } else {
            self.global_index.clone()
        };
        let save_to = index_path();
        let resources_dir = library::base().join("PaperShelf-Resources");
        let (tx, rx) = async_channel::unbounded::<IndexEvent>();

        std::thread::spawn(move || {
            let total = items.len();
            let mut next = SearchIndex {
                version: 1,
                built_at: now_stamp(),
                entries: HashMap::with_capacity(total),
            };
            let mut engine = pdf::Engine::new().ok();
            let mut pdf_ok = 0usize;
            for (idx, item) in items.into_iter().enumerate() {
                let mut entry = existing
                    .entries
                    .get(&item.uid)
                    .cloned()
                    .unwrap_or_default();

                if let Some(np) = &item.note_path {
                    let mt = file_mtime(np);
                    if force || mt != entry.note_mtime || entry.note_text.is_empty() {
                        entry.note_mtime = mt;
                        entry.note_text = fs::read_to_string(np).unwrap_or_default();
                    }
                }

                if scopes.include_chat || force {
                    let (ct_mt, ct_text) = find_chat_text(&item.folder, &item.uid, &resources_dir);
                    if !ct_text.is_empty() || force {
                        entry.chat_mtime = ct_mt;
                        entry.chat_text = ct_text;
                    }
                }

                if let (Some(eng), Some(op)) = (engine.as_mut(), item.orig_path.as_ref()) {
                    let mt = file_mtime(op);
                    let need_text = scopes.include_original && (force || mt != entry.orig_mtime || entry.orig_pages.is_empty());
                    let need_notes = force || mt != entry.orig_mtime;
                    if need_text || need_notes {
                        if let Ok((pages, notes)) = eng.extract_text_and_notes(op, need_text, true) {
                            entry.orig_mtime = mt;
                            entry.orig_annots = notes;
                            if need_text {
                                entry.orig_pages = pages;
                            }
                            pdf_ok += 1;
                        }
                    }
                }

                if scopes.include_translation {
                    if let (Some(eng), Some(tp)) = (engine.as_mut(), item.trans_path.as_ref()) {
                        let mt = file_mtime(tp);
                        if force || mt != entry.trans_mtime || entry.trans_pages.is_empty() {
                            if let Ok((pages, _)) = eng.extract_text_and_notes(tp, true, false) {
                                entry.trans_mtime = mt;
                                entry.trans_pages = pages;
                            }
                        }
                    }
                }

                next.entries.insert(item.uid, entry);
                if (idx + 1) % 5 == 0 || idx + 1 == total {
                    let _ = tx.send_blocking(IndexEvent::Progress(idx + 1, total));
                }
            }
            let res = save_index(&save_to, &next).map(|_| (next, pdf_ok));
            let _ = tx.send_blocking(IndexEvent::Finished(res));
        });

        cx.spawn(async move |this, cx| {
            while let Ok(ev) = rx.recv().await {
                let stop = this
                    .update(cx, |s, cx| {
                        match ev {
                            IndexEvent::Progress(done, total) => {
                                if let Some(m) = &mut s.global_search {
                                    m.progress = Some((done, total));
                                    m.notice = format!("正在建立索引 ({done}/{total})…");
                                }
                            }
                            IndexEvent::Finished(res) => {
                                match res {
                                    Ok((idx, pdf_n)) => {
                                        let count = idx.entries.len();
                                        s.global_index = idx;
                                        if let Some(m) = &mut s.global_search {
                                            m.indexing = false;
                                            m.progress = None;
                                            m.notice = format!(
                                                "索引已更新：{count} 篇文献（PDF 扫描 {pdf_n} 篇）"
                                            );
                                        }
                                    }
                                    Err(e) => {
                                        if let Some(m) = &mut s.global_search {
                                            m.indexing = false;
                                            m.progress = None;
                                            m.notice = format!("索引保存失败：{e}");
                                        }
                                    }
                                }
                            }
                        }
                        cx.notify();
                    })
                    .is_err();
                if stop {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn activate_search_hit(&mut self, hit: &SearchHit, w: &mut Window) {
        self.global_search = None;
        self.trash_view = false;
        self.tools.settings = false;
        self.keyboard.focus(w);
        if hit.paper_id >= self.papers.len() {
            return;
        }
        self.selected = Some(hit.paper_id);
        match hit.group {
            SearchGroup::Metadata | SearchGroup::Note | SearchGroup::Chat => {
                self.active = None;
                self.right = None;
                self.details_hidden = false;
                self.filter = 0;
                self.active_smart = None;
                self.combo.clear();
                self.list.chosen.clear();
                self.list.chosen.insert(hit.paper_id);
                self.list.anchor = Some(hit.paper_id);
                if hit.group == SearchGroup::Note {
                    self.error = format!("已定位到笔记：{}", short(&self.papers[hit.paper_id].title, 28));
                }
            }
            SearchGroup::Annotation | SearchGroup::Original | SearchGroup::Translation => {
                let mode = if self.papers[hit.paper_id].path(hit.mode).is_some() {
                    hit.mode
                } else {
                    0
                };
                self.open(hit.paper_id, mode);
                if let (Some(page), Some(v)) = (hit.page, self.views.get_mut(&hit.paper_id)) {
                    v.page = page.saturating_sub(1);
                    v.jump = true;
                }
                if hit.group == SearchGroup::Annotation {
                    self.notes = true;
                }
            }
        }
    }

    pub(super) fn global_search_key(
        &mut self,
        key: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(modal) = &self.global_search else {
            return false;
        };
        let q = modal.input.read(cx).content.to_string();
        let scopes = modal.scopes;
        let hits = search_hits(&self.papers, &self.global_index, &q, scopes);
        match key {
            "escape" => {
                self.close_global_search(w);
                true
            }
            "down" if !hits.is_empty() => {
                if let Some(m) = &mut self.global_search {
                    m.cursor = (m.cursor + 1) % hits.len();
                }
                true
            }
            "up" if !hits.is_empty() => {
                if let Some(m) = &mut self.global_search {
                    m.cursor = if m.cursor == 0 {
                        hits.len() - 1
                    } else {
                        m.cursor - 1
                    };
                }
                true
            }
            "enter" => {
                let idx = self.global_search.as_ref().map_or(0, |m| m.cursor);
                if let Some(hit) = hits.get(idx).cloned() {
                    self.activate_search_hit(&hit, w);
                }
                true
            }
            _ => false,
        }
    }

    pub(super) fn global_search_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(modal) = &self.global_search else {
            return div().into_any_element();
        };
        let q = modal.input.read(cx).content.to_string();
        let scopes = modal.scopes;
        let hits = search_hits(&self.papers, &self.global_index, &q, scopes);
        let cursor = modal.cursor.min(hits.len().saturating_sub(1));

        let mut results = col().id("global-search-results").flex_1().min_h_0().overflow_y_scroll().gap_1();
        if q.trim().is_empty() {
            results = results.child(
                div()
                    .py_6()
                    .px_3()
                    .child(muted("输入关键词开始全局检索（元数据 / 笔记 / 批注 / 可选全文与对话）")),
            );
        } else if hits.is_empty() {
            results = results.child(
                div()
                    .py_6()
                    .px_3()
                    .child(muted("未找到匹配项；如需检索 PDF 批注或全文，请勾选上方范围并点击“重建索引”。")),
            );
        } else {
            for group in SearchGroup::ALL {
                let group_items: Vec<(usize, &SearchHit)> = hits
                    .iter()
                    .enumerate()
                    .filter(|(_, h)| h.group == group)
                    .collect();
                if group_items.is_empty() {
                    continue;
                }
                results = results.child(
                    row()
                        .pt_2()
                        .pb_1()
                        .px_2()
                        .justify_between()
                        .child(
                            div()
                                .text_size(theme::font(-1.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::color(ACC))
                                .child(format!("{} ({})", group.label(), group_items.len())),
                        ),
                );
                for (flat_idx, hit) in group_items {
                    let hit_clone = hit.clone();
                    let active = flat_idx == cursor;
                    let title = self
                        .papers
                        .get(hit.paper_id)
                        .map(|p| p.title.clone())
                        .unwrap_or_default();
                    results = results.child(
                        col()
                            .id(("gsearch-hit", flat_idx))
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .cursor_pointer()
                            .when(active, |d| d.bg(theme::color(SOFT)))
                            .when(!active, |d| d.hover(|d| d.bg(theme::color(BG))))
                            .child(
                                div()
                                    .text_size(theme::font(0.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .truncate()
                                    .child(title),
                            )
                            .child(muted(hit.snippet.clone()).truncate())
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.activate_search_hit(&hit_clone, w);
                                cx.notify();
                            })),
                    );
                }
            }
        }

        let scope_btn = |cx: &mut Context<Self>,
                         id: &'static str,
                         label: &'static str,
                         on: bool,
                         f: fn(&mut SearchScopes)| {
            button(cx, id, label, on, move |s, _| {
                if let Some(m) = &mut s.global_search {
                    f(&mut m.scopes);
                    m.cursor = 0;
                }
            })
        };

        let card = col()
            .w(px(680.))
            .max_w(px(760.))
            .h(px(520.))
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
                            .child("全局检索  (Ctrl+K)"),
                    )
                    .child(button(cx, "gsearch-close", "关闭 (Esc)", false, |s, _| {
                        s.global_search = None;
                    })),
            )
            .child(
                div()
                    .w_full()
                    .border_1()
                    .border_color(theme::color(ACC))
                    .rounded_md()
                    .overflow_hidden()
                    .child(modal.input.clone()),
            )
            .child(
                row()
                    .gap_2()
                    .flex_wrap()
                    .child(muted("按需范围："))
                    .child(scope_btn(
                        cx,
                        "gscope-orig",
                        if scopes.include_original {
                            "✓ 原文全文"
                        } else {
                            "原文全文"
                        },
                        scopes.include_original,
                        |sc| sc.include_original = !sc.include_original,
                    ))
                    .child(scope_btn(
                        cx,
                        "gscope-trans",
                        if scopes.include_translation {
                            "✓ 译文全文"
                        } else {
                            "译文全文"
                        },
                        scopes.include_translation,
                        |sc| sc.include_translation = !sc.include_translation,
                    ))
                    .child(scope_btn(
                        cx,
                        "gscope-chat",
                        if scopes.include_chat {
                            "✓ 对话记录"
                        } else {
                            "对话记录"
                        },
                        scopes.include_chat,
                        |sc| sc.include_chat = !sc.include_chat,
                    ))
                    .child(div().flex_1())
                    .child(button(
                        cx,
                        "gsearch-rebuild",
                        if modal.indexing { "索引中…" } else { "重建索引" },
                        false,
                        |s, cx| s.rebuild_global_index(true, cx),
                    )),
            )
            .child(muted(modal.notice.clone()))
            .child(results);

        div()
            .id("global-search-backdrop")
            .absolute()
            .inset_0()
            .bg(rgba(0x0f172a55))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    s.close_global_search(w);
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
        PaperIndexEntry, SearchGroup, SearchIndex, SearchScopes, load_index, save_index,
        search_hits,
    };
    use crate::library::Paper;
    use std::path::PathBuf;

    fn sample_paper(uid: &str, title: &str, summary: &str) -> Paper {
        let terms = format!("{title} {summary}").to_lowercase();
        Paper {
            uid: uid.into(),
            title: title.into(),
            title_key: title.to_lowercase(),
            keywords: vec!["EEG".into()],
            summary: summary.into(),
            added: "2026-12-17".into(),
            topics: vec!["脑电解码".into()],
            date: "2026-12-17".into(),
            pages: 10,
            star: false,
            status: "unread".into(),
            folder: PathBuf::from("nonexistent"),
            file: "原文.pdf".into(),
            note_file: String::new(),
            base_len: terms.len(),
            terms,
        }
    }

    #[test]
    fn global_search_groups_and_persists_index() {
        let papers = vec![sample_paper(
            "u1",
            "Neural Speech Decoding",
            "Transformer for EEG",
        )];
        let mut idx = SearchIndex::default();
        idx.built_at = "12345".into();
        idx.entries.insert(
            "u1".into(),
            PaperIndexEntry {
                note_mtime: 1,
                note_text: "这是我的深度笔记：包含 gamma 频段分析".into(),
                orig_mtime: 1,
                orig_pages: vec!["Page one introduces gamma oscillation decoding.".into()],
                orig_annots: vec![(2, "批注：gamma 频段效果最好".into())],
                trans_mtime: 1,
                trans_pages: vec!["第一页介绍伽马波段 gamma 解码方法。".into()],
                chat_mtime: 1,
                chat_text: "用户问：gamma 特征怎么提取？".into(),
            },
        );

        let default_hits = search_hits(&papers, &idx, "gamma", SearchScopes::default());
        assert!(default_hits.iter().any(|h| h.group == SearchGroup::Note));
        assert!(default_hits
            .iter()
            .any(|h| h.group == SearchGroup::Annotation && h.page == Some(2)));
        assert!(!default_hits.iter().any(|h| h.group == SearchGroup::Original));

        let full_hits = search_hits(
            &papers,
            &idx,
            "gamma",
            SearchScopes {
                include_original: true,
                include_translation: true,
                include_chat: true,
            },
        );
        assert!(full_hits
            .iter()
            .any(|h| h.group == SearchGroup::Original && h.page == Some(1)));
        assert!(full_hits
            .iter()
            .any(|h| h.group == SearchGroup::Translation && h.page == Some(1)));
        assert!(full_hits.iter().any(|h| h.group == SearchGroup::Chat));

        let tmp = std::env::temp_dir().join(format!(
            "ps-search-idx-{}.json",
            std::process::id()
        ));
        save_index(&tmp, &idx).unwrap();
        let loaded = load_index(&tmp);
        assert_eq!(loaded.version, 1);
        assert_eq!(loaded.entries.len(), 1);
        assert_eq!(loaded.entries["u1"].orig_annots[0].0, 2);
        let _ = std::fs::remove_file(&tmp);
    }
}
