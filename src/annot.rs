use super::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const COLORS: [(&str, [u8; 4], u32); 5] = [
    ("重点", [0xf7, 0xce, 0x46, 0x99], 0xf7ce46),
    ("方法", [0x6f, 0xd6, 0x88, 0x99], 0x6fd688),
    ("结果", [0x5e, 0xb3, 0xf6, 0x99], 0x5eb3f6),
    ("疑问", [0xf4, 0x76, 0x76, 0x99], 0xf47676),
    ("创新", [0xc8, 0x6e, 0xeb, 0x99], 0xc86eeb),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Excerpt {
    pub id: String,
    pub uid: String,
    pub version: String,
    pub page: usize,
    pub rects: Vec<pdf::Rect>,
    pub quote: String,
    pub note_link: String,
    pub created_at: u64,
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn make_id(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("{prefix}-{:x}", nanos)
}

pub fn excerpts_path(paper_dir: &Path) -> PathBuf {
    paper_dir.join(".papershelf-excerpts.json")
}

pub fn load_excerpts(paper_dir: &Path) -> Vec<Excerpt> {
    let path = excerpts_path(paper_dir);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return vec![];
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_excerpts(paper_dir: &Path, items: &[Excerpt]) -> Result<(), String> {
    let path = excerpts_path(paper_dir);
    let data = serde_json::to_string_pretty(items).map_err(|e| e.to_string())?;
    let tmp = paper_dir.join(format!(".papershelf-excerpts.tmp.{}", std::process::id()));
    std::fs::write(&tmp, data).map_err(|e| format!("写入摘录临时文件失败：{e}"))?;
    if std::fs::rename(&tmp, &path).is_err() {
        std::fs::copy(&tmp, &path).map_err(|e| format!("替换摘录文件失败：{e}"))?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExcerptTarget {
    CursorOrLastEdit,
    Section(String),
}

pub fn extract_note_sections_from_lines(lines: &[String]) -> Vec<String> {
    let mut out: Vec<String> = markdown::STANDARD_NOTE_SECTIONS
        .iter()
        .map(|(s, _)| (*s).to_owned())
        .collect();
    for line in lines {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("## ") {
            let name = rest.trim();
            if !name.is_empty() && !out.iter().any(|s| s == name) {
                out.push(name.to_owned());
            }
        }
    }
    out
}

pub fn current_section_at_line(lines: &[String], line_idx: usize) -> Option<String> {
    if lines.is_empty() {
        return None;
    }
    let start = line_idx.min(lines.len().saturating_sub(1));
    for i in (0..=start).rev() {
        let trimmed = lines[i].trim();
        if let Some(rest) = trimmed.strip_prefix("## ") {
            let name = rest.trim();
            if !name.is_empty() {
                return Some(name.to_owned());
            }
        }
    }
    None
}

fn insert_quote_lines_at(lines: &mut Vec<String>, pos: usize, quote_lines: &[String]) -> usize {
    let mut idx = pos.min(lines.len());
    if idx > 0 && !lines[idx - 1].trim().is_empty() {
        lines.insert(idx, String::new());
        idx += 1;
    }
    for ql in quote_lines {
        lines.insert(idx, ql.clone());
        idx += 1;
    }
    let end_line = idx.saturating_sub(1);
    if idx < lines.len() && !lines[idx].trim().is_empty() {
        lines.insert(idx, String::new());
    }
    end_line
}

pub fn insert_excerpt_into_note(
    note_path: &Path,
    ex: &Excerpt,
    target: &ExcerptTarget,
    cursor_line: Option<usize>,
) -> Result<(String, usize), String> {
    if !note_path.exists() {
        return Ok(("笔记".into(), 0));
    }
    let orig = std::fs::read_to_string(note_path).map_err(|e| format!("读取笔记失败：{e}"))?;
    let (fm, body) = markdown::split_frontmatter(&orig);
    let mut lines: Vec<String> = body.lines().map(|s| s.to_owned()).collect();
    let mut quote_lines: Vec<String> = ex
        .quote
        .lines()
        .map(|l| format!("> {}", l.trim()))
        .collect();
    quote_lines.push(format!(
        "> — [第 {} 页]({}) <!-- {} -->",
        ex.page + 1,
        ex.note_link,
        ex.id
    ));

    let effective_target = match target {
        ExcerptTarget::CursorOrLastEdit if cursor_line.is_none() => {
            ExcerptTarget::Section("阅读摘录".into())
        }
        other => other.clone(),
    };

    let (loc_label, end_line) = match effective_target {
        ExcerptTarget::CursorOrLastEdit => {
            let li = cursor_line.unwrap_or(0);
            let clamped = if lines.is_empty() {
                0
            } else {
                li.min(lines.len().saturating_sub(1))
            };
            let sec = current_section_at_line(&lines, clamped);
            let insert_pos = if lines.is_empty() { 0 } else { clamped + 1 };
            let end = insert_quote_lines_at(&mut lines, insert_pos, &quote_lines);
            let label = match sec {
                Some(s) => format!("上次编辑处（{s}）"),
                None => format!("上次编辑处（第 {} 行）", clamped + 1),
            };
            (label, end)
        }
        ExcerptTarget::Section(sec_name) => {
            let clean = sec_name.trim();
            let heading = format!("## {clean}");
            if let Some(h_idx) = lines.iter().position(|l| l.trim() == heading) {
                let next_sec = lines[h_idx + 1..]
                    .iter()
                    .position(|l| l.trim().starts_with("## "))
                    .map(|off| h_idx + 1 + off)
                    .unwrap_or(lines.len());
                let mut insert_pos = next_sec;
                while insert_pos > h_idx + 1 && lines[insert_pos - 1].trim().is_empty() {
                    insert_pos -= 1;
                }
                let end = insert_quote_lines_at(&mut lines, insert_pos, &quote_lines);
                (format!("「{clean}」"), end)
            } else {
                if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                    lines.push(String::new());
                }
                lines.push(heading);
                lines.push(String::new());
                let tail = lines.len();
                let end = insert_quote_lines_at(&mut lines, tail, &quote_lines);
                (format!("「{clean}」"), end)
            }
        }
    };

    let mut updated = fm;
    updated.push_str(&lines.join("\n"));
    if !updated.ends_with('\n') {
        updated.push('\n');
    }
    let parent = note_path.parent().ok_or("无效笔记路径")?;
    let tmp = parent.join(format!(".papershelf-note.tmp.{}", std::process::id()));
    std::fs::write(&tmp, updated).map_err(|e| format!("写入笔记临时文件失败：{e}"))?;
    if std::fs::rename(&tmp, note_path).is_err() {
        std::fs::copy(&tmp, note_path).map_err(|e| format!("保存笔记失败：{e}"))?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok((loc_label, end_line))
}

pub fn append_excerpt_to_note(note_path: &Path, ex: &Excerpt) -> Result<(), String> {
    insert_excerpt_into_note(note_path, ex, &ExcerptTarget::CursorOrLastEdit, None).map(|_| ())
}

impl Shelf {
    pub(super) fn selection_info(&self) -> Option<(usize, Vec<pdf::Rect>, String)> {
        let (k, a, b) = self.selection.as_ref()?;
        let t = self.tiles.get(k)?;
        let lo = *a.min(b);
        let hi = *a.max(b);
        let rects = t.rects(lo, hi);
        let text: String = t.text_slice(lo, hi);
        if rects.is_empty() {
            return None;
        }
        Some((k.index, rects, text))
    }

    pub(super) fn create_text_annot(
        &mut self,
        kind: pdf::AnnotKind,
        color: [u8; 4],
        contents: String,
        open_edit_after: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(v) = self.views.get(&self.focus) else {
            return;
        };
        if v.mode != 0 {
            self.error = "仅原文 PDF 支持写入标准批注，译文选区仅可复制".into();
            return;
        }
        let path = v.path.clone();
        let Some((page, rects, _text)) = self.selection_info() else {
            self.error = "请先在原文页面选择文字".into();
            return;
        };
        let id = make_id("ps-ann");
        let new = pdf::NewAnnot {
            page,
            kind,
            rects,
            color,
            contents: contents.clone(),
            id: id.clone(),
        };
        self.selection = None;
        self.selecting = false;
        if open_edit_after {
            self.notes = true;
            self.notes_tab = 0;
            self.pending_edit_annot_id = Some((path.clone(), page, id));
            self.annot_edit_input.update(cx, |inp, cx| {
                inp.replace_text_in_range(None, &contents, w, cx);
            });
        }
        if self.tx.try_send(Job::AddAnnot(path, new)).is_err() {
            self.error = "批注写入服务不可用".into();
        } else {
            self.error = "正在写入标准 PDF 批注…".into();
        }
    }

    pub(super) fn create_box_annot(&mut self, page: usize, rect: pdf::Rect) {
        let Some(v) = self.views.get(&self.focus) else {
            return;
        };
        if v.mode != 0 {
            self.error = "仅原文 PDF 支持框选批注".into();
            return;
        }
        if (rect[2] - rect[0]).abs() < 0.01 || (rect[3] - rect[1]).abs() < 0.01 {
            return;
        }
        let norm = [
            rect[0].min(rect[2]).clamp(0., 1.),
            rect[1].min(rect[3]).clamp(0., 1.),
            rect[0].max(rect[2]).clamp(0., 1.),
            rect[1].max(rect[3]).clamp(0., 1.),
        ];
        let color = COLORS[self.annot_color.min(COLORS.len() - 1)].1;
        let new = pdf::NewAnnot {
            page,
            kind: pdf::AnnotKind::Square,
            rects: vec![norm],
            color,
            contents: String::new(),
            id: make_id("ps-box"),
        };
        if self.tx.try_send(Job::AddAnnot(v.path.clone(), new)).is_err() {
            self.error = "批注写入服务不可用".into();
        } else {
            self.error = "正在写入框选批注…".into();
        }
    }

    pub(super) fn ensure_excerpts_loaded(&mut self, paper_id: usize) {
        let uid = self.papers[paper_id].uid.clone();
        if !self.excerpts_cache.contains_key(&uid) {
            let items = load_excerpts(&self.papers[paper_id].folder);
            self.excerpts_cache.insert(uid, items);
        }
    }

    pub(super) fn create_excerpt_from_selection(&mut self, cx: &mut Context<Self>) {
        self.create_excerpt_from_selection_to(ExcerptTarget::CursorOrLastEdit, cx);
    }

    pub(super) fn current_note_excerpt_targets(&self) -> (String, Vec<String>) {
        let id = self.focus;
        let (lines, cursor_line) = if let Some(ed) = self.note_editor.as_ref().filter(|e| e.paper_id == id) {
            (ed.lines.clone(), ed.editing_line.or(ed.last_edited_line))
        } else if let Some(np) = self.papers.get(id).and_then(|p| p.note_path()) {
            let raw = std::fs::read_to_string(&np).unwrap_or_default();
            let (_, body) = markdown::split_frontmatter(&raw);
            (body.lines().map(|s| s.to_owned()).collect::<Vec<_>>(), None)
        } else {
            (Vec::new(), None)
        };
        let default_hint = cursor_line
            .map(|li| {
                current_section_at_line(&lines, li)
                    .unwrap_or_else(|| format!("第 {} 行", li + 1))
            })
            .unwrap_or_else(|| "阅读摘录".into());
        let mut sections = extract_note_sections_from_lines(&lines);
        if !sections.iter().any(|s| s == "阅读摘录") {
            sections.push("阅读摘录".into());
        }
        (default_hint, sections)
    }

    pub(super) fn create_excerpt_from_selection_to(
        &mut self,
        target: ExcerptTarget,
        cx: &mut Context<Self>,
    ) {
        let _ = self.create_excerpt_inner(target, cx);
    }

    fn create_excerpt_inner(
        &mut self,
        target: ExcerptTarget,
        cx: &mut Context<Self>,
    ) -> Option<(usize, String, String, PathBuf)> {
        let id = self.focus;
        let Some(v) = self.views.get(&id) else {
            return None;
        };
        if v.mode != 0 {
            self.error = "仅原文 PDF 支持创建带回链的摘录，译文选区仅可复制".into();
            return None;
        }
        let pdf_path = v.path.clone();
        let Some((page, rects, quote)) = self.selection_info() else {
            self.error = "请先在原文页面选择要摘录的文字".into();
            return None;
        };
        let trimmed = quote.trim().to_owned();
        if trimmed.is_empty() {
            return None;
        }
        let uid = self.papers[id].uid.clone();
        let folder = self.papers[id].folder.clone();
        let note_path = self.papers[id].note_path();
        let ex_id = make_id("ex");
        let note_link = format!("papershelf://jump/{uid}?v=original&p={}&id={ex_id}", page + 1);
        let ex = Excerpt {
            id: ex_id.clone(),
            uid: uid.clone(),
            version: "original".into(),
            page,
            rects: rects.clone(),
            quote: trimmed.clone(),
            note_link,
            created_at: now_unix(),
        };
        let _ = self.sync_note_editing_line_from_input(cx);
        self.flush_note_save_sync(false);
        let cursor_line = self
            .note_editor
            .as_ref()
            .filter(|e| e.paper_id == id)
            .and_then(|e| e.editing_line.or(e.last_edited_line));
        let mut items = load_excerpts(&folder);
        items.push(ex.clone());
        if let Err(e) = save_excerpts(&folder, &items) {
            self.error = e;
            return None;
        }
        let note_msg = if let Some(np) = note_path.as_ref() {
            self.push_note_undo(id, "摘录到笔记");
            match insert_excerpt_into_note(np, &ex, &target, cursor_line) {
                Ok((loc_label, end_line)) => {
                    if self.note_editor.as_ref().is_some_and(|e| e.paper_id == id) {
                        self.note_editor = None;
                    }
                    self.ensure_note_loaded(id);
                    if let Some(ed) = self.note_editor.as_mut().filter(|e| e.paper_id == id) {
                        ed.last_edited_line = Some(end_line);
                    }
                    format!("已摘录到{loc_label}")
                }
                Err(e) => {
                    self.error = format!("摘录写入笔记失败：{e}");
                    self.excerpts_cache.insert(uid, items);
                    return None;
                }
            }
        } else {
            "已保存摘录".into()
        };
        // Sync-highlight the excerpted passage on the original PDF
        let hl_color = COLORS[self.annot_color.min(COLORS.len() - 1)].1;
        let _ = self.tx.try_send(Job::AddAnnot(
            pdf_path,
            pdf::NewAnnot {
                page,
                kind: pdf::AnnotKind::Highlight,
                rects: rects.clone(),
                color: hl_color,
                contents: format!("[摘录] {}", crate::short(&trimmed, 80)),
                id: format!("ps-ex-{ex_id}"),
            },
        ));
        cx.write_to_clipboard(ClipboardItem::new_string(format!(
            "> {trimmed}\n> — 第 {} 页",
            page + 1
        )));
        self.excerpts_cache.insert(uid, items);
        self.trigger_flash_rect(page, rects, cx);
        self.selection = None;
        self.selecting = false;
        self.excerpt_section_menu = false;
        self.notes = true;
        if self.notes_split && self.notes_tab != 2 {
            self.notes_bottom_tab = 2;
        } else {
            self.notes_tab = 2;
        }
        self.error = format!("{note_msg}（已同步高亮 PDF，第 {} 页，Ctrl+Z 可撤销）", page + 1);
        note_path.map(|np| (id, ex_id, trimmed, np))
    }

    pub(super) fn trigger_flash_rect(
        &mut self,
        page: usize,
        rects: Vec<pdf::Rect>,
        cx: &mut Context<Self>,
    ) {
        if rects.is_empty() {
            return;
        }
        self.flash_rect = Some((page, rects));
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(1600))
                .await;
            let _ = this.update(cx, |s, cx| {
                if s.flash_rect.as_ref().is_some_and(|(p, _)| *p == page) {
                    s.flash_rect = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn jump_to_note_ref(
        &mut self,
        page: usize,
        ex_id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let id = self.focus;
        if let Some(v) = self.views.get_mut(&id) {
            v.jump_to_page(page);
        }
        self.maybe_sync_pair(false);
        if let Some(eid) = ex_id {
            self.ensure_excerpts_loaded(id);
            let uid = self.papers[id].uid.clone();
            if let Some(rects) = self
                .excerpts_cache
                .get(&uid)
                .and_then(|list| list.iter().find(|e| e.id == eid))
                .map(|e| e.rects.clone())
            {
                self.trigger_flash_rect(page.saturating_sub(1), rects, cx);
            }
        }
    }

    pub(super) fn create_bilingual_excerpt_from_selection(
        &mut self,
        target: ExcerptTarget,
        cx: &mut Context<Self>,
    ) {
        let Some((paper_id, ex_id, trimmed, note_path)) = self.create_excerpt_inner(target, cx)
        else {
            return;
        };
        let cleaned = crate::translate::clean_selection_text(&trimmed);
        let engine = self.tools.prefs.translate_engine;
        let (prov_name, base_url, api_key_ref, api_key, model) =
            self.resolve_translate_api_credentials();
        let glossary = self.translate.glossary.clone();
        let db = crate::translate::ecdict_path();
        self.error = "已写入原文摘录，正在后台补充中文译文…".into();
        let (tx, rx) = async_channel::bounded::<Result<String, String>>(1);
        std::thread::spawn(move || {
            let res = crate::translate::translate_selection_sync(
                &cleaned,
                engine,
                &base_url,
                &model,
                &api_key,
                &prov_name,
                &api_key_ref,
                &glossary,
                &db,
            )
            .map(|(zh, _, _)| zh);
            let _ = tx.send_blocking(res);
        });
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.recv().await {
                let _ = this.update(cx, |s, cx| {
                    match res {
                        Ok(zh) if !zh.trim().is_empty() => {
                            let _ = s.sync_note_editing_line_from_input(cx);
                            s.flush_note_save_sync(false);
                            if let Ok(raw) = std::fs::read_to_string(&note_path) {
                                let marker = format!("id={ex_id}");
                                let mut lines: Vec<String> =
                                    raw.lines().map(str::to_owned).collect();
                                if let Some(pos) = lines.iter().position(|l| l.contains(&marker)) {
                                    s.push_note_undo(paper_id, "补充双语译文");
                                    let zh_clean = zh
                                        .trim()
                                        .lines()
                                        .map(str::trim)
                                        .filter(|l| !l.is_empty())
                                        .collect::<Vec<_>>()
                                        .join(" ");
                                    lines.insert(pos, format!("> *译：{zh_clean}*"));
                                    let updated = format!("{}\n", lines.join("\n"));
                                    if crate::markdown::write_atomic_file(
                                        &note_path,
                                        updated.as_bytes(),
                                    )
                                    .is_ok()
                                    {
                                        if s.note_editor
                                            .as_ref()
                                            .is_some_and(|e| e.paper_id == paper_id)
                                        {
                                            s.note_editor = None;
                                        }
                                        s.ensure_note_loaded(paper_id);
                                        s.error = "已补充中文译文到摘录卡片（Ctrl+Z 可撤销）".into();
                                    }
                                }
                            }
                        }
                        Ok(_) => {
                            s.error = "译文为空，保留原文摘录".into();
                        }
                        Err(e) => {
                            s.error = format!("双语摘录译文获取失败（已保留原文）：{e}");
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn excerpt_annot_to_note(
        &mut self,
        page: usize,
        rect: pdf::Rect,
        text: &str,
        cx: &mut Context<Self>,
    ) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        let id = self.focus;
        let uid = self.papers[id].uid.clone();
        let folder = self.papers[id].folder.clone();
        let Some(np) = self.papers[id].note_path() else {
            self.error = "该论文暂无笔记文件".into();
            return;
        };
        let _ = self.sync_note_editing_line_from_input(cx);
        self.flush_note_save_sync(false);
        let ex_id = make_id("ex");
        let note_link = format!("papershelf://jump/{uid}?v=original&p={}&id={ex_id}", page + 1);
        let ex = Excerpt {
            id: ex_id,
            uid: uid.clone(),
            version: "original".into(),
            page,
            rects: vec![rect],
            quote: trimmed.to_owned(),
            note_link,
            created_at: now_unix(),
        };
        let mut items = load_excerpts(&folder);
        items.push(ex.clone());
        let _ = save_excerpts(&folder, &items);
        self.excerpts_cache.insert(uid, items);
        self.push_note_undo(id, "批注摘录到笔记");
        match append_excerpt_to_note(&np, &ex) {
            Ok(()) => {
                if self.note_editor.as_ref().is_some_and(|e| e.paper_id == id) {
                    self.note_editor = None;
                }
                self.ensure_note_loaded(id);
                self.notes = true;
                if self.notes_split && self.notes_tab != 2 {
                    self.notes_bottom_tab = 2;
                } else {
                    self.notes_tab = 2;
                }
                self.error = format!("已摘录到笔记（第 {} 页）", page + 1);
            }
            Err(e) => {
                self.error = format!("写入笔记失败：{e}");
            }
        }
    }

    pub(super) fn ensure_doc_annots_scanned(&mut self, path: &Path) {
        if !self.doc_annots.contains_key(path) && !self.doc_annots_loading.contains(path) {
            self.doc_annots_loading.insert(path.to_path_buf());
            let _ = self.tx.try_send(Job::ScanAnnots(path.to_path_buf()));
        }
    }

    pub(super) fn begin_edit_annot(
        &mut self,
        path: PathBuf,
        page: usize,
        annot_idx: usize,
        current_text: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.notes = true;
        self.notes_tab = 0;
        self.selected_annot = Some((path.clone(), page, annot_idx));
        self.editing_annot = Some((path, page, annot_idx));
        self.annot_edit_input.update(cx, |inp, cx| {
            inp.replace_text_in_range(None, current_text, w, cx);
        });
        self.annot_edit_input.focus_handle(cx).focus(w);
    }

    pub(super) fn submit_edit_annot(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some((path, page, idx)) = self.editing_annot.take() else {
            return;
        };
        let text = self.annot_edit_input.read(cx).content.trim().to_owned();
        if self
            .tx
            .try_send(Job::UpdateAnnot(path, page, idx, text, None))
            .is_err()
        {
            self.error = "批注更新服务不可用".into();
        } else {
            self.error = "正在保存批注修改…".into();
        }
        self.keyboard.focus(w);
    }

    pub(super) fn annot_sidebar(&mut self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let id = self.focus;
        self.ensure_excerpts_loaded(id);
        if self.notes_tab == 1 {
            self.notes_tab = 2;
        }
        if self.notes_bottom_tab == 1 {
            self.notes_bottom_tab = 2;
        }
        if self.notes_split && self.notes_bottom_tab == self.notes_tab {
            self.notes_bottom_tab = if self.notes_tab == 2 { 0 } else { 2 };
        }
        let top_tab = self.notes_tab;
        let bot_tab = self.notes_bottom_tab;
        let split = self.notes_split;

        let mut outer = col()
            .id("notes-pane")
            .w(px(width))
            .min_w_0()
            .flex_shrink_0()
            .h_full()
            .bg(theme::canvas_bg())
            .overflow_hidden();

        let top_bar = self.render_sidebar_tab_bar(false, top_tab, split, cx);
        let top_body = self.render_sidebar_tab_body(top_tab, cx);

        if !split {
            outer = outer
                .p_3()
                .gap_2()
                .child(top_bar)
                .child(top_body);
        } else {
            let bot_bar = self.render_sidebar_tab_bar(true, bot_tab, split, cx);
            let bot_body = self.render_sidebar_tab_body(bot_tab, cx);
            outer = outer
                .child(
                    col()
                        .flex_1()
                        .min_h_0()
                        .p_2p5()
                        .gap_1p5()
                        .overflow_hidden()
                        .child(top_bar)
                        .child(top_body),
                )
                .child(div().w_full().h(px(1.)).bg(theme::color(LINE)).flex_shrink_0())
                .child(
                    col()
                        .flex_1()
                        .min_h_0()
                        .p_2p5()
                        .gap_1p5()
                        .overflow_hidden()
                        .child(bot_bar)
                        .child(bot_body),
                );
        }

        outer.into_any_element()
    }

    fn render_sidebar_tab_bar(
        &self,
        is_bottom: bool,
        active_tab: usize,
        split: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut track = seg_track().flex_wrap();
        for (idx, (label, target)) in [
            ("批注", 0usize),
            ("笔记", 2),
            ("翻译", 3),
            ("AI", 4),
            ("专题", 5),
        ]
        .into_iter()
        .enumerate()
        {
            let bid = SharedString::from(if is_bottom {
                format!("ntab-bot-{idx}")
            } else {
                format!("ntab-top-{idx}")
            });
            let active = active_tab == target;
            track = track.child(
                seg_item(cx, bid, label, active, move |s, _| {
                    if is_bottom {
                        if s.notes_split && s.notes_tab == target {
                            s.notes_tab = s.notes_bottom_tab;
                        }
                        s.notes_bottom_tab = target;
                    } else {
                        if s.notes_split && s.notes_bottom_tab == target {
                            s.notes_bottom_tab = s.notes_tab;
                        }
                        s.notes_tab = target;
                    }
                })
                .h(px(26.))
                .px(px(8.)),
            );
        }
        let mut bar = row()
            .flex_shrink_0()
            .flex_wrap()
            .min_w_0()
            .gap_1p5()
            .items_center()
            .child(track)
            .child(div().flex_1());
        if !is_bottom {
            bar = bar.child(
                tool_button(
                    cx,
                    "ntab-split-toggle",
                    if split { "单栏" } else { "双开" },
                    split,
                    |s, _| {
                        s.notes_split = !s.notes_split;
                        if s.notes_split && s.notes_bottom_tab == s.notes_tab {
                            s.notes_bottom_tab = if s.notes_tab == 2 { 0 } else { 2 };
                        }
                    },
                )
                .h(px(28.))
                .px(px(8.))
                .text_size(theme::font(-1.5)),
            );
        }
        bar
    }

    fn render_sidebar_tab_body(&mut self, tab: usize, cx: &mut Context<Self>) -> AnyElement {
        match tab {
            0 => self.render_annot_tab_view(cx),
            2 => col().flex_1().min_h_0().overflow_hidden().child(self.note_editor_view(cx)).into_any_element(),
            3 => col().flex_1().min_h_0().overflow_hidden().child(self.translate_sidebar_view(cx)).into_any_element(),
            4 => col().flex_1().min_h_0().overflow_hidden().child(self.ai_sidebar_view(cx)).into_any_element(),
            5 => self.render_topic_note_view(cx),
            _ => col().flex_1().min_h_0().overflow_hidden().child(self.note_editor_view(cx)).into_any_element(),
        }
    }

    fn render_annot_tab_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let id = self.focus;
        let v = &self.views[&id];
        let is_orig = v.mode == 0;
        let path = v.path.clone();
        let cur_page = v.page;
        let all_pages = self.annot_all_pages;
        if all_pages {
            self.ensure_doc_annots_scanned(&path);
        }

        let mut toolbox = col()
            .id("annot-toolbox")
            .flex_shrink_0()
            .p_2p5()
            .gap_2()
            .rounded_xl()
            .border_1()
            .border_color(theme::color(LINE))
            .bg(theme::surface())
            .shadow_xs();

        if !is_orig {
            toolbox = toolbox.child(
                row()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(muted("译文只读"))
                    .child(primary_button(cx, "annot-tb-orig", "切换原文", move |s, _| {
                        s.pair_view = None;
                        s.open(id, 0);
                    })),
            );
        } else {
            let mut color_row = row()
                .gap_1()
                .flex_wrap()
                .items_center()
                .p_1()
                .rounded_lg()
                .bg(theme::canvas_bg());
            for (ci, &(name, rgba, hex)) in COLORS.iter().enumerate() {
                let active = self.annot_color == ci;
                color_row = color_row.child(
                    row()
                        .id(("annot-tb-color", ci))
                        .px_1p5()
                        .py_1()
                        .gap_1()
                        .items_center()
                        .rounded_full()
                        .cursor_pointer()
                        .when(active, |d| {
                            d.bg(theme::pill_active())
                                .shadow_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                        })
                        .hover(|d| d.bg(theme::pill_active()))
                        .child(
                            div()
                                .p(px(1.5))
                                .rounded_full()
                                .border_1()
                                .border_color(if active {
                                    theme::color(ACC)
                                } else {
                                    rgba_color_transparent()
                                })
                                .child(
                                    div()
                                        .w(px(13.))
                                        .h(px(13.))
                                        .rounded_full()
                                        .bg(rgb(hex))
                                        .shadow_xs(),
                                ),
                        )
                        .child(
                            div()
                                .text_size(theme::font(-2.))
                                .text_color(if active {
                                    theme::color(INK)
                                } else {
                                    theme::color(SUB)
                                })
                                .child(name),
                        )
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.annot_color = ci;
                            if s.selection_info().is_some() {
                                s.create_text_annot(
                                    pdf::AnnotKind::Highlight,
                                    rgba,
                                    String::new(),
                                    false,
                                    w,
                                    cx,
                                );
                            }
                            cx.notify();
                        })),
                );
            }
            let cur_tool = self.annot_tool;
            let tool_btn = |cx: &mut Context<Self>,
                            bid: &'static str,
                            label: &'static str,
                            kind: pdf::AnnotKind| {
                let active = cur_tool == Some(kind);
                div()
                    .id(bid)
                    .px_2()
                    .py_1()
                    .rounded_lg()
                    .bg(if active {
                        theme::navy()
                    } else {
                        theme::tool_bg()
                    })
                    .text_color(if active {
                        rgb(0xffffff)
                    } else {
                        theme::color(INK)
                    })
                    .when(active, |d| d.font_weight(FontWeight::MEDIUM).shadow_xs())
                    .text_size(theme::font(-2.))
                    .cursor_pointer()
                    .hover(|d| {
                        if active {
                            d.bg(theme::navy_hover())
                        } else {
                            d.bg(theme::tool_hover_bg()).text_color(theme::color(ACC))
                        }
                    })
                    .child(label)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if s.selection_info().is_some() {
                            let rgba = COLORS[s.annot_color.min(COLORS.len() - 1)].1;
                            let open_edit = matches!(kind, pdf::AnnotKind::Text);
                            s.create_text_annot(kind, rgba, String::new(), open_edit, w, cx);
                        } else if s.annot_tool == Some(kind) {
                            s.annot_tool = None;
                            s.error.clear();
                        } else {
                            s.annot_tool = Some(kind);
                            s.box_mode = false;
                            s.snip_mode = false;
                            s.hand = false;
                            s.box_drag = None;
                            s.error = format!("已开启「{label}」工具：在原文拖选文字即可自动标注（再点一次或按 Esc 退出）");
                        }
                        cx.notify();
                    }))
            };
            let actions_row = row()
                .gap_1()
                .flex_wrap()
                .items_center()
                .child(tool_btn(cx, "annot-tb-hl", "高亮", pdf::AnnotKind::Highlight))
                .child(tool_btn(cx, "annot-tb-ul", "下划线", pdf::AnnotKind::Underline))
                .child(tool_btn(cx, "annot-tb-st", "删除线", pdf::AnnotKind::Strikeout))
                .child(tool_btn(cx, "annot-tb-tx", "写批注", pdf::AnnotKind::Text))
                .child(
                    tool_button(cx, "annot-tb-box", "框选", self.box_mode, |s, _| {
                        s.box_mode = !s.box_mode;
                        if s.box_mode {
                            s.annot_tool = None;
                            s.snip_mode = false;
                            s.hand = false;
                            s.pan = None;
                            s.selecting = false;
                            s.selection = None;
                        } else {
                            s.box_drag = None;
                        }
                    })
                    .h(px(26.))
                    .px(px(8.))
                    .text_size(theme::font(-2.)),
                )
                .child(
                    tool_button(cx, "annot-tb-snip", "截屏", self.snip_mode, |s, _| {
                        s.snip_mode = !s.snip_mode;
                        if s.snip_mode {
                            s.annot_tool = None;
                            s.box_mode = false;
                            s.hand = false;
                            s.pan = None;
                            s.selecting = false;
                            s.selection = None;
                        }
                    })
                    .h(px(26.))
                    .px(px(8.))
                    .text_size(theme::font(-2.)),
                );
            toolbox = toolbox.child(color_row).child(actions_row);
        }

        let entries: Vec<(usize, pdf::PdfAnnot)> = if all_pages {
            self.doc_annots.get(&path).cloned().unwrap_or_else(|| {
                self.tiles
                    .iter()
                    .filter(|(k, _)| k.clip.is_none() && k.path == path)
                    .flat_map(|(k, t)| t.annots.iter().cloned().map(move |a| (k.index, a)))
                    .collect()
            })
        } else {
            self.tiles
                .iter()
                .find(|(k, _)| k.clip.is_none() && k.path == path && k.index == cur_page)
                .map(|(_, t)| t.annots.iter().cloned().map(|a| (cur_page, a)).collect())
                .unwrap_or_default()
        };

        let p_scan = path.clone();
        let scope_row = row()
            .flex_shrink_0()
            .justify_between()
            .items_center()
            .child(
                seg_track()
                    .child(
                        seg_item(cx, "annot-scope-page", "本页", !all_pages, |s, _| {
                            s.annot_all_pages = false;
                        })
                        .h(px(24.))
                        .px(px(9.)),
                    )
                    .child(
                        seg_item(cx, "annot-scope-all", "全篇", all_pages, move |s, _| {
                            s.annot_all_pages = true;
                            s.ensure_doc_annots_scanned(&p_scan);
                        })
                        .h(px(24.))
                        .px(px(9.)),
                    ),
            )
            .child(muted(format!("{} 条", entries.len())));

        let mut list = col()
            .id("annot-cards-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_1p5();

        if entries.is_empty() {
            list = list.child(muted(if all_pages && self.doc_annots_loading.contains(&path) {
                "扫描中…"
            } else {
                "暂无批注"
            }));
        }

        for (ci, (a_page, annot)) in entries.into_iter().enumerate() {
            let a_idx = annot.index;
            let a_rect = annot.rect;
            let a_text = annot.contents.clone();
            let a_text_edit = annot.contents.clone();
            let a_text_ex = annot.contents.clone();
            let p_click = path.clone();
            let p_edit = path.clone();
            let p_del = path.clone();
            let is_sel = self.selected_annot.as_ref() == Some(&(path.clone(), a_page, a_idx));
            let is_editing = self.editing_annot.as_ref() == Some(&(path.clone(), a_page, a_idx));
            let hex = ((annot.color[0] as u32) << 16)
                | ((annot.color[1] as u32) << 8)
                | (annot.color[2] as u32);
            let kind_label = if all_pages {
                format!("{} · P.{}", pdf::AnnotKind::label_from_subtype(annot.subtype), a_page + 1)
            } else {
                pdf::AnnotKind::label_from_subtype(annot.subtype).to_owned()
            };
            let mut card = col()
                .id(("annot-card", ci))
                .p_2p5()
                .gap_1()
                .rounded_lg()
                .border_1()
                .border_color(if is_sel {
                    theme::color(ACC)
                } else {
                    theme::color(LINE)
                })
                .bg(if is_sel {
                    theme::color(SOFT)
                } else {
                    theme::surface()
                })
                .shadow_xs()
                .cursor_pointer()
                .child(
                    row()
                        .gap_1p5()
                        .items_center()
                        .child(
                            div()
                                .w(px(11.))
                                .h(px(11.))
                                .rounded_full()
                                .bg(rgb(hex))
                                .shadow_xs()
                                .flex_shrink_0(),
                        )
                        .child(
                            div()
                                .text_size(theme::font(-2.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(kind_label),
                        )
                        .child(div().flex_1())
                        .when(is_orig && !a_text_ex.trim().is_empty(), |d| {
                            d.child(
                                div()
                                    .id(("annot-ex-btn", ci))
                                    .px_1()
                                    .text_size(theme::font(-2.))
                                    .text_color(theme::color(ACC))
                                    .cursor_pointer()
                                    .child("摘录")
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        cx.stop_propagation();
                                        s.excerpt_annot_to_note(a_page, a_rect, &a_text_ex, cx);
                                        cx.notify();
                                    })),
                            )
                        })
                        .when(is_orig, |d| {
                            d.child(
                                div()
                                    .id(("annot-edit-btn", ci))
                                    .px_1()
                                    .text_size(theme::font(-2.))
                                    .text_color(theme::color(ACC))
                                    .cursor_pointer()
                                    .child("编辑")
                                    .on_click(cx.listener(move |s, _, w, cx| {
                                        cx.stop_propagation();
                                        s.begin_edit_annot(
                                            p_edit.clone(),
                                            a_page,
                                            a_idx,
                                            &a_text_edit,
                                            w,
                                            cx,
                                        );
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id(("annot-del-btn", ci))
                                    .px_1()
                                    .text_size(theme::font(-2.))
                                    .text_color(theme::color(SUB))
                                    .hover(|d| d.text_color(rgb(0xd64545)))
                                    .cursor_pointer()
                                    .child("删除")
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        cx.stop_propagation();
                                        if s.editing_annot.as_ref()
                                            == Some(&(p_del.clone(), a_page, a_idx))
                                        {
                                            s.editing_annot = None;
                                        }
                                        if s.tx
                                            .try_send(Job::DeleteAnnot(
                                                p_del.clone(),
                                                a_page,
                                                a_idx,
                                            ))
                                            .is_err()
                                        {
                                            s.error = "批注删除服务不可用".into();
                                        } else {
                                            s.error = "正在删除批注…".into();
                                        }
                                        cx.notify();
                                    })),
                            )
                        }),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        s.selected_annot = Some((p_click.clone(), a_page, a_idx));
                        if let Some(view) = s.views.get_mut(&id) {
                            if view.page != a_page {
                                view.jump_to_page(a_page);
                            }
                        }
                        s.flash_rect = Some((a_page, vec![a_rect]));
                        s.maybe_sync_pair(false);
                        if e.click_count == 2 && is_orig {
                            s.begin_edit_annot(p_click.clone(), a_page, a_idx, &a_text, w, cx);
                        }
                        cx.notify();
                    }),
                );
            if is_editing {
                card = card
                    .child(
                        div()
                            .border_1()
                            .border_color(theme::color(ACC))
                            .rounded_md()
                            .bg(theme::surface())
                            .overflow_hidden()
                            .child(self.annot_edit_input.clone()),
                    )
                    .child(
                        row()
                            .gap_1()
                            .justify_end()
                            .child(button(cx, ("annot-cancel", ci), "取消", false, |s, _| {
                                s.editing_annot = None;
                            }))
                            .child(
                                row()
                                    .id(("annot-save", ci))
                                    .px_2()
                                    .py_0p5()
                                    .rounded_md()
                                    .bg(theme::color(ACC))
                                    .text_color(white())
                                    .text_size(theme::font(-2.))
                                    .cursor_pointer()
                                    .child("保存")
                                    .on_click(cx.listener(|s, _, w, cx| {
                                        s.submit_edit_annot(w, cx);
                                        cx.notify();
                                    })),
                            ),
                    );
            } else if !annot.contents.trim().is_empty() {
                card = card.child(
                    div()
                        .text_size(theme::font(-1.))
                        .child(annot.contents.clone()),
                );
            }
            list = list.child(card);
        }

        col()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .gap_2()
            .child(toolbox)
            .child(scope_row)
            .child(list)
            .into_any_element()
    }

    pub(super) fn flush_topic_note_sync(&mut self, cx: &Context<Self>) {
        self.topic_note.save_task = None;
        if let Some(li) = self.topic_note.editing_line {
            let txt = self.topic_line_input.read(cx).content.to_string();
            if li < self.topic_note.lines.len() && self.topic_note.lines[li] != txt {
                self.topic_note.lines[li] = txt;
                self.topic_note.dirty = true;
            }
        }
        if self.topic_note.dirty && !self.topic_note.topic_name.is_empty() {
            let full = self.topic_note.lines.join("\n") + "\n";
            if let Ok(p) =
                save_topic_note_atomic(&library::root(), &self.topic_note.topic_name, &full)
            {
                self.topic_note.last_mtime = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
                self.topic_note.file_path = Some(p);
                self.topic_note.dirty = false;
                self.topic_note.status = "已保存".into();
            }
        }
    }

    pub(super) fn schedule_topic_note_save(&mut self, cx: &mut Context<Self>) {
        self.topic_note.save_task = Some(cx.spawn(async |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(1200))
                .await;
            let _ = this.update(cx, |s, cx| {
                s.flush_topic_note_sync(cx);
                cx.notify();
            });
        }));
    }

    fn push_topic_undo(&mut self) {
        if self
            .topic_note
            .undo_stack
            .last()
            .is_some_and(|prev| prev == &self.topic_note.lines)
        {
            return;
        }
        self.topic_note.undo_stack.push(self.topic_note.lines.clone());
        if self.topic_note.undo_stack.len() > 50 {
            self.topic_note.undo_stack.remove(0);
        }
        self.topic_note.redo_stack.clear();
    }

    fn topic_undo(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(prev) = self.topic_note.undo_stack.pop() else {
            return false;
        };
        self.topic_note.redo_stack.push(self.topic_note.lines.clone());
        self.topic_note.lines = prev;
        self.topic_note.dirty = true;
        if let Some(li) = self.topic_note.editing_line {
            let body_start = topic_body_start(&self.topic_note.lines);
            let idx = li
                .max(body_start)
                .min(self.topic_note.lines.len().saturating_sub(1));
            self.topic_note.editing_line = Some(idx);
            let line_text = self.topic_note.lines.get(idx).cloned().unwrap_or_default();
            self.topic_line_input.update(cx, |inp, cx| {
                inp.set_content_at(&line_text, line_text.len(), cx);
            });
            self.topic_line_input.focus_handle(cx).focus(w);
        }
        self.flush_topic_note_sync(cx);
        self.topic_note.status = "已撤销".into();
        true
    }

    fn topic_redo(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(next) = self.topic_note.redo_stack.pop() else {
            return false;
        };
        self.topic_note.undo_stack.push(self.topic_note.lines.clone());
        self.topic_note.lines = next;
        self.topic_note.dirty = true;
        if let Some(li) = self.topic_note.editing_line {
            let body_start = topic_body_start(&self.topic_note.lines);
            let idx = li
                .max(body_start)
                .min(self.topic_note.lines.len().saturating_sub(1));
            self.topic_note.editing_line = Some(idx);
            let line_text = self.topic_note.lines.get(idx).cloned().unwrap_or_default();
            self.topic_line_input.update(cx, |inp, cx| {
                inp.set_content_at(&line_text, line_text.len(), cx);
            });
            self.topic_line_input.focus_handle(cx).focus(w);
        }
        self.flush_topic_note_sync(cx);
        self.topic_note.status = "已重做".into();
        true
    }

    fn topic_wikilink_matches(
        &self,
        cx: &Context<Self>,
    ) -> Option<(usize, usize, Vec<(String, String)>)> {
        self.topic_note.editing_line?;
        let inp = self.topic_line_input.read(cx);
        let cur = inp.cursor_offset().min(inp.content.len());
        let before = &inp.content[..cur];
        let open = before.rfind("[[")?;
        let query = &before[open + 2..];
        if query.contains("]]") || query.contains('\n') {
            return None;
        }
        let q = query.trim().to_lowercase();
        let mut out: Vec<(String, String)> = Vec::new();
        for p in &self.papers {
            let folder = p
                .folder
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.title.clone());
            if q.is_empty()
                || p.title.to_lowercase().contains(&q)
                || folder.to_lowercase().contains(&q)
            {
                let insert = format!("[[论文/{folder}/{folder}|{folder}]]");
                out.push((p.title.clone(), insert));
                if out.len() >= 6 {
                    break;
                }
            }
        }
        for t in &self.topics {
            if out.len() >= 8 {
                break;
            }
            if q.is_empty() || t.to_lowercase().contains(&q) {
                out.push((format!("# {t}"), format!("[[{t}]]")));
            }
        }
        (!out.is_empty()).then_some((open, cur, out))
    }

    fn apply_topic_wikilink(
        &mut self,
        open: usize,
        cur: usize,
        insert: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(li) = self.topic_note.editing_line else {
            return;
        };
        self.push_topic_undo();
        let old = self.topic_line_input.read(cx).content.to_string();
        let a = open.min(old.len());
        let b = cur.min(old.len()).max(a);
        let mut next = String::with_capacity(old.len() + insert.len());
        next.push_str(&old[..a]);
        next.push_str(insert);
        let new_cursor = next.len();
        next.push_str(&old[b..]);
        if li < self.topic_note.lines.len() {
            self.topic_note.lines[li] = next.clone();
        }
        self.topic_note.dirty = true;
        self.topic_line_input.update(cx, |inp, cx| {
            inp.set_content_at(&next, new_cursor, cx);
        });
        self.topic_line_input.focus_handle(cx).focus(w);
        self.schedule_topic_note_save(cx);
    }

    pub(super) fn sync_topic_editing_line_from_input(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(li) = self.topic_note.editing_line else {
            return false;
        };
        if li >= self.topic_note.lines.len() {
            return false;
        }
        let text = self.topic_line_input.read(cx).content.to_string();
        if text.contains('\n') || text.contains('\r') {
            self.push_topic_undo();
            let norm = text.replace("\r\n", "\n").replace('\r', "\n");
            let parts: Vec<String> = norm.split('\n').map(str::to_owned).collect();
            let last_idx = li + parts.len().saturating_sub(1);
            let last_line = parts.last().cloned().unwrap_or_default();
            self.topic_note.lines.splice(li..=li, parts);
            self.topic_note.editing_line = Some(last_idx);
            self.topic_note.dirty = true;
            self.topic_line_input.update(cx, |inp, cx| {
                inp.set_content_at(&last_line, last_line.len(), cx);
            });
            return true;
        }
        if self.topic_note.lines[li] != text {
            self.topic_note.lines[li] = text;
            self.topic_note.dirty = true;
            return true;
        }
        false
    }

    pub(super) fn start_edit_topic_line(
        &mut self,
        li: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.flush_topic_note_sync(cx);
        self.push_topic_undo();
        if li >= self.topic_note.lines.len() {
            self.topic_note.lines.push(String::new());
        }
        let body_start = topic_body_start(&self.topic_note.lines);
        let target_idx = li
            .max(body_start)
            .min(self.topic_note.lines.len().saturating_sub(1));
        let line_text = self.topic_note.lines[target_idx].clone();
        self.topic_note.editing_line = Some(target_idx);
        self.topic_line_input.update(cx, |inp, cx| {
            inp.set_content_at(&line_text, line_text.len(), cx);
        });
        self.topic_line_input.focus_handle(cx).focus(w);
    }

    pub(super) fn topic_handle_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(li) = self.topic_note.editing_line else {
            return false;
        };
        let key = e.keystroke.key.as_str();
        if e.keystroke.modifiers.control {
            if key == "s" {
                self.flush_topic_note_sync(cx);
                return true;
            }
            if key == "z" && !e.keystroke.modifiers.shift {
                return self.topic_undo(w, cx);
            }
            if key == "y" || (key == "z" && e.keystroke.modifiers.shift) {
                return self.topic_redo(w, cx);
            }
            return false;
        }
        if e.keystroke.modifiers.alt {
            return false;
        }
        let body_start = topic_body_start(&self.topic_note.lines);
        match key {
            "tab" => {
                if let Some((open, cur, matches)) = self.topic_wikilink_matches(cx) {
                    if let Some((_, insert)) = matches.first() {
                        self.apply_topic_wikilink(open, cur, insert, w, cx);
                        return true;
                    }
                }
                false
            }
            "enter" => {
                if li < self.topic_note.lines.len() {
                    self.push_topic_undo();
                    let (cur_text, offset) = {
                        let inp = self.topic_line_input.read(cx);
                        (inp.content.to_string(), inp.cursor_offset())
                    };
                    let split_at = offset.min(cur_text.len());
                    let before = cur_text[..split_at].to_owned();
                    let after = cur_text[split_at..].to_owned();
                    self.topic_note.lines[li] = before;
                    let next_li = li + 1;
                    self.topic_note.lines.insert(next_li, after.clone());
                    self.topic_note.editing_line = Some(next_li);
                    self.topic_note.dirty = true;
                    self.topic_line_input.update(cx, |inp, cx| {
                        inp.set_content_at(&after, 0, cx);
                    });
                    self.topic_line_input.focus_handle(cx).focus(w);
                    self.flush_topic_note_sync(cx);
                }
                true
            }
            "backspace" => {
                let (cur_text, at_start) = {
                    let inp = self.topic_line_input.read(cx);
                    (
                        inp.content.to_string(),
                        inp.cursor_offset() == 0 && inp.is_selection_empty(),
                    )
                };
                if at_start && li > body_start && li < self.topic_note.lines.len() {
                    self.push_topic_undo();
                    let prev_len = self.topic_note.lines[li - 1].len();
                    self.topic_note.lines[li - 1].push_str(&cur_text);
                    self.topic_note.lines.remove(li);
                    let merged = self.topic_note.lines[li - 1].clone();
                    self.topic_note.editing_line = Some(li - 1);
                    self.topic_note.dirty = true;
                    self.topic_line_input.update(cx, |inp, cx| {
                        inp.set_content_at(&merged, prev_len, cx);
                    });
                    self.topic_line_input.focus_handle(cx).focus(w);
                    self.flush_topic_note_sync(cx);
                    return true;
                }
                false
            }
            "up" if li > body_start => {
                self.start_edit_topic_line(li - 1, w, cx);
                true
            }
            "down" if li + 1 < self.topic_note.lines.len() => {
                self.start_edit_topic_line(li + 1, w, cx);
                true
            }
            _ => false,
        }
    }

    pub(super) fn load_topic_note(&mut self, topic: &str) {
        let root = library::root();
        let path = resolve_topic_note_path(&root, topic);
        let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let raw = std::fs::read_to_string(&path).unwrap_or_else(|_| {
            format!("# {topic}\n\n## 核心脉络与共识\n\n## 方法对比\n\n## 开放问题与灵感\n")
        });
        let mut lines: Vec<String> = raw.lines().map(str::to_owned).collect();
        if lines.is_empty() {
            lines.push(format!("# {topic}"));
        }
        self.topic_note.topic_name = topic.to_owned();
        self.topic_note.file_path = Some(path);
        self.topic_note.last_mtime = mtime;
        self.topic_note.save_task = None;
        self.topic_note.lines = lines;
        self.topic_note.editing_line = None;
        self.topic_note.dirty = false;
        self.topic_note.menu_open = false;
        self.topic_note.undo_stack.clear();
        self.topic_note.redo_stack.clear();
        self.topic_note.status = "已同步".into();
    }

    pub(super) fn sync_topic_paper_list(&mut self, cx: &mut Context<Self>) {
        self.flush_topic_note_sync(cx);
        let cur_topic = self.topic_note.topic_name.clone();
        if cur_topic.is_empty() {
            return;
        }
        self.push_topic_undo();
        let entries: Vec<(String, String)> = self
            .papers
            .iter()
            .filter(|p| {
                if cur_topic == "未分类文献" {
                    p.topics.is_empty()
                } else {
                    p.topics.iter().any(|t| t == &cur_topic)
                }
            })
            .map(|p| {
                let folder = p
                    .folder
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.title.clone());
                let st = if p.status.trim().is_empty() {
                    "待阅读".to_owned()
                } else {
                    p.status.trim().to_owned()
                };
                (folder, st)
            })
            .collect();
        let (added, updated) = sync_topic_papers_into_lines(&mut self.topic_note.lines, &entries);
        if added > 0 || updated > 0 {
            self.topic_note.dirty = true;
            self.flush_topic_note_sync(cx);
            self.topic_note.status = match (added, updated) {
                (a, 0) => format!("同步 +{a} 篇"),
                (0, u) => format!("更新 {u} 项状态"),
                (a, u) => format!("+{a} 篇 / 改 {u} 项"),
            };
        } else {
            self.topic_note.status = "清单已最新".into();
        }
    }

    pub(super) fn create_excerpt_to_topic_from_selection(&mut self, cx: &mut Context<Self>) {
        let id = self.focus;
        let Some(v) = self.views.get(&id) else {
            return;
        };
        if v.mode != 0 {
            self.error = "仅原文 PDF 支持摘录到专题，译文选区仅可复制".into();
            return;
        }
        let Some((page, rects, quote)) = self.selection_info() else {
            self.error = "请先在原文页面选择要摘录的文字".into();
            return;
        };
        let cleaned = translate::clean_selection_text(&quote).trim().to_owned();
        if cleaned.is_empty() {
            return;
        }
        let uid = self.papers[id].uid.clone();
        let folder = self.papers[id].folder.clone();
        let folder_name = folder
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.papers[id].title.clone());
        let ex_id = make_id("ex");
        let note_link = format!("papershelf://jump/{uid}?v=original&p={}&id={ex_id}", page + 1);
        let ex = Excerpt {
            id: ex_id.clone(),
            uid: uid.clone(),
            version: "original".into(),
            page,
            rects,
            quote: cleaned.clone(),
            note_link: note_link.clone(),
            created_at: now_unix(),
        };
        let mut items = load_excerpts(&folder);
        items.push(ex);
        if let Err(e) = save_excerpts(&folder, &items) {
            self.error = e;
            return;
        }
        let topic = self.papers[id]
            .topics
            .first()
            .cloned()
            .or_else(|| {
                (!self.topic_note.topic_name.is_empty()).then(|| self.topic_note.topic_name.clone())
            })
            .unwrap_or_else(|| "未分类文献".into());
        if self.topic_note.topic_name == topic {
            self.flush_topic_note_sync(cx);
        }
        let root = library::root();
        let path = resolve_topic_note_path(&root, &topic);
        let raw = std::fs::read_to_string(&path).unwrap_or_else(|_| {
            format!("# {topic}\n\n## 核心脉络与共识\n\n## 方法对比\n\n## 开放问题与灵感\n")
        });
        let mut lines: Vec<String> = raw.lines().map(str::to_owned).collect();
        let quote_line = format!("> {}", cleaned.replace('\n', " "));
        let cite_line = format!(
            "> —— [[论文/{folder_name}/{folder_name}|{folder_name}]] · [第 {} 页]({note_link})",
            page + 1
        );
        // Insert under "## 核心脉络与共识" if present, otherwise append to end.
        if let Some(h_idx) = lines
            .iter()
            .position(|l| l.trim().starts_with("## ") && l.contains("核心脉络"))
        {
            let mut ins = h_idx + 1;
            while ins < lines.len() && !lines[ins].trim().starts_with("## ") {
                ins += 1;
            }
            lines.insert(ins, String::new());
            lines.insert(ins, cite_line);
            lines.insert(ins, quote_line);
        } else {
            if !lines.last().is_some_and(|l| l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(quote_line);
            lines.push(cite_line);
        }
        let full = lines.join("\n") + "\n";
        match save_topic_note_atomic(&root, &topic, &full) {
            Ok(_) => {
                if self.topic_note.topic_name == topic {
                    self.load_topic_note(&topic);
                    self.topic_note.status = "已写入摘录".into();
                }
                self.selection = None;
                self.selecting = false;
                self.excerpt_section_menu = false;
                self.error = format!("已摘录到专题「{topic}」· 第 {} 页", page + 1);
            }
            Err(e) => {
                self.error = e;
            }
        }
    }

    fn render_topic_inline_line(
        &self,
        text: &str,
        li: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let spans = markdown::parse_inline_spans(text);
        let mut line_row = row().flex_wrap().items_center().gap_x(px(2.)).min_w_0();
        for (si, sp) in spans.into_iter().enumerate() {
            let el: AnyElement = match sp {
                markdown::InlineSpan::Text(t) => div()
                    .min_w_0()
                    .whitespace_normal()
                    .child(t)
                    .into_any_element(),
                markdown::InlineSpan::Bold(t) => div()
                    .min_w_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .whitespace_normal()
                    .child(t)
                    .into_any_element(),
                markdown::InlineSpan::Italic(t) => div()
                    .min_w_0()
                    .italic()
                    .text_color(theme::color(SUB))
                    .whitespace_normal()
                    .child(t)
                    .into_any_element(),
                markdown::InlineSpan::Code(t) => div()
                    .px_1()
                    .rounded_sm()
                    .bg(theme::color(SOFT))
                    .text_size(theme::font(-2.))
                    .child(t)
                    .into_any_element(),
                markdown::InlineSpan::Strike(t) => div()
                    .min_w_0()
                    .line_through()
                    .text_color(theme::color(SUB))
                    .child(t)
                    .into_any_element(),
                markdown::InlineSpan::Math(t) => div()
                    .px_1()
                    .rounded_sm()
                    .bg(theme::color(SOFT))
                    .text_color(theme::color(ACC))
                    .text_size(theme::font(-2.))
                    .child(t)
                    .into_any_element(),
                markdown::InlineSpan::WikiLink { label, target, .. } => row()
                    .id(("topic-wlink", li * 200 + si))
                    .max_w_full()
                    .min_w_0()
                    .items_center()
                    .gap_1p5()
                    .px_2()
                    .py(px(4.))
                    .rounded_md()
                    .bg(theme::surface())
                    .border_l_2()
                    .border_color(rgb(0x8a63c7))
                    .text_color(theme::color(INK))
                    .text_size(theme::font(-1.5))
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .hover(|d| d.bg(theme::color(SOFT)))
                    .child(
                        div()
                            .w(px(6.))
                            .h(px(6.))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(rgb(0x8a63c7)),
                    )
                    .child(div().min_w_0().whitespace_normal().child(label))
                    .child(
                        div()
                            .flex_shrink_0()
                            .px(px(4.))
                            .py(px(0.5))
                            .rounded_sm()
                            .bg(rgb(0xf2ecf9))
                            .text_size(theme::font(-3.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(0x7c54b8))
                            .child("↗"),
                    )
                    .on_click(cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        let needle = wikilink_stem_lower(&target);
                        if needle == "论文书架" {
                            s.flush_topic_note_sync(cx);
                            s.active = None;
                        } else if needle == "知识结构树" {
                            s.flush_topic_note_sync(cx);
                            s.open_graph_modal();
                        } else if let Some(pid) = s.resolve_wikilink_paper(&target) {
                            s.flush_topic_note_sync(cx);
                            s.open(pid, 0);
                        } else if let Some(topic_name) =
                            s.topics.iter().find(|t| t.to_lowercase() == needle).cloned()
                        {
                            s.flush_topic_note_sync(cx);
                            s.load_topic_note(&topic_name);
                        } else {
                            s.start_edit_topic_line(li, w, cx);
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
                markdown::InlineSpan::Link { label, url, page } => div()
                    .id(("topic-link", li * 200 + si))
                    .px_1()
                    .rounded_sm()
                    .bg(theme::color(SOFT))
                    .text_color(theme::color(ACC))
                    .text_size(theme::font(-1.5))
                    .cursor_pointer()
                    .hover(|d| d.underline())
                    .child(label)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        if let Some((uid_opt, pg, ex_id)) = parse_jump_url(&url) {
                            if let Some(uid) = uid_opt {
                                if let Some(pid) = s.papers.iter().position(|p| p.uid == uid) {
                                    if s.focus != pid {
                                        s.flush_topic_note_sync(cx);
                                        s.open(pid, 0);
                                    }
                                }
                            }
                            s.jump_to_note_ref(pg, ex_id.as_deref(), cx);
                        } else if let Some(pg) = page {
                            s.jump_to_note_ref(pg, None, cx);
                        } else if url.starts_with("http://") || url.starts_with("https://") {
                            cx.open_url(&url);
                        } else {
                            s.start_edit_topic_line(li, w, cx);
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            };
            line_row = line_row.child(el);
        }
        line_row.into_any_element()
    }

    fn render_topic_note_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let id = self.focus;
        let root = library::root();
        let candidates = discover_topic_candidates(&root, &self.papers[id].topics, &self.topics);
        if self.topic_note.topic_name.is_empty()
            || (self.topic_note.bound_paper != Some(id) && !self.topic_note.dirty)
        {
            self.topic_note.bound_paper = Some(id);
            let preferred = self.papers[id]
                .topics
                .first()
                .cloned()
                .or_else(|| candidates.first().cloned())
                .unwrap_or_else(|| "未分类文献".into());
            if self.topic_note.topic_name != preferred {
                self.load_topic_note(&preferred);
            }
        } else if !self.topic_note.dirty && self.topic_note.editing_line.is_none() {
            if let Some(ref fp) = self.topic_note.file_path {
                if let Ok(cur_mtime) = std::fs::metadata(fp).and_then(|m| m.modified()) {
                    if self.topic_note.last_mtime.is_some_and(|prev| cur_mtime > prev) {
                        let t = self.topic_note.topic_name.clone();
                        self.load_topic_note(&t);
                        self.topic_note.status = "已外部同步".into();
                    }
                }
            }
        }

        let cur_topic = self.topic_note.topic_name.clone();
        let menu_open = self.topic_note.menu_open;
        let dirty = self.topic_note.dirty;
        let papers_collapsed = self.topic_note.papers_collapsed;
        let status_txt = if dirty {
            "未保存".to_owned()
        } else {
            self.topic_note.status.clone()
        };

        // Collect all papers belonging to the active topic (newest first, then title)
        let mut topic_papers: Vec<(usize, String, String, bool)> = self
            .papers
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                if cur_topic == "未分类文献" {
                    p.topics.is_empty()
                } else {
                    p.topics.iter().any(|t| t == &cur_topic)
                }
            })
            .map(|(pid, p)| {
                let yr: String = p.date.chars().take(4).collect();
                let yr = if yr.len() == 4 && yr.chars().all(|c| c.is_ascii_digit()) {
                    yr
                } else {
                    String::new()
                };
                (pid, p.title.clone(), yr, pid == id)
            })
            .collect();
        topic_papers.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| b.2.cmp(&a.2)).then_with(|| a.1.cmp(&b.1)));
        let topic_paper_count = topic_papers.len();

        let header = row()
            .flex_shrink_0()
            .gap_1p5()
            .items_center()
            .child(
                row()
                    .id("topic-note-dd")
                    .flex_1()
                    .min_w_0()
                    .h(px(30.))
                    .px_2p5()
                    .gap_1p5()
                    .justify_between()
                    .items_center()
                    .rounded_lg()
                    .cursor_pointer()
                    .bg(theme::surface())
                    .border_1()
                    .border_color(if menu_open {
                        rgb(0xd4942a)
                    } else {
                        theme::color(LINE)
                    })
                    .hover(|d| d.bg(theme::color(SOFT)))
                    .child(
                        row()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .px_1p5()
                                    .py(px(1.))
                                    .flex_shrink_0()
                                    .rounded_sm()
                                    .bg(rgb(0xf7e7c4))
                                    .text_color(rgb(0x9a6210))
                                    .text_size(theme::font(-2.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("#"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(theme::font(-0.5))
                                    .text_color(theme::color(INK))
                                    .child(short(&cur_topic, 22)),
                            ),
                    )
                    .child(muted(if menu_open { "▴" } else { "▾" }))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.topic_note.menu_open = !s.topic_note.menu_open;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .text_size(theme::font(-2.5))
                    .text_color(if dirty { rgb(0xc86d44) } else { theme::color(SUB) })
                    .child(status_txt),
            )
            .child(
                button(cx, "topic-save-btn", "保存", dirty, |s, cx| {
                    s.flush_topic_note_sync(cx);
                    s.topic_note.editing_line = None;
                })
                .h(px(28.))
                .px(px(9.)),
            );

        let mut wrap = col()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .gap_2()
            .child(header);

        if menu_open {
            let mut dd = col()
                .id("topic-note-dd-list")
                .flex_shrink_0()
                .max_h(px(160.))
                .overflow_y_scroll()
                .p_1()
                .gap_0p5()
                .rounded_md()
                .bg(theme::surface())
                .border_1()
                .border_color(theme::color(ACC))
                .shadow_sm();
            for (ti, tname) in candidates.into_iter().enumerate() {
                let active = tname == cur_topic;
                let t_pick = tname.clone();
                dd = dd.child(
                    row()
                        .id(("topic-opt", ti))
                        .px_2()
                        .py_1()
                        .justify_between()
                        .items_center()
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(if active { theme::color(SOFT) } else { theme::surface() })
                        .hover(|d| d.bg(theme::color(SOFT)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(theme::font(-1.))
                                .text_color(if active {
                                    theme::color(ACC)
                                } else {
                                    theme::color(INK)
                                })
                                .child(tname),
                        )
                        .when(active, |d| d.child(div().text_color(theme::color(ACC)).child("✓")))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.flush_topic_note_sync(cx);
                            s.load_topic_note(&t_pick);
                            cx.notify();
                        })),
                );
            }
            wrap = wrap.child(dd);
        }

        // Same-topic papers quick-jump card (warm paper base + multi-color jewel accents)
        let mut papers_card = col()
            .flex_shrink_0()
            .rounded_lg()
            .bg(theme::color(BG))
            .border_1()
            .border_color(theme::color(LINE))
            .px_2p5()
            .py_2()
            .gap_1p5()
            .child(
                row()
                    .id("topic-papers-toggle")
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .child(
                        row()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_size(theme::font(-2.))
                                    .text_color(rgb(0xb87a1c))
                                    .child(if papers_collapsed { "▸" } else { "▾" }),
                            )
                            .child(
                                div()
                                    .text_size(theme::font(-1.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::color(INK))
                                    .child("同专题论文"),
                            )
                            .child(
                                div()
                                    .px_1p5()
                                    .py(px(1.))
                                    .rounded_full()
                                    .bg(rgb(0xf5e8cc))
                                    .text_size(theme::font(-2.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(0x8c5a14))
                                    .child(format!("{topic_paper_count} 篇")),
                            ),
                    )
                    .child(
                        row()
                            .items_center()
                            .gap_1p5()
                            .when(!papers_collapsed, |d| {
                                d.child(
                                    div()
                                        .id("topic-sync-list-btn")
                                        .px_1p5()
                                        .py(px(1.5))
                                        .rounded_sm()
                                        .bg(theme::surface())
                                        .border_1()
                                        .border_color(theme::color(LINE))
                                        .text_size(theme::font(-2.5))
                                        .text_color(rgb(0x8c5a14))
                                        .cursor_pointer()
                                        .hover(|h| h.bg(theme::color(SOFT)))
                                        .child("同步清单")
                                        .on_click(cx.listener(|s, _, _, cx| {
                                            cx.stop_propagation();
                                            s.sync_topic_paper_list(cx);
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(
                                div()
                                    .text_size(theme::font(-2.5))
                                    .text_color(theme::color(SUB))
                                    .child(if papers_collapsed { "展开" } else { "收起" }),
                            ),
                    )
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.topic_note.papers_collapsed = !s.topic_note.papers_collapsed;
                        cx.notify();
                    })),
            );

        if !papers_collapsed {
            let filter_q = self.topic_paper_filter.read(cx).content.trim().to_lowercase();
            if topic_paper_count > 5 {
                papers_card = papers_card.child(
                    div()
                        .h(px(26.))
                        .px_2()
                        .rounded_md()
                        .bg(theme::surface())
                        .border_1()
                        .border_color(theme::color(LINE))
                        .flex()
                        .items_center()
                        .text_size(theme::font(-2.))
                        .child(self.topic_paper_filter.clone()),
                );
            }
            let filtered_papers: Vec<(usize, String, String, bool)> = topic_papers
                .into_iter()
                .filter(|(_, ptitle, pyr, _)| {
                    filter_q.is_empty()
                        || ptitle.to_lowercase().contains(&filter_q)
                        || pyr.contains(&filter_q)
                })
                .collect();
            if filtered_papers.is_empty() {
                papers_card = papers_card.child(
                    div()
                        .py_1()
                        .text_size(theme::font(-2.))
                        .text_color(theme::color(SUB))
                        .child(if filter_q.is_empty() {
                            "该专题下暂无其他论文"
                        } else {
                            "未找到匹配的同专题论文"
                        }),
                );
            } else {
                let mut plist = col()
                    .id("topic-papers-scroll")
                    .max_h(px(160.))
                    .overflow_y_scroll()
                    .gap(px(3.));
                for (pi, (pid, ptitle, pyr, is_cur)) in filtered_papers.into_iter().enumerate() {
                    let tip_title = ptitle.clone();
                    plist = plist.child(
                        row()
                            .id(("topic-paper-open", pi))
                            .items_center()
                            .gap_1p5()
                            .px_2()
                            .py(px(5.))
                            .rounded_md()
                            .cursor_pointer()
                            .when(is_cur, |d| {
                                d.bg(theme::color(SOFT))
                                    .border_l_2()
                                    .border_color(rgb(0xd4942a))
                            })
                            .when(!is_cur, |d| {
                                d.bg(theme::surface())
                                    .border_1()
                                    .border_color(theme::color(LINE))
                                    .hover(|h| h.bg(theme::color(SOFT)))
                            })
                            .tooltip(move |_, cx| {
                                cx.new(|_| list::TitleTooltip(tip_title.clone())).into()
                            })
                            .child(
                                div()
                                    .w(px(6.))
                                    .h(px(6.))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .bg(if is_cur {
                                        rgb(0xd4942a)
                                    } else {
                                        rgb(0x4ca66b)
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(theme::font(-1.5))
                                    .when(is_cur, |d| {
                                        d.font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme::color(INK))
                                    })
                                    .when(!is_cur, |d| {
                                        d.text_color(theme::color(INK))
                                            .hover(|h| h.text_color(theme::color(ACC)))
                                    })
                                    .child(ptitle),
                            )
                            .when(is_cur, |d| {
                                d.child(
                                    div()
                                        .flex_shrink_0()
                                        .px_1p5()
                                        .py(px(1.))
                                        .rounded_full()
                                        .bg(rgb(0xd4942a))
                                        .text_size(theme::font(-3.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(white())
                                        .child("当前"),
                                )
                            })
                            .when(!is_cur && !pyr.is_empty(), |d| {
                                d.child(
                                    div()
                                        .flex_shrink_0()
                                        .px_1p5()
                                        .py(px(1.))
                                        .rounded_sm()
                                        .bg(rgb(0xeaf4ec))
                                        .text_size(theme::font(-2.5))
                                        .text_color(rgb(0x2f7548))
                                        .child(pyr),
                                )
                            })
                            .when(!is_cur, |d| {
                                d.child(
                                    div()
                                        .flex_shrink_0()
                                        .px_1()
                                        .py(px(1.))
                                        .rounded_sm()
                                        .bg(rgb(0xf7ece6))
                                        .text_size(theme::font(-2.5))
                                        .text_color(rgb(0xb85a32))
                                        .child("↗"),
                                )
                            })
                            .on_click(cx.listener(move |s, _, _, cx| {
                                cx.stop_propagation();
                                s.flush_topic_note_sync(cx);
                                s.open(pid, 0);
                                cx.notify();
                            })),
                    );
                }
                papers_card = papers_card.child(plist);
            }
        }
        wrap = wrap.child(papers_card);

        // Hide YAML frontmatter (--- ... ---) in display while preserving it intact in self.topic_note.lines
        let body_start = topic_body_start(&self.topic_note.lines);

        // Seamless paper-surface Markdown synthesis editor
        let editing_idx = self.topic_note.editing_line;
        let lines_snapshot = self.topic_note.lines.clone();
        let line_count = lines_snapshot.len();
        let wl_popup = self.topic_wikilink_matches(cx);
        let mut lines_box = col()
            .id("topic-note-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_3()
            .py_2p5()
            .gap(px(4.))
            .rounded_lg()
            .border_1()
            .border_color(theme::color(LINE))
            .bg(theme::color(BG));

        let mut in_code_fence = false;
        let mut li = body_start;
        while li < line_count {
            let line = &lines_snapshot[li];
            let trimmed = line.trim();
            // Markdown table block (header + |---| separator + data rows) when none of its lines is being edited
            if !in_code_fence
                && li + 1 < line_count
                && trimmed.contains('|')
                && is_table_sep_line(lines_snapshot[li + 1].trim())
            {
                let mut end = li + 2;
                while end < line_count {
                    let t = lines_snapshot[end].trim();
                    if t.is_empty() || !t.contains('|') {
                        break;
                    }
                    end += 1;
                }
                let editing_inside = editing_idx.is_some_and(|e| e >= li && e < end);
                if !editing_inside {
                    let headers = split_table_cells(trimmed);
                    let col_n = headers.len().max(1);
                    let mut tbl = col()
                        .w_full()
                        .my_1()
                        .rounded_md()
                        .overflow_hidden()
                        .border_1()
                        .border_color(theme::color(LINE))
                        .bg(theme::surface());
                    let hdr_li = li;
                    let mut hrow = row()
                        .id(("topic-line", hdr_li))
                        .w_full()
                        .bg(theme::color(SOFT))
                        .border_b_1()
                        .border_color(theme::color(LINE))
                        .cursor_text()
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.start_edit_topic_line(hdr_li, w, cx);
                            cx.notify();
                        }));
                    for cell in headers {
                        hrow = hrow.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .px_2()
                                .py_1()
                                .text_size(theme::font(-1.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::color(INK))
                                .whitespace_normal()
                                .child(cell),
                        );
                    }
                    tbl = tbl.child(hrow);
                    for r_idx in (li + 2)..end {
                        let cells = split_table_cells(lines_snapshot[r_idx].trim());
                        let mut drow = row()
                            .id(("topic-line", r_idx))
                            .w_full()
                            .when(r_idx + 1 < end, |d| {
                                d.border_b_1().border_color(theme::color(LINE))
                            })
                            .cursor_text()
                            .hover(|h| h.bg(theme::color(BG)))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                cx.stop_propagation();
                                s.start_edit_topic_line(r_idx, w, cx);
                                cx.notify();
                            }));
                        for ci in 0..col_n {
                            let ctext = cells.get(ci).cloned().unwrap_or_default();
                            let inline = self.render_topic_inline_line(&ctext, r_idx, cx);
                            drow = drow.child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .px_2()
                                    .py_1()
                                    .text_size(theme::font(-1.5))
                                    .text_color(theme::color(INK))
                                    .child(inline),
                            );
                        }
                        tbl = tbl.child(drow);
                    }
                    lines_box = lines_box.child(tbl);
                    li = end;
                    continue;
                }
            }
            if trimmed.starts_with("```") {
                in_code_fence = !in_code_fence;
                if editing_idx != Some(li) {
                    let fence_label = trimmed.trim_start_matches('`').trim().to_owned();
                    let cur_li = li;
                    lines_box = lines_box.child(
                        div()
                            .id(("topic-line", cur_li))
                            .w_full()
                            .px_2()
                            .py(px(1.))
                            .text_size(theme::font(-2.5))
                            .text_color(theme::color(SUB))
                            .cursor_text()
                            .child(if fence_label.is_empty() {
                                "```".to_owned()
                            } else {
                                format!("代码块 · {fence_label}")
                            })
                            .on_click(cx.listener(move |s, _, w, cx| {
                                cx.stop_propagation();
                                s.start_edit_topic_line(cur_li, w, cx);
                                cx.notify();
                            })),
                    );
                    li += 1;
                    continue;
                }
            }
            let is_h1 = trimmed.starts_with("# ");
            let is_h2 = trimmed.starts_with("## ");
            let is_h3 = trimmed.starts_with("### ");
            if editing_idx == Some(li) {
                let mut ed_wrap = div()
                    .w_full()
                    .min_w_0()
                    .py(px(2.))
                    .text_size(if is_h1 {
                        theme::font(3.)
                    } else if is_h2 {
                        theme::font(1.)
                    } else if is_h3 {
                        theme::font(0.)
                    } else {
                        theme::font(-1.)
                    });
                if is_h1 || is_h2 || is_h3 {
                    ed_wrap = ed_wrap.font_weight(FontWeight::SEMIBOLD);
                }
                if is_h2 {
                    ed_wrap = ed_wrap.pt_2();
                } else if is_h3 {
                    ed_wrap = ed_wrap.pt_1();
                }
                lines_box = lines_box.child(ed_wrap.child(self.topic_line_input.clone()));
                if let Some((open, cur, ref matches)) = wl_popup {
                    let mut ac = col()
                        .w_full()
                        .p_1()
                        .gap(px(2.))
                        .rounded_md()
                        .bg(theme::surface())
                        .border_1()
                        .border_color(rgb(0x8a63c7))
                        .shadow_sm()
                        .child(
                            div()
                                .px_1p5()
                                .py(px(1.))
                                .text_size(theme::font(-3.))
                                .text_color(theme::color(SUB))
                                .child("插入双链（Tab 选第一项）"),
                        );
                    for (mi, (disp, ins)) in matches.iter().enumerate() {
                        let ins_click = ins.clone();
                        ac = ac.child(
                            row()
                                .id(("topic-wl-ac", mi))
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .cursor_pointer()
                                .items_center()
                                .gap_1p5()
                                .when(mi == 0, |d| d.bg(theme::color(SOFT)))
                                .hover(|h| h.bg(theme::color(SOFT)))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(theme::font(-1.5))
                                        .text_color(theme::color(INK))
                                        .child(disp.clone()),
                                )
                                .on_click(cx.listener(move |s, _, w, cx| {
                                    cx.stop_propagation();
                                    s.apply_topic_wikilink(open, cur, &ins_click, w, cx);
                                    cx.notify();
                                })),
                        );
                    }
                    lines_box = lines_box.child(ac);
                }
            } else if in_code_fence {
                let cur_li = li;
                lines_box = lines_box.child(
                    div()
                        .id(("topic-line", cur_li))
                        .w_full()
                        .px_2p5()
                        .py(px(2.))
                        .bg(theme::surface())
                        .border_l_2()
                        .border_color(theme::color(LINE))
                        .cursor_text()
                        .text_size(theme::font(-2.))
                        .text_color(theme::color(INK))
                        .whitespace_normal()
                        .child(line.clone())
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.start_edit_topic_line(cur_li, w, cx);
                            cx.notify();
                        })),
                );
            } else if trimmed == "---" || trimmed == "***" || trimmed == "___" {
                let cur_li = li;
                lines_box = lines_box.child(
                    div()
                        .id(("topic-line", cur_li))
                        .w_full()
                        .py_1p5()
                        .cursor_text()
                        .child(div().w_full().h(px(1.)).bg(theme::color(LINE)))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.start_edit_topic_line(cur_li, w, cx);
                            cx.notify();
                        })),
                );
            } else if let Some((checked, task_rest)) = trimmed
                .strip_prefix("- [ ] ")
                .map(|r| (false, r))
                .or_else(|| trimmed.strip_prefix("- [x] ").map(|r| (true, r)))
                .or_else(|| trimmed.strip_prefix("- [X] ").map(|r| (true, r)))
            {
                let inline = self.render_topic_inline_line(task_rest, li, cx);
                let cur_li = li;
                lines_box = lines_box.child(
                    row()
                        .id(("topic-line", cur_li))
                        .w_full()
                        .items_start()
                        .gap_1p5()
                        .pl_1()
                        .py(px(1.5))
                        .cursor_text()
                        .text_size(theme::font(-1.))
                        .child(
                            div()
                                .id(("topic-chk", cur_li))
                                .flex_shrink_0()
                                .cursor_pointer()
                                .text_color(if checked {
                                    rgb(0x2f7548)
                                } else {
                                    theme::color(SUB)
                                })
                                .child(if checked { "☑" } else { "☐" })
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    cx.stop_propagation();
                                    if let Some(orig) = s.topic_note.lines.get(cur_li).cloned() {
                                        s.push_topic_undo();
                                        let toggled = if checked {
                                            orig.replacen("- [x] ", "- [ ] ", 1)
                                                .replacen("- [X] ", "- [ ] ", 1)
                                        } else {
                                            orig.replacen("- [ ] ", "- [x] ", 1)
                                        };
                                        s.topic_note.lines[cur_li] = toggled;
                                        s.topic_note.dirty = true;
                                        s.flush_topic_note_sync(cx);
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .when(checked, |d| d.line_through().text_color(theme::color(SUB)))
                                .child(inline),
                        )
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.start_edit_topic_line(cur_li, w, cx);
                            cx.notify();
                        })),
                );
            } else if let Some((num_prefix, ol_rest)) = parse_ordered_list_item(trimmed) {
                let inline = self.render_topic_inline_line(ol_rest, li, cx);
                let cur_li = li;
                lines_box = lines_box.child(
                    row()
                        .id(("topic-line", cur_li))
                        .w_full()
                        .items_start()
                        .gap_1p5()
                        .pl_1()
                        .py(px(1.))
                        .cursor_text()
                        .text_size(theme::font(-1.))
                        .child(
                            div()
                                .flex_shrink_0()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(0xb87a1c))
                                .child(num_prefix),
                        )
                        .child(div().flex_1().min_w_0().child(inline))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.start_edit_topic_line(cur_li, w, cx);
                            cx.notify();
                        })),
                );
            } else if is_h1 {
                let heading = trimmed.trim_start_matches("# ").to_owned();
                lines_box = lines_box.child(
                    div()
                        .id(("topic-line", li))
                        .w_full()
                        .pb_1p5()
                        .mb_1()
                        .border_b_2()
                        .border_color(rgb(0xe8d9be))
                        .cursor_text()
                        .text_size(theme::font(3.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(INK))
                        .child(heading)
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.start_edit_topic_line(li, w, cx);
                            cx.notify();
                        })),
                );
            } else if is_h2 {
                let heading = trimmed.trim_start_matches("## ").to_owned();
                lines_box = lines_box.child(
                    row()
                        .id(("topic-line", li))
                        .w_full()
                        .items_center()
                        .gap_1p5()
                        .pt_2()
                        .pb(px(2.))
                        .cursor_text()
                        .child(
                            div()
                                .w(px(3.))
                                .h(px(14.))
                                .flex_shrink_0()
                                .rounded_full()
                                .bg(rgb(0xd4942a)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(theme::font(1.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::color(INK))
                                .child(heading),
                        )
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.start_edit_topic_line(li, w, cx);
                            cx.notify();
                        })),
                );
            } else if is_h3 {
                let heading = trimmed.trim_start_matches("### ").to_owned();
                lines_box = lines_box.child(
                    row()
                        .id(("topic-line", li))
                        .w_full()
                        .items_center()
                        .gap_1p5()
                        .pt_1()
                        .cursor_text()
                        .child(
                            div()
                                .w(px(6.))
                                .h(px(6.))
                                .flex_shrink_0()
                                .rounded_full()
                                .bg(rgb(0x4ca66b)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(theme::font(0.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::color(INK))
                                .child(heading),
                        )
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.start_edit_topic_line(li, w, cx);
                            cx.notify();
                        })),
                );
            } else if let Some(rest) = trimmed
                .strip_prefix("- ")
                .or_else(|| trimmed.strip_prefix("* "))
            {
                let inline = self.render_topic_inline_line(rest, li, cx);
                lines_box = lines_box.child(
                    row()
                        .id(("topic-line", li))
                        .w_full()
                        .items_start()
                        .gap_1p5()
                        .pl_1()
                        .py(px(1.))
                        .cursor_text()
                        .text_size(theme::font(-1.))
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_color(rgb(0xc86d44))
                                .child("•"),
                        )
                        .child(div().flex_1().min_w_0().child(inline))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.start_edit_topic_line(li, w, cx);
                            cx.notify();
                        })),
                );
            } else if let Some(qrest) = trimmed.strip_prefix("> ") {
                let inline = self.render_topic_inline_line(qrest, li, cx);
                lines_box = lines_box.child(
                    div()
                        .id(("topic-line", li))
                        .w_full()
                        .pl_2p5()
                        .pr_2()
                        .py_1()
                        .rounded_r_md()
                        .bg(rgb(0xfbf6ec))
                        .border_l_2()
                        .border_color(rgb(0xd4942a))
                        .cursor_text()
                        .text_size(theme::font(-1.))
                        .text_color(rgb(0x5c4a32))
                        .child(inline)
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.start_edit_topic_line(li, w, cx);
                            cx.notify();
                        })),
                );
            } else if trimmed.is_empty() {
                lines_box = lines_box.child(
                    div()
                        .id(("topic-line", li))
                        .w_full()
                        .h(px(12.))
                        .cursor_text()
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.start_edit_topic_line(li, w, cx);
                            cx.notify();
                        })),
                );
            } else {
                let inline = self.render_topic_inline_line(&line, li, cx);
                lines_box = lines_box.child(
                    div()
                        .id(("topic-line", li))
                        .w_full()
                        .py(px(1.))
                        .cursor_text()
                        .text_size(theme::font(-1.))
                        .text_color(theme::color(INK))
                        .child(inline)
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.start_edit_topic_line(li, w, cx);
                            cx.notify();
                        })),
                );
            }
            li += 1;
        }

        // Clickable empty canvas below content to continue writing naturally
        lines_box = lines_box.child(
            div()
                .id("topic-note-tail-pad")
                .w_full()
                .flex_1()
                .min_h(px(110.))
                .cursor_text()
                .on_click(cx.listener(move |s, _, w, cx| {
                    cx.stop_propagation();
                    let target = if s
                        .topic_note
                        .lines
                        .last()
                        .is_some_and(|l| l.trim().is_empty())
                    {
                        s.topic_note.lines.len().saturating_sub(1)
                    } else {
                        line_count
                    };
                    s.start_edit_topic_line(target, w, cx);
                    cx.notify();
                })),
        );

        wrap.child(lines_box).into_any_element()
    }
}

