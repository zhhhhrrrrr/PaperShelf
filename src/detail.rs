use super::*;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    Paper(usize),
    Note(PathBuf),
    Unresolved(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteLink {
    pub label: String,
    pub target: LinkTarget,
}

#[derive(Clone, Debug, Default)]
pub struct NoteInfo {
    pub path: Option<PathBuf>,
    pub preview: String,
    pub links: Vec<NoteLink>,
}

fn strip_verbatim(path: &Path) -> String {
    let raw = path.to_string_lossy();
    raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_owned()
}

pub(super) fn obsidian_uri(path: &Path) -> String {
    let clean = strip_verbatim(path).replace('\\', "/");
    let mut encoded = String::with_capacity(clean.len() * 2 + 24);
    encoded.push_str("obsidian://open?path=");
    for b in clean.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~') {
            encoded.push(*b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    encoded
}

fn split_frontmatter(raw: &str) -> (&str, &str) {
    let trimmed = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let Some(after_open) = trimmed
        .strip_prefix("---\r\n")
        .or_else(|| trimmed.strip_prefix("---\n"))
    else {
        return ("", trimmed);
    };
    let mut offset = 0;
    for line in after_open.split_inclusive('\n') {
        if line.trim_end() == "---" {
            let fm = &after_open[..offset];
            let body = &after_open[offset + line.len()..];
            return (fm, body);
        }
        offset += line.len();
    }
    ("", trimmed)
}

fn strip_html_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        if let Some(end) = rest[start + 4..].find("-->") {
            rest = &rest[start + 4 + end + 3..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn extract_wikilinks(text: &str) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i] == b'[' && bytes[i + 1] == b'[' {
            let is_embed = i > 0 && bytes[i - 1] == b'!';
            if let Some(rel_end) = text[i + 2..].find("]]") {
                let inner = text[i + 2..i + 2 + rel_end].trim();
                if !is_embed && !inner.is_empty() && !inner.contains('\n') {
                    let (target, alias) = match inner.split_once('|') {
                        Some((t, a)) => (t.trim(), Some(a.trim().to_owned()).filter(|s| !s.is_empty())),
                        None => (inner, None),
                    };
                    if !target.is_empty() {
                        out.push((target.to_owned(), alias));
                    }
                }
                i = i + 2 + rel_end + 2;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn resolve_target(
    raw_target: &str,
    self_id: usize,
    papers: &[Paper],
    vault_root: &Path,
) -> Option<LinkTarget> {
    let base = raw_target.split('#').next().unwrap_or("").trim();
    if base.is_empty() {
        return None;
    }
    let norm = base.replace('\\', "/");
    let norm_no_md = norm
        .strip_suffix(".md")
        .or_else(|| norm.strip_suffix(".MD"))
        .unwrap_or(&norm);
    // Skip navigation links and topic taxonomy links (topics are shown in their own section).
    if norm_no_md == "论文书架" || norm_no_md.starts_with("概念与专题/") {
        return None;
    }
    let own_folder = papers
        .get(self_id)
        .and_then(|p| p.folder.file_name())
        .map(|s| s.to_string_lossy().to_lowercase());
    if let Some(own) = &own_folder {
        let lower = norm_no_md.to_lowercase();
        if lower == *own
            || lower.starts_with(&format!("论文/{own}/"))
            || lower == format!("论文/{own}")
        {
            return None;
        }
    }
    if norm.to_lowercase().ends_with(".pdf") {
        // Match PDF link pointing to another paper's folder.
        let lower = norm.to_lowercase();
        for (idx, p) in papers.iter().enumerate() {
            if idx == self_id {
                continue;
            }
            if let Some(fname) = p.folder.file_name() {
                let f = fname.to_string_lossy().to_lowercase();
                if lower.starts_with(&format!("论文/{f}/")) {
                    return Some(LinkTarget::Paper(idx));
                }
            }
        }
        return None;
    }
    let stem = norm_no_md.rsplit('/').next().unwrap_or(norm_no_md).trim();
    let stem_lower = stem.to_lowercase();
    for (idx, p) in papers.iter().enumerate() {
        if idx == self_id {
            continue;
        }
        let folder_match = p
            .folder
            .file_name()
            .is_some_and(|f| f.to_string_lossy().to_lowercase() == stem_lower);
        let note_match = !p.note_file.is_empty()
            && p.note_file
                .strip_suffix(".md")
                .or_else(|| p.note_file.strip_suffix(".MD"))
                .unwrap_or(&p.note_file)
                .to_lowercase()
                == stem_lower;
        let title_match = p.title_key == stem_lower;
        if folder_match || note_match || title_match {
            return Some(LinkTarget::Paper(idx));
        }
    }
    if let Ok(canon_root) = vault_root.canonicalize() {
        let candidates = [
            vault_root.join(&norm),
            vault_root.join(format!("{norm_no_md}.md")),
        ];
        for cand in candidates {
            if let Ok(c) = cand.canonicalize() {
                if c.starts_with(&canon_root)
                    && c.is_file()
                    && c.extension().is_some_and(|e| e.eq_ignore_ascii_case("md"))
                {
                    return Some(LinkTarget::Note(c));
                }
            }
        }
    }
    Some(LinkTarget::Unresolved(stem.to_owned()))
}

fn is_template_boilerplate(line: &str) -> bool {
    let t = line.trim();
    t.is_empty()
        || t.starts_with("[[论文书架|")
        || t.starts_with("**研究专题**")
        || t.starts_with("**相关论文**")
        || t.starts_with("> 入库日期：")
        || t.starts_with("> 关键词：")
        || t.starts_with("![[")
        || t == "这篇论文解决了什么问题？它最值得记住的结论是什么？"
        || t.starts_with("在这里写自己的理解。在 Obsidian 中按")
        || t.starts_with("粘贴重要图表后，建议注明原文图号")
        || t == "- 阅读进度：入库建档"
        || t == "- 新理解："
        || t == "- 下次继续："
}

fn clean_preview_line(line: &str) -> String {
    let mut s = line.trim().to_owned();
    // Simplify [[target|alias]] -> alias and [[target]] -> target for readable plain preview.
    while let Some(start) = s.find("[[") {
        let Some(rel_end) = s[start + 2..].find("]]") else {
            break;
        };
        let inner = &s[start + 2..start + 2 + rel_end];
        let display = inner
            .split_once('|')
            .map(|(_, a)| a.trim())
            .unwrap_or_else(|| inner.split('#').next().unwrap_or(inner).trim())
            .to_owned();
        s.replace_range(start..start + 2 + rel_end + 2, &display);
    }
    s
}

pub(super) fn parse_note(
    raw: &str,
    self_id: usize,
    papers: &[Paper],
    vault_root: &Path,
) -> (String, Vec<NoteLink>) {
    let (fm, body) = split_frontmatter(raw);
    let clean_body = strip_html_comments(body);

    // 1. Collect wikilinks from frontmatter 相关论文 and body.
    let mut raw_links = Vec::new();
    let mut in_related = false;
    for line in fm.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("相关论文:") {
            in_related = true;
            raw_links.extend(extract_wikilinks(rest));
            continue;
        }
        if in_related {
            if let Some(item) = t.strip_prefix('-') {
                let item = item.trim().trim_matches('\'').trim_matches('"');
                let found = extract_wikilinks(item);
                if found.is_empty() && !item.is_empty() && item != "[]" {
                    raw_links.push((item.to_owned(), None));
                } else {
                    raw_links.extend(found);
                }
            } else if !t.is_empty() {
                in_related = false;
            }
        }
    }
    raw_links.extend(extract_wikilinks(&clean_body));

    let mut links: Vec<NoteLink> = Vec::new();
    for (target_str, alias) in raw_links {
        let Some(target) = resolve_target(&target_str, self_id, papers, vault_root) else {
            continue;
        };
        if links.iter().any(|l| l.target == target) {
            continue;
        }
        let label = match (&alias, &target) {
            (Some(a), _) => a.clone(),
            (None, LinkTarget::Paper(idx)) => papers[*idx].title.clone(),
            (None, LinkTarget::Note(p)) => p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| target_str.clone()),
            (None, LinkTarget::Unresolved(name)) => name.clone(),
        };
        links.push(NoteLink { label, target });
    }

    // 2. Build readable body preview skipping H1 title & untouched template boilerplate.
    let mut preview_lines: Vec<String> = Vec::new();
    let mut pending_heading: Option<String> = None;
    let mut skipped_h1 = false;
    for line in clean_body.lines() {
        let t = line.trim();
        if !skipped_h1 && t.starts_with("# ") {
            skipped_h1 = true;
            continue;
        }
        if is_template_boilerplate(t) {
            continue;
        }
        if t.starts_with("## ") || t.starts_with("### ") {
            pending_heading = Some(t.trim_start_matches('#').trim().to_owned());
            continue;
        }
        let cleaned = clean_preview_line(t);
        if cleaned.is_empty() || cleaned == "---" {
            continue;
        }
        if let Some(h) = pending_heading.take() {
            preview_lines.push(format!("【{h}】"));
        }
        preview_lines.push(cleaned);
        if preview_lines.len() >= 12 {
            break;
        }
    }
    let joined = preview_lines.join("\n");
    let preview = if joined.chars().count() > 480 {
        format!("{}…", joined.chars().take(480).collect::<String>())
    } else {
        joined
    };
    (preview, links)
}

pub(super) fn load_note(id: usize, papers: &[Paper], vault_root: &Path) -> NoteInfo {
    let Some(path) = papers[id].note_path() else {
        return NoteInfo::default();
    };
    let Ok(raw) = fs::read_to_string(&path) else {
        return NoteInfo {
            path: Some(path),
            preview: String::new(),
            links: vec![],
        };
    };
    let (preview, links) = parse_note(&raw, id, papers, vault_root);
    NoteInfo {
        path: Some(path),
        preview,
        links,
    }
}

impl Shelf {
    pub(super) fn note_info(&mut self, id: usize) -> NoteInfo {
        if let Some((cached_id, info)) = &self.detail_cache {
            if *cached_id == id {
                return info.clone();
            }
        }
        let info = load_note(id, &self.papers, &library::root());
        self.detail_cache = Some((id, info.clone()));
        info
    }
    pub(super) fn open_in_obsidian(&mut self, id: usize) {
        let Some(path) = self.papers[id].note_path() else {
            self.error = "未找到该论文的本地笔记文件，无法在 Obsidian 中打开".into();
            return;
        };
        let uri = obsidian_uri(&path);
        if tab_menu::open_uri(&uri) {
            self.error = "已在 Obsidian 中打开笔记".into();
        } else {
            self.error = "无法启动 Obsidian，请确认已安装并注册 obsidian:// 协议".into();
        }
    }
    pub(super) fn open_note_link(&mut self, target: &LinkTarget, cx: &mut Context<Self>) {
        match target {
            LinkTarget::Paper(target_id) => {
                let target_id = *target_id;
                let query = self.query.read(cx).content.trim().to_lowercase();
                let mut ids = self.library_ids(&query);
                if !ids.contains(&target_id) {
                    self.filter = 0;
                    ids = self.library_ids("");
                }
                self.list.chosen.clear();
                self.list.chosen.insert(target_id);
                self.list.anchor = Some(target_id);
                self.selected = Some(target_id);
                self.detail_cache = None;
                if let Some(pos) = ids.iter().position(|&i| i == target_id) {
                    self.list
                        .scroll
                        .scroll_to_item(pos, ScrollStrategy::Center);
                }
                self.error.clear();
            }
            LinkTarget::Note(path) => {
                let uri = obsidian_uri(path);
                if tab_menu::open_uri(&uri) {
                    self.error = "已在 Obsidian 中打开关联笔记".into();
                } else {
                    self.error = "无法启动 Obsidian 打开关联笔记".into();
                }
            }
            LinkTarget::Unresolved(name) => {
                self.error = format!("未找到关联对象：{name}");
            }
        }
    }

    pub(crate) fn open_graph_modal(&mut self) {
        let center = if self.active.is_some() {
            Some(self.focus)
        } else {
            self.selected
        }
        .or_else(|| (!self.papers.is_empty()).then_some(0));
        self.graph_center_id = center;
        self.graph_modal_open = true;
    }

    pub(super) fn graph_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.graph_modal_open {
            return None;
        }
        let center_id = self
            .graph_center_id
            .filter(|&i| i < self.papers.len())
            .or_else(|| self.selected.filter(|&i| i < self.papers.len()))
            .or_else(|| (!self.papers.is_empty()).then_some(0));

        let mut card = col()
            .id("graph-modal-card")
            .w(px(680.))
            .max_h(px(540.))
            .p_4()
            .gap_3()
            .rounded_xl()
            .bg(theme::surface())
            .border_1()
            .border_color(theme::color(LINE))
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());

        card = card.child(
            row()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_size(theme::font(3.))
                        .font_weight(FontWeight::BOLD)
                        .child("专题与双链关系图谱"),
                )
                .child(button(cx, "graph-close", "关闭", false, |s, _| {
                    s.graph_modal_open = false;
                })),
        );

        let Some(cid) = center_id else {
            card = card.child(muted("当前资料库暂无论文"));
            return Some(
                div()
                    .id("graph-backdrop")
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x00000044))
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, _, cx| {
                            s.graph_modal_open = false;
                            cx.notify();
                        }),
                    )
                    .child(card)
                    .into_any_element(),
            );
        };

        let snapshot = build_paper_graph(cid, &self.papers, &library::root());
        let cp = &self.papers[cid];

        let center_box = col()
            .p_3()
            .gap_1p5()
            .rounded_lg()
            .bg(theme::color(SOFT))
            .border_1()
            .border_color(theme::color(ACC))
            .child(
                row()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::color(ACC))
                            .child(short(&cp.title, 72)),
                    )
                    .child(button(cx, "graph-open-center", "打开阅读", true, move |s, _| {
                        s.graph_modal_open = false;
                        s.tab(cid);
                    })),
            )
            .child(muted(if cp.topics.is_empty() {
                "所属专题：未归类".to_owned()
            } else {
                format!("所属专题：{}", cp.topics.join(" / "))
            }));

        let render_node_group =
            |title: String, nodes: Vec<usize>, tag_prefix: &'static str, cx: &mut Context<Self>| {
                let mut sec = col()
                    .p_2p5()
                    .gap_1p5()
                    .rounded_lg()
                    .bg(theme::color(BG))
                    .border_1()
                    .border_color(theme::color(LINE))
                    .child(
                        div()
                            .text_size(theme::font(-1.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    );
                if nodes.is_empty() {
                    sec = sec.child(muted("无"));
                } else {
                    for (ni, nid) in nodes.into_iter().take(18).enumerate() {
                        let np = &self.papers[nid];
                        let pivot_id = SharedString::from(format!("{tag_prefix}-piv-{ni}"));
                        let open_id = SharedString::from(format!("{tag_prefix}-open-{ni}"));
                        sec = sec.child(
                            row()
                                .id(pivot_id)
                                .px_2()
                                .py_1()
                                .gap_2()
                                .justify_between()
                                .items_center()
                                .rounded_md()
                                .bg(theme::surface())
                                .border_1()
                                .border_color(theme::color(LINE))
                                .cursor_pointer()
                                .hover(|d| d.border_color(theme::color(ACC)))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(theme::font(-1.))
                                        .child(short(&np.title, 54)),
                                )
                                .child(
                                    div()
                                        .id(open_id)
                                        .px_2()
                                        .py_0p5()
                                        .rounded_sm()
                                        .text_size(theme::font(-2.))
                                        .text_color(theme::color(ACC))
                                        .hover(|d| d.bg(theme::color(SOFT)))
                                        .child("阅读")
                                        .on_click(cx.listener(move |s, _, _, cx| {
                                            cx.stop_propagation();
                                            s.graph_modal_open = false;
                                            s.tab(nid);
                                            cx.notify();
                                        })),
                                )
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.graph_center_id = Some(nid);
                                    s.selected = Some(nid);
                                    cx.notify();
                                })),
                        );
                    }
                }
                sec
            };

        let body_scroll = col()
            .id("graph-body-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_2p5()
            .child(center_box)
            .child(render_node_group(
                format!("本篇引用的关联论文 → ({})", snapshot.outgoing.len()),
                snapshot.outgoing,
                "gr-out",
                cx,
            ))
            .child(render_node_group(
                format!("引用本篇的反向双链 ← ({})", snapshot.incoming.len()),
                snapshot.incoming,
                "gr-in",
                cx,
            ))
            .child(render_node_group(
                format!("同专题脉络文献 ({})", snapshot.same_topic.len()),
                snapshot.same_topic,
                "gr-top",
                cx,
            ));

        card = card
            .child(body_scroll)
            .child(muted("点击任意节点切换为中心视角，点右侧「阅读」直接打开论文。"));

        Some(
            div()
                .id("graph-backdrop")
                .absolute()
                .inset_0()
                .bg(rgba(0x00000044))
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, _, _, cx| {
                        s.graph_modal_open = false;
                        cx.notify();
                    }),
                )
                .child(card)
                .into_any_element(),
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaperGraphSnapshot {
    pub outgoing: Vec<usize>,
    pub incoming: Vec<usize>,
    pub same_topic: Vec<usize>,
}