impl Shelf {
    pub(crate) fn resolve_wikilink_paper(&self, target: &str) -> Option<usize> {
        match_wikilink_paper(&self.papers, target)
    }
}

pub(crate) fn wikilink_stem_lower(target: &str) -> String {
    let base = target.split('#').next().unwrap_or(target).trim();
    let seg = base.rsplit(['/', '\\']).next().unwrap_or(base).trim();
    let stripped = seg
        .strip_suffix(".md")
        .or_else(|| seg.strip_suffix(".MD"))
        .or_else(|| seg.strip_suffix(".pdf"))
        .or_else(|| seg.strip_suffix(".PDF"))
        .unwrap_or(seg);
    stripped.trim().to_lowercase()
}

fn match_wikilink_paper(papers: &[Paper], target: &str) -> Option<usize> {
    let base = target.split('#').next().unwrap_or(target).trim();
    if base.is_empty() {
        return None;
    }
    let norm = base.replace('\\', "/");
    let norm_lower = norm.to_lowercase();
    let stem_lower = wikilink_stem_lower(target);
    if stem_lower.is_empty() {
        return None;
    }
    // 1. Exact match against paper folder name, note stem, PDF stem, or title.
    for (idx, p) in papers.iter().enumerate() {
        let folder_lower = p
            .folder
            .file_name()
            .map(|f| f.to_string_lossy().to_lowercase());
        if let Some(ref f) = folder_lower {
            if *f == stem_lower
                || norm_lower == format!("论文/{f}")
                || norm_lower.starts_with(&format!("论文/{f}/"))
            {
                return Some(idx);
            }
        }
        let note_stem = p
            .note_file
            .strip_suffix(".md")
            .or_else(|| p.note_file.strip_suffix(".MD"))
            .unwrap_or(&p.note_file)
            .to_lowercase();
        if !note_stem.is_empty() && note_stem == stem_lower {
            return Some(idx);
        }
        let pdf_stem = p
            .file
            .strip_suffix(".pdf")
            .or_else(|| p.file.strip_suffix(".PDF"))
            .unwrap_or(&p.file)
            .to_lowercase();
        if !pdf_stem.is_empty() && pdf_stem == stem_lower {
            return Some(idx);
        }
        if p.title.to_lowercase() == stem_lower || p.title_key == stem_lower {
            return Some(idx);
        }
    }
    // 2. Fallback: strip leading numeric prefix (e.g. "003 ") and match truncated title prefix.
    let stripped = stem_lower
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .trim();
    if stripped.len() >= 12 {
        if let Some(idx) = papers
            .iter()
            .position(|p| p.title.to_lowercase().starts_with(stripped))
        {
            return Some(idx);
        }
    }
    None
}