pub fn build_paper_graph(
    center_id: usize,
    papers: &[Paper],
    vault_root: &Path,
) -> PaperGraphSnapshot {
    let mut snap = PaperGraphSnapshot::default();
    if center_id >= papers.len() {
        return snap;
    }
    if let Some(np) = papers[center_id].note_path() {
        if let Ok(raw) = fs::read_to_string(np) {
            let (_, links) = parse_note(&raw, center_id, papers, vault_root);
            for l in links {
                if let LinkTarget::Paper(tid) = l.target {
                    if tid != center_id && !snap.outgoing.contains(&tid) {
                        snap.outgoing.push(tid);
                    }
                }
            }
        }
    }
    let center_topics = &papers[center_id].topics;
    for (oid, op) in papers.iter().enumerate() {
        if oid == center_id {
            continue;
        }
        if !center_topics.is_empty() && op.topics.iter().any(|t| center_topics.contains(t)) {
            snap.same_topic.push(oid);
        }
        if let Some(np) = op.note_path() {
            if let Ok(raw) = fs::read_to_string(np) {
                let (_, links) = parse_note(&raw, oid, papers, vault_root);
                if links
                    .iter()
                    .any(|l| l.target == LinkTarget::Paper(center_id))
                    && !snap.incoming.contains(&oid)
                {
                    snap.incoming.push(oid);
                }
            }
        }
    }
    snap
}

#[cfg(test)]
mod tests {
    use super::{LinkTarget, Paper, obsidian_uri, parse_note};
    use std::path::{Path, PathBuf};

    fn sample_paper(uid: &str, title: &str, folder: &str, note: &str) -> Paper {
        Paper {
            uid: uid.into(),
            title_key: title.to_lowercase(),
            title: title.into(),
            keywords: vec![],
            summary: String::new(),
            added: "2026-12-17".into(),
            topics: vec![],
            date: "2026-12-17".into(),
            pages: 10,
            star: false,
            status: "unread".into(),
            folder: PathBuf::from(folder),
            file: "原文.pdf".into(),
            note_file: note.into(),
            terms: title.to_lowercase(),
            base_len: title.len(),
        }
    }

    #[test]
    fn obsidian_uri_encodes_spaces_chinese_and_special_chars() {
        let p = Path::new(r"\\?\C:\Library\PaperShelf\论文\001 Demo #1 100%\笔记 名称.md");
        let uri = obsidian_uri(p);
        assert!(uri.starts_with("obsidian://open?path=C%3A%2F"));
        assert!(!uri.contains(' '));
        assert!(!uri.contains('#'));
        assert!(uri.contains("%231%20100%25"));
        assert!(uri.contains("%E8%AE%BA%E6%96%87"));
    }