fn topic_body_start(lines: &[String]) -> usize {
    if lines.first().is_some_and(|l| l.trim() == "---") {
        lines
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, l)| l.trim() == "---")
            .map_or(0, |(k, _)| k + 1)
    } else {
        0
    }
}

fn parse_jump_url(url: &str) -> Option<(Option<String>, usize, Option<String>)> {
    let rest = url.strip_prefix("papershelf://jump/")?;
    let (uid_part, query) = rest.split_once('?')?;
    let uid = (!uid_part.trim().is_empty()).then(|| uid_part.trim().to_owned());
    let mut page_1: Option<usize> = None;
    let mut ex_id: Option<String> = None;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "p" {
                page_1 = v.parse::<usize>().ok();
            } else if k == "id" && !v.is_empty() {
                ex_id = Some(v.to_owned());
            }
        }
    }
    Some((uid, page_1?.saturating_sub(1), ex_id))
}

fn parse_ordered_list_item(trimmed: &str) -> Option<(String, &str)> {
    let dot = trimmed.find(". ")?;
    if dot == 0 || dot > 4 {
        return None;
    }
    let digits = &trimmed[..dot];
    if !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((format!("{digits}."), &trimmed[dot + 2..]))
}

fn is_table_sep_line(trimmed: &str) -> bool {
    if !trimmed.contains('|') || !trimmed.contains('-') {
        return false;
    }
    trimmed
        .chars()
        .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn split_table_cells(trimmed: &str) -> Vec<String> {
    let inner = trimmed
        .strip_prefix('|')
        .unwrap_or(trimmed)
        .strip_suffix('|')
        .unwrap_or(trimmed);
    inner.split('|').map(|c| c.trim().to_owned()).collect()
}

fn sync_topic_papers_into_lines(
    lines: &mut Vec<String>,
    entries: &[(String, String)],
) -> (usize, usize) {
    let mut added = 0usize;
    let mut updated = 0usize;
    let mut sorted = entries.to_vec();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    // Locate or create "## 收录关联论文" section.
    let sec_idx = if let Some(idx) = lines
        .iter()
        .position(|l| l.trim().starts_with("## ") && l.contains("收录关联论文"))
    {
        idx
    } else {
        if !lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push("## 收录关联论文".into());
        lines.push(String::new());
        lines.len() - 2
    };
    let mut sec_end = sec_idx + 1;
    while sec_end < lines.len() && !lines[sec_end].trim().starts_with("## ") {
        sec_end += 1;
    }
    // Update status for existing lines and collect missing entries.
    let mut to_add: Vec<String> = Vec::new();
    for (folder, status) in &sorted {
        let needle = format!("[[论文/{folder}/");
        let needle_lower = needle.to_lowercase();
        if let Some(pos) = lines
            .iter()
            .position(|l| l.to_lowercase().contains(&needle_lower))
        {
            let desired = format!("（{status}）");
            if !lines[pos].contains(&desired) {
                for old in ["（待阅读）", "（阅读中）", "（已读）", "（精读）", "（未读）"] {
                    if lines[pos].contains(old) {
                        lines[pos] = lines[pos].replacen(old, &desired, 1);
                        updated += 1;
                        break;
                    }
                }
            }
        } else {
            to_add.push(format!(
                "- [[论文/{folder}/{folder}|{folder}]]（{status}）— "
            ));
        }
    }
    if !to_add.is_empty() {
        // Insert right after the last non-empty line in the section.
        let mut ins = sec_end;
        while ins > sec_idx + 1 && lines[ins - 1].trim().is_empty() {
            ins -= 1;
        }
        for line in to_add {
            lines.insert(ins, line);
            ins += 1;
            added += 1;
        }
    }
    (added, updated)
}

fn rgba_color_transparent() -> Rgba {
    rgba(0x00000000)
}

#[derive(Default)]
pub struct TopicNoteState {
    pub bound_paper: Option<usize>,
    pub topic_name: String,
    pub file_path: Option<PathBuf>,
    pub last_mtime: Option<std::time::SystemTime>,
    pub save_task: Option<Task<()>>,
    pub lines: Vec<String>,
    pub editing_line: Option<usize>,
    pub dirty: bool,
    pub menu_open: bool,
    pub papers_collapsed: bool,
    pub status: String,
    pub undo_stack: Vec<Vec<String>>,
    pub redo_stack: Vec<Vec<String>>,
}

fn sanitize_topic_filename(topic: &str) -> String {
    let cleaned: String = topic
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '·',
            _ => c,
        })
        .collect();
    if cleaned.is_empty() {
        "未分类文献".into()
    } else {
        cleaned
    }
}

pub fn resolve_topic_note_path(vault_root: &Path, topic: &str) -> PathBuf {
    let safe = sanitize_topic_filename(topic);
    let primary = vault_root.join("概念与专题").join(format!("{safe}.md"));
    if primary.is_file() {
        return primary;
    }
    let legacy = vault_root.join("专题笔记").join(format!("{safe}.md"));
    if legacy.is_file() {
        return legacy;
    }
    primary
}

pub fn save_topic_note_atomic(vault_root: &Path, topic: &str, content: &str) -> Result<PathBuf, String> {
    let target = resolve_topic_note_path(vault_root, topic);
    let dir = target
        .parent()
        .ok_or_else(|| "无效专题目录".to_owned())?;
    std::fs::create_dir_all(dir).map_err(|e| format!("创建专题目录失败：{e}"))?;
    let tmp = dir.join(format!(".topic.tmp.{}", std::process::id()));
    std::fs::write(&tmp, content).map_err(|e| format!("写入专题临时文件失败：{e}"))?;
    if std::fs::rename(&tmp, &target).is_err() {
        std::fs::copy(&tmp, &target).map_err(|e| format!("保存专题笔记失败：{e}"))?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(target)
}

fn discover_topic_candidates(
    vault_root: &Path,
    paper_topics: &[String],
    all_topics: &[String],
) -> Vec<String> {
    let mut out = Vec::new();
    let mut push_uniq = |s: String| {
        let t = s.trim().to_owned();
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
    };
    for t in paper_topics {
        push_uniq(t.clone());
    }
    for sub in ["概念与专题", "专题笔记"] {
        if let Ok(rd) = std::fs::read_dir(vault_root.join(sub)) {
            let mut names: Vec<String> = rd
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    if p.is_file()
                        && p.extension()
                            .and_then(|x| x.to_str())
                            .is_some_and(|x| x.eq_ignore_ascii_case("md"))
                    {
                        p.file_stem().and_then(|s| s.to_str()).map(str::to_owned)
                    } else {
                        None
                    }
                })
                .collect();
            names.sort();
            for n in names {
                push_uniq(n);
            }
        }
    }
    for t in all_topics {
        push_uniq(t.clone());
    }
    if out.is_empty() {
        out.push("未分类文献".into());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{
        Excerpt, append_excerpt_to_note, load_excerpts, resolve_topic_note_path, save_excerpts,
        save_topic_note_atomic,
    };

    #[test]
    fn excerpt_save_load_and_markdown_append_preserves_frontmatter() {
        let dir = std::env::temp_dir().join(format!(
            "ps-excerpt-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let note = dir.join("Test Paper.md");
        std::fs::write(
            &note,
            "---\n标题: Test Paper\n星标: true\n---\n\n# 笔记正文\n已有内容。\n",
        )
        .unwrap();
        let ex = Excerpt {
            id: "ex-1".into(),
            uid: "uid-test".into(),
            version: "original".into(),
            page: 2,
            rects: vec![[0.1, 0.2, 0.8, 0.25]],
            quote: "Neural speech decoding achieves high accuracy.".into(),
            note_link: "papershelf://jump/uid-test?v=original&p=3&id=ex-1".into(),
            created_at: 1700000000,
        };
        save_excerpts(&dir, &[ex.clone()]).unwrap();
        let loaded = load_excerpts(&dir);
        assert_eq!(loaded, vec![ex.clone()]);
        append_excerpt_to_note(&note, &ex).unwrap();
        let md = std::fs::read_to_string(&note).unwrap();
        assert!(md.starts_with("---\n标题: Test Paper\n星标: true\n---"));
        assert!(md.contains("已有内容。"));
        assert!(md.contains("## 阅读摘录"));
        assert!(md.contains("> Neural speech decoding achieves high accuracy."));
        assert!(md.contains("[第 3 页](papershelf://jump/uid-test?v=original&p=3&id=ex-1)"));

        let saved_topic = save_topic_note_atomic(&dir, "脑机接口/言语解码", "# 脑机接口\n汇总要点\n").unwrap();
        assert_eq!(saved_topic, resolve_topic_note_path(&dir, "脑机接口/言语解码"));
        assert!(std::fs::read_to_string(&saved_topic).unwrap().contains("汇总要点"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn excerpt_insert_supports_cursor_and_specific_section_with_standard_template() {
        let dir = std::env::temp_dir().join(format!(
            "ps-excerpt-sec-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let note = dir.join("Structured Paper.md");
        let tpl = crate::markdown::build_standard_note_template(
            "uid-1",
            "Structured Paper",
            "099 Structured Paper",
            &["脑机接口与脑电解码".into()],
            "2026-12-25",
            12,
        );
        std::fs::write(&note, &tpl).unwrap();

        let ex1 = Excerpt {
            id: "ex-method".into(),
            uid: "uid-1".into(),
            version: "original".into(),
            page: 3,
            rects: vec![[0.1, 0.2, 0.8, 0.25]],
            quote: "Core contrastive alignment loss.".into(),
            note_link: "papershelf://jump/uid-1?v=original&p=4&id=ex-method".into(),
            created_at: 1700000001,
        };
        let (lbl1, end1) = super::insert_excerpt_into_note(
            &note,
            &ex1,
            &super::ExcerptTarget::Section("核心方法".into()),
            None,
        )
        .unwrap();
        assert_eq!(lbl1, "「核心方法」");
        let md1 = std::fs::read_to_string(&note).unwrap();
        let pos_method = md1.find("## 核心方法").unwrap();
        let pos_quote1 = md1.find("> Core contrastive alignment loss.").unwrap();
        let pos_results = md1.find("## 关键结果").unwrap();
        assert!(pos_method < pos_quote1 && pos_quote1 < pos_results);

        // Now insert at last edited line (end1, inside 核心方法) using default CursorOrLastEdit
        let ex2 = Excerpt {
            id: "ex-cursor".into(),
            uid: "uid-1".into(),
            version: "original".into(),
            page: 4,
            rects: vec![[0.1, 0.3, 0.8, 0.35]],
            quote: "Follow-up detail right after cursor.".into(),
            note_link: "papershelf://jump/uid-1?v=original&p=5&id=ex-cursor".into(),
            created_at: 1700000002,
        };
        let (lbl2, _) = super::insert_excerpt_into_note(
            &note,
            &ex2,
            &super::ExcerptTarget::CursorOrLastEdit,
            Some(end1),
        )
        .unwrap();
        assert_eq!(lbl2, "上次编辑处（核心方法）");
        let md2 = std::fs::read_to_string(&note).unwrap();
        let p1 = md2.find("> Core contrastive alignment loss.").unwrap();
        let p2 = md2.find("> Follow-up detail right after cursor.").unwrap();
        let pr = md2.find("## 关键结果").unwrap();
        assert!(p1 < p2 && p2 < pr);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wikilink_resolution_matches_folder_note_pdf_and_prefixed_title() {
        let papers = vec![crate::library::Paper {
            uid: "p1".into(),
            title: "CSSSTN A Class-sensitive Subject-to-subject Semantic Style Transfer Network".into(),
            title_key: "cssstn a class-sensitive subject-to-subject semantic style transfer network".into(),
            keywords: vec![],
            summary: String::new(),
            added: String::new(),
            topics: vec![],
            date: String::new(),
            pages: 10,
            star: false,
            status: String::new(),
            folder: std::path::PathBuf::from(r"E:\论文书架\PaperShelf\论文\003 CSSSTN A Class-sensitive Subject-to-subject Semantic Style T"),
            file: "原文.pdf".into(),
            note_file: "003 CSSSTN A Class-sensitive Subject-to-subject Semantic Style T.md".into(),
            terms: String::new(),
            base_len: 0,
        }];
        assert_eq!(
            super::match_wikilink_paper(
                &papers,
                "论文/003 CSSSTN A Class-sensitive Subject-to-subject Semantic Style T/003 CSSSTN A Class-sensitive Subject-to-subject Semantic Style T",
            ),
            Some(0),
        );
        assert_eq!(
            super::match_wikilink_paper(
                &papers,
                "003 CSSSTN A Class-sensitive Subject-to-subject Semantic Style T",
            ),
            Some(0),
        );
        assert_eq!(
            super::match_wikilink_paper(&papers, "论文书架"),
            None,
        );
    }

    #[test]
    fn topic_helpers_guard_frontmatter_parse_jump_and_sync_list() {
        let lines = vec![
            "---".into(),
            "类型: 研究专题".into(),
            "---".into(),
            "# 专题".into(),
        ];
        assert_eq!(super::topic_body_start(&lines), 3);

        assert_eq!(
            super::parse_jump_url("papershelf://jump/uid-42?v=original&p=5&id=ex-9"),
            Some((Some("uid-42".into()), 4, Some("ex-9".into()))),
        );

        let mut doc = vec![
            "# 脑机接口".into(),
            "## 收录关联论文".into(),
            "- [[论文/001 Alpha/001 Alpha|001 Alpha]]（待阅读）— ".into(),
            "## 核心脉络与共识".into(),
        ];
        let (added, updated) = super::sync_topic_papers_into_lines(
            &mut doc,
            &[
                ("001 Alpha".into(), "已读".into()),
                ("002 Beta".into(), "待阅读".into()),
            ],
        );
        assert_eq!((added, updated), (1, 1));
        assert!(doc[2].contains("（已读）"));
        assert!(doc[3].contains("002 Beta"));
        assert_eq!(doc[4], "## 核心脉络与共识");
    }
}