    #[test]
    fn parse_note_extracts_preview_and_resolves_wikilinks_with_chinese_and_spaces() {
        let papers = vec![
            sample_paper(
                "p1",
                "Source Paper",
                r"E:\vault\论文\001 Source Paper",
                "001 Source Paper.md",
            ),
            sample_paper(
                "p2",
                "Target Visual EEG Study",
                r"E:\vault\论文\002 Target Study 中文",
                "002 Target Study 中文.md",
            ),
        ];
        let md = "---\n\
资料编号: p1\n\
相关论文:\n\
- '[[002 Target Study 中文|目标中文研究]]'\n\
---\n\
# Source Paper\n\
\n\
[[论文书架|← 返回论文书架]] · [[论文/001 Source Paper/原文.pdf#page=1|打开原文]]\n\
**研究专题**：[[概念与专题/脑电|脑电]]\n\
\n\
## 一句话总结\n\
这篇论文解决了什么问题？它最值得记住的结论是什么？\n\
\n\
## 核心方法\n\
提出双分支对齐模块，参考 [[002 Target Study 中文#方法]] 与 [[自定义概念 笔记]]。\n\
![[assets/fig1.png]]\n\
<!--ps8:hidden-->\n";
        let (preview, links) = parse_note(md, 0, &papers, Path::new(r"E:\vault"));
        assert!(preview.contains("【核心方法】"));
        assert!(preview.contains("提出双分支对齐模块"));
        assert!(!preview.contains("这篇论文解决了什么问题"));
        assert!(!preview.contains("ps8:hidden"));
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].target, LinkTarget::Paper(1));
        assert_eq!(links[0].label, "目标中文研究");
        assert_eq!(
            links[1].target,
            LinkTarget::Unresolved("自定义概念 笔记".into())
        );
    }
}
