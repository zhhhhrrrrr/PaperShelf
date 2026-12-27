use super::*;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryConfig {
    pub enabled: bool,
    pub max_versions: usize,
    pub interval_secs: u64,
    pub max_bytes: u64,
}

impl HistoryConfig {
    pub fn from_prefs(p: &tools::Preferences) -> Self {
        Self {
            enabled: p.note_history_enabled,
            max_versions: p.note_history_max_versions.max(1),
            interval_secs: p.note_history_interval_mins.saturating_mul(60),
            max_bytes: p.note_history_max_mb.saturating_mul(1024 * 1024),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub path: PathBuf,
    pub timestamp: u64,
    pub size: u64,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteConflict {
    pub disk_text: String,
    pub disk_hash: String,
    pub diff_lines: Vec<(char, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved { hash: String },
    Conflict { disk_text: String, disk_hash: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictChoice {
    KeepLocal,
    UseDisk,
    MergeBoth,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MdBlock {
    Heading {
        line: usize,
        level: u8,
        text: String,
    },
    Task {
        line: usize,
        checked: bool,
        text: String,
    },
    Callout {
        start: usize,
        end: usize,
        kind: String,
        title: String,
        lines: Vec<String>,
    },
    Quote {
        start: usize,
        end: usize,
        lines: Vec<String>,
    },
    CodeBlock {
        start: usize,
        end: usize,
        lang: String,
        code: String,
    },
    MathBlock {
        start: usize,
        end: usize,
        expr: String,
    },
    Table {
        start: usize,
        end: usize,
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Image {
        line: usize,
        alt: String,
        rel_path: String,
    },
    Bullet {
        line: usize,
        text: String,
    },
    Paragraph {
        line: usize,
        text: String,
    },
}

pub const STANDARD_NOTE_SECTIONS: &[(&str, &str)] = &[
    ("一句话总结", "这篇论文解决了什么问题？它最值得记住的结论是什么？"),
    ("研究问题与背景", ""),
    (
        "核心方法",
        "在这里写自己的理解。在 Obsidian 中按 `Ctrl+V` 粘贴截图，附件会保存到当前论文的 `assets` 文件夹。",
    ),
    (
        "关键结果",
        "粘贴重要图表后，建议注明原文图号、PDF页码以及它说明了什么。",
    ),
    ("我的判断与启发", ""),
    ("疑问与下一步", "- [ ] 梳理实验设置与核心指标对比"),
    ("阅读记录", ""),
];

fn format_date_today() -> String {
    let secs = now_unix() as i64;
    let days = secs.div_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant algorithm)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn missing_standard_sections(lines: &[String]) -> usize {
    STANDARD_NOTE_SECTIONS
        .iter()
        .filter(|(sec, _)| {
            let heading = format!("## {sec}");
            !lines.iter().any(|l| l.trim() == heading)
        })
        .count()
}

pub fn build_standard_note_template(
    uid: &str,
    title: &str,
    folder_name: &str,
    topics: &[String],
    date: &str,
    page_count: usize,
) -> String {
    let escaped_title = title.replace('"', "\\\"");
    let topics_yaml = if topics.is_empty() {
        "[]".to_owned()
    } else {
        format!(
            "\n{}",
            topics
                .iter()
                .map(|t| format!("- '[[概念与专题/{t}|{t}]]'"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    };
    let topics_inline = if topics.is_empty() {
        "暂无专题".to_owned()
    } else {
        topics
            .iter()
            .map(|t| format!("[[概念与专题/{t}|#{t}]]"))
            .collect::<Vec<_>>()
            .join(" · ")
    };
    format!(
        "---\n\
资料编号: {uid}\n\
论文标题: \"{escaped_title}\"\n\
阅读状态: 待阅读\n\
星标: false\n\
关键词: []\n\
相关论文: []\n\
所属专题: {topics_yaml}\n\
入库日期: \"{date}\"\n\
页数: {page_count}\n\
原文: \"[[论文/{folder_name}/原文.pdf#page=1|打开 PDF]]\"\n\
摘要: \n\
---\n\n\
# {title}\n\n\
[[论文书架|← 返回论文书架]] · [[论文/{folder_name}/原文.pdf#page=1|打开原文]] · [[论文/{folder_name}/原文.pdf#page=1|跳到第 1 页]]\n\n\
**研究专题**：{topics_inline}  \n\
**相关论文**：暂无关联论文\n\n\
> 入库日期：{date}  \n\n\
## 一句话总结\n\n\
这篇论文解决了什么问题？它最值得记住的结论是什么？\n\n\
## 研究问题与背景\n\n\n\
## 核心方法\n\n\
在这里写自己的理解。在 Obsidian 中按 `Ctrl+V` 粘贴截图，附件会保存到当前论文的 `assets` 文件夹。\n\n\
## 关键结果\n\n\
粘贴重要图表后，建议注明原文图号、PDF页码以及它说明了什么。\n\n\
## 我的判断与启发\n\n\n\
## 疑问与下一步\n\n\
- [ ] 梳理实验设置与核心指标对比\n\n\
## 阅读记录\n\n\
### {date}\n\n\
- 阅读进度：入库建档\n\
- 新理解：\n\
- 下次继续：\n"
    )
}

#[derive(Clone, Debug)]
pub struct NoteSnapshot {
    pub label: String,
    pub full_text: String,
    pub last_edited_line: Option<usize>,
}

pub struct NoteEditorState {
    pub paper_id: usize,
    pub note_path: PathBuf,
    pub paper_dir: PathBuf,
    pub source_mode: bool,
    pub frontmatter: String,
    pub lines: Vec<String>,
    pub editing_line: Option<usize>,
    pub last_edited_line: Option<usize>,
    pub base_hash: String,
    pub dirty: bool,
    pub save_seq: u64,
    pub save_status: String,
    pub draft_recovery: Option<String>,
    pub conflict: Option<NoteConflict>,
    pub show_history: bool,
    pub history_entries: Vec<HistoryEntry>,
    pub cached_blocks: Option<(u64, Vec<MdBlock>)>,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn text_hash(s: &str) -> String {
    import_trash::sha256_bytes(s.as_bytes())
}

pub fn split_frontmatter(raw: &str) -> (String, String) {
    let trimmed = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let Some(after_open) = trimmed
        .strip_prefix("---\r\n")
        .or_else(|| trimmed.strip_prefix("---\n"))
    else {
        return (String::new(), trimmed.to_owned());
    };
    let open_len = trimmed.len() - after_open.len();
    let mut offset = 0;
    for line in after_open.split_inclusive('\n') {
        if line.trim_end() == "---" {
            let end = open_len + offset + line.len();
            return (trimmed[..end].to_owned(), trimmed[end..].to_owned());
        }
        offset += line.len();
    }
    (String::new(), trimmed.to_owned())
}

pub fn is_duplicate_title(heading: &str, paper_title: &str) -> bool {
    let norm = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric() || !c.is_ascii())
            .flat_map(|c| c.to_lowercase())
            .collect::<String>()
    };
    let a = norm(heading);
    let b = norm(paper_title);
    !a.is_empty() && a == b
}

/// Strip HTML comments (e.g. `<!--ps8:...-->`) for live preview display only.
pub fn strip_html_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 4..];
        if let Some(end) = after.find("-->") {
            rest = &after[end + 3..];
        } else {
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineSpan {
    Text(String),
    Bold(String),
    Italic(String),
    Code(String),
    Strike(String),
    Math(String),
    WikiLink {
        label: String,
        target: String,
        page: Option<usize>,
    },
    Link {
        label: String,
        url: String,
        page: Option<usize>,
    },
}

fn parse_page_fragment(target: &str) -> Option<usize> {
    if let Some((_, frag)) = target.rsplit_once("#page=") {
        let digits: String = frag.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(p) = digits.parse::<usize>() {
            return Some(p.saturating_sub(1));
        }
    }
    extract_jump_page(target).map(|(p, _)| p)
}

pub fn parse_inline_spans(raw: &str) -> Vec<InlineSpan> {
    let cleaned = strip_html_comments(raw);
    let s = cleaned.as_str();
    let bytes = s.as_bytes();
    let mut spans = Vec::new();
    let mut buf = String::new();
    let mut i = 0;

    let flush_buf = |buf: &mut String, spans: &mut Vec<InlineSpan>| {
        if !buf.is_empty() {
            spans.push(InlineSpan::Text(std::mem::take(buf)));
        }
    };

    while i < bytes.len() {
        let rest = &s[i..];
        // Wikilink [[target|alias]] or [[target]]
        if let Some(after) = rest.strip_prefix("[[") {
            if let Some(end) = after.find("]]") {
                flush_buf(&mut buf, &mut spans);
                let inner = after[..end].trim();
                let (target, label) = if let Some((t, l)) = inner.split_once('|') {
                    (t.trim().to_owned(), l.trim().to_owned())
                } else {
                    let t = inner.to_owned();
                    let base = inner.split('#').next().unwrap_or(inner);
                    let short_name = base
                        .rsplit(['/', '\\'])
                        .next()
                        .unwrap_or(base)
                        .trim_end_matches(".pdf")
                        .trim_end_matches(".md")
                        .to_owned();
                    (
                        t,
                        if short_name.is_empty() {
                            inner.to_owned()
                        } else {
                            short_name
                        },
                    )
                };
                let page = parse_page_fragment(&target);
                spans.push(InlineSpan::WikiLink {
                    label,
                    target,
                    page,
                });
                i += 2 + end + 2;
                continue;
            }
        }
        // Markdown link [label](url)
        if rest.starts_with('[') && !rest.starts_with("![") {
            if let Some(mid) = rest[1..].find("](") {
                let label = &rest[1..1 + mid];
                let after_mid = &rest[1 + mid + 2..];
                if let Some(end) = after_mid.find(')') {
                    let url = after_mid[..end].trim();
                    if !label.is_empty() && !url.is_empty() {
                        flush_buf(&mut buf, &mut spans);
                        let page = parse_page_fragment(url);
                        spans.push(InlineSpan::Link {
                            label: label.to_owned(),
                            url: url.to_owned(),
                            page,
                        });
                        i += 1 + mid + 2 + end + 1;
                        continue;
                    }
                }
            }
        }
        // Bold **text**
        if let Some(after) = rest.strip_prefix("**") {
            if let Some(end) = after.find("**") {
                if end > 0 {
                    flush_buf(&mut buf, &mut spans);
                    spans.push(InlineSpan::Bold(after[..end].to_owned()));
                    i += 2 + end + 2;
                    continue;
                }
            }
        }
        // Strikethrough ~~text~~
        if let Some(after) = rest.strip_prefix("~~") {
            if let Some(end) = after.find("~~") {
                if end > 0 {
                    flush_buf(&mut buf, &mut spans);
                    spans.push(InlineSpan::Strike(after[..end].to_owned()));
                    i += 2 + end + 2;
                    continue;
                }
            }
        }
        // Inline code `code`
        if let Some(after) = rest.strip_prefix('`') {
            if !after.starts_with('`') {
                if let Some(end) = after.find('`') {
                    if end > 0 {
                        flush_buf(&mut buf, &mut spans);
                        spans.push(InlineSpan::Code(after[..end].to_owned()));
                        i += 1 + end + 1;
                        continue;
                    }
                }
            }
        }
        // Inline math $expr$
        if let Some(after) = rest.strip_prefix('$') {
            if !after.starts_with('$') {
                if let Some(end) = after.find('$') {
                    if end > 0 {
                        flush_buf(&mut buf, &mut spans);
                        spans.push(InlineSpan::Math(after[..end].trim().to_owned()));
                        i += 1 + end + 1;
                        continue;
                    }
                }
            }
        }
        // Italic *text*
        if let Some(after) = rest.strip_prefix('*') {
            if !after.starts_with('*') && !after.starts_with(' ') {
                if let Some(end) = after.find('*') {
                    if end > 0 {
                        flush_buf(&mut buf, &mut spans);
                        spans.push(InlineSpan::Italic(after[..end].to_owned()));
                        i += 1 + end + 1;
                        continue;
                    }
                }
            }
        }
        let ch = rest.chars().next().unwrap();
        buf.push(ch);
        i += ch.len_utf8();
    }
    flush_buf(&mut buf, &mut spans);
    spans
}

pub fn parse_markdown_blocks(body: &str, paper_title: &str, hide_dup_title: bool) -> Vec<MdBlock> {
    let raw_lines: Vec<&str> = body.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0;
    let mut seen_content = false;

    while i < raw_lines.len() {
        let line = raw_lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() || strip_html_comments(trimmed).trim().is_empty() {
            i += 1;
            continue;
        }
        // Fenced code block
        if let Some(rest) = trimmed.strip_prefix("```") {
            let start = i;
            let lang = rest.trim().to_owned();
            let mut code_lines = Vec::new();
            i += 1;
            while i < raw_lines.len() && !raw_lines[i].trim().starts_with("```") {
                code_lines.push(raw_lines[i]);
                i += 1;
            }
            let end = i.min(raw_lines.len().saturating_sub(1));
            if i < raw_lines.len() {
                i += 1;
            }
            seen_content = true;
            blocks.push(MdBlock::CodeBlock {
                start,
                end,
                lang,
                code: code_lines.join("\n"),
            });
            continue;
        }
        // Display math block $$ ... $$
        if let Some(rest) = trimmed.strip_prefix("$$") {
            let start = i;
            if let Some(inline_expr) = rest.strip_suffix("$$") {
                if !inline_expr.trim().is_empty() {
                    seen_content = true;
                    blocks.push(MdBlock::MathBlock {
                        start,
                        end: start,
                        expr: inline_expr.trim().to_owned(),
                    });
                    i += 1;
                    continue;
                }
            }
            let mut expr_lines = Vec::new();
            if !rest.trim().is_empty() {
                expr_lines.push(rest.trim());
            }
            i += 1;
            while i < raw_lines.len() && !raw_lines[i].trim().ends_with("$$") {
                expr_lines.push(raw_lines[i].trim());
                i += 1;
            }
            let end = i.min(raw_lines.len().saturating_sub(1));
            if i < raw_lines.len() {
                let tail = raw_lines[i].trim().trim_end_matches("$$").trim();
                if !tail.is_empty() {
                    expr_lines.push(tail);
                }
                i += 1;
            }
            seen_content = true;
            blocks.push(MdBlock::MathBlock {
                start,
                end,
                expr: expr_lines.join("\n"),
            });
            continue;
        }
        // GFM Table
        if trimmed.contains('|')
            && i + 1 < raw_lines.len()
            && is_table_separator(raw_lines[i + 1].trim())
        {
            let start = i;
            let headers = split_table_row(trimmed);
            i += 2;
            let mut rows = Vec::new();
            while i < raw_lines.len() && raw_lines[i].trim().contains('|') {
                rows.push(split_table_row(raw_lines[i].trim()));
                i += 1;
            }
            let end = i.saturating_sub(1);
            seen_content = true;
            blocks.push(MdBlock::Table {
                start,
                end,
                headers,
                rows,
            });
            continue;
        }
        // Callout or Quote
        if trimmed.starts_with('>') {
            let start = i;
            let first = trimmed.trim_start_matches('>').trim();
            if let Some((kind, title)) = parse_callout_header(first) {
                let mut body_lines = Vec::new();
                i += 1;
                while i < raw_lines.len() && raw_lines[i].trim().starts_with('>') {
                    body_lines.push(
                        raw_lines[i]
                            .trim()
                            .trim_start_matches('>')
                            .trim()
                            .to_owned(),
                    );
                    i += 1;
                }
                let end = i.saturating_sub(1);
                seen_content = true;
                blocks.push(MdBlock::Callout {
                    start,
                    end,
                    kind,
                    title,
                    lines: body_lines,
                });
                continue;
            }
            let mut q_lines = Vec::new();
            while i < raw_lines.len() && raw_lines[i].trim().starts_with('>') {
                q_lines.push(
                    raw_lines[i]
                        .trim()
                        .trim_start_matches('>')
                        .trim()
                        .to_owned(),
                );
                i += 1;
            }
            let end = i.saturating_sub(1);
            seen_content = true;
            blocks.push(MdBlock::Quote {
                start,
                end,
                lines: q_lines,
            });
            continue;
        }
        // Heading
        if trimmed.starts_with('#') {
            let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
            if hashes >= 1 && hashes <= 6 && trimmed.as_bytes().get(hashes) == Some(&b' ') {
                let text = trimmed[hashes + 1..].trim().to_owned();
                if !(hide_dup_title
                    && !seen_content
                    && hashes == 1
                    && is_duplicate_title(&text, paper_title))
                {
                    seen_content = true;
                    blocks.push(MdBlock::Heading {
                        line: i,
                        level: hashes as u8,
                        text,
                    });
                }
                i += 1;
                continue;
            }
        }
        // Task item
        if let Some((checked, rest)) = parse_task_line(trimmed) {
            seen_content = true;
            blocks.push(MdBlock::Task {
                line: i,
                checked,
                text: rest.to_owned(),
            });
            i += 1;
            continue;
        }
        // Image ![alt](path) or ![[path]]
        if let Some((alt, rel_path)) = parse_image_line(trimmed) {
            seen_content = true;
            blocks.push(MdBlock::Image {
                line: i,
                alt,
                rel_path,
            });
            i += 1;
            continue;
        }
        // Bullet
        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            seen_content = true;
            blocks.push(MdBlock::Bullet {
                line: i,
                text: rest.trim().to_owned(),
            });
            i += 1;
            continue;
        }
        // Paragraph
        seen_content = true;
        blocks.push(MdBlock::Paragraph {
            line: i,
            text: trimmed.to_owned(),
        });
        i += 1;
    }

    blocks
}

fn is_table_separator(line: &str) -> bool {
    if !line.contains('-') || !line.contains('|') {
        return false;
    }
    line.chars()
        .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn split_table_row(line: &str) -> Vec<String> {
    line.trim_matches('|')
        .split('|')
        .map(|s| s.trim().to_owned())
        .collect()
}

fn parse_callout_header(first: &str) -> Option<(String, String)> {
    let rest = first.strip_prefix("[!")?;
    let end = rest.find(']')?;
    let kind = rest[..end].trim().to_lowercase();
    if kind.is_empty() {
        return None;
    }
    let title = rest[end + 1..].trim();
    let title = if title.is_empty() {
        kind.to_uppercase()
    } else {
        title.to_owned()
    };
    Some((kind, title))
}

fn parse_task_line(trimmed: &str) -> Option<(bool, &str)> {
    let rest = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))?;
    if let Some(t) = rest.strip_prefix("[ ] ") {
        Some((false, t.trim()))
    } else if let Some(t) = rest
        .strip_prefix("[x] ")
        .or_else(|| rest.strip_prefix("[X] "))
    {
        Some((true, t.trim()))
    } else {
        None
    }
}

fn parse_image_line(trimmed: &str) -> Option<(String, String)> {
    if let Some(rest) = trimmed.strip_prefix("![[") {
        let end = rest.find("]]")?;
        let inner = rest[..end].trim();
        let path = inner.split('|').next().unwrap_or(inner).trim();
        if !path.is_empty() {
            return Some((String::new(), path.to_owned()));
        }
    }
    if let Some(rest) = trimmed.strip_prefix("![") {
        let mid = rest.find("](")?;
        let alt = rest[..mid].to_owned();
        let after = &rest[mid + 2..];
        let end = after.find(')')?;
        let path = after[..end].trim();
        if !path.is_empty() {
            return Some((alt, path.to_owned()));
        }
    }
    None
}

pub fn extract_jump_page(line: &str) -> Option<(usize, Option<String>)> {
    let idx = line.find("papershelf://jump/")?;
    let rest = &line[idx..];
    let end = rest
        .find(|c: char| matches!(c, ')' | ' ' | '\t' | '>'))
        .unwrap_or(rest.len());
    let uri = &rest[..end];
    let query = uri.split_once('?')?.1;
    let mut page_1based = None;
    let mut ex_id = None;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "p" {
                page_1based = v.parse::<usize>().ok();
            } else if k == "id" {
                ex_id = Some(v.to_owned());
            }
        }
    }
    Some((page_1based?.saturating_sub(1), ex_id))
}

pub fn draft_path(paper_dir: &Path) -> PathBuf {
    paper_dir.join(".papershelf-draft.md")
}

pub fn history_dir(paper_dir: &Path) -> PathBuf {
    paper_dir.join(".papershelf-history")
}

pub fn write_atomic_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("无效文件路径")?;
    fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    let tmp = parent.join(format!(
        ".papershelf-tmp-{}-{}",
        std::process::id(),
        now_unix()
    ));
    let mut f = fs::File::create(&tmp).map_err(|e| format!("创建临时文件失败：{e}"))?;
    f.write_all(bytes)
        .map_err(|e| format!("写入临时文件失败：{e}"))?;
    f.sync_all().map_err(|e| format!("刷盘失败：{e}"))?;
    drop(f);
    if fs::rename(&tmp, path).is_err() {
        fs::copy(&tmp, path).map_err(|e| format!("替换目标文件失败：{e}"))?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

pub fn save_image_bytes_to_assets(
    paper_dir: &Path,
    bytes: &[u8],
    ext: &str,
) -> Result<String, String> {
    if bytes.is_empty() {
        return Err("图片数据为空".into());
    }
    let assets_dir = paper_dir.join("assets");
    fs::create_dir_all(&assets_dir).map_err(|e| format!("创建 assets 目录失败：{e}"))?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let clean_ext = ext.trim_start_matches('.');
    let clean_ext = if clean_ext.is_empty() { "png" } else { clean_ext };
    let fname = format!("img-{nanos:x}.{clean_ext}");
    let abs = assets_dir.join(&fname);
    write_atomic_file(&abs, bytes)?;
    Ok(format!("![](assets/{fname})"))
}

pub fn list_history(paper_dir: &Path) -> Vec<HistoryEntry> {
    let dir = history_dir(paper_dir);
    let Ok(rd) = fs::read_dir(&dir) else {
        return vec![];
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if p.extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let ts = stem
            .split('-')
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let size = entry.metadata().map_or(0, |m| m.len());
        let label = format!("快照 {} ({:.1} KB)", ts % 100_000, size as f64 / 1024.0);
        out.push(HistoryEntry {
            path: p,
            timestamp: ts,
            size,
            label,
        });
    }
    out.sort_by(|a, b| b.timestamp.cmp(&a.timestamp).then(b.path.cmp(&a.path)));
    out
}

pub fn record_history_snapshot(
    paper_dir: &Path,
    content: &str,
    cfg: &HistoryConfig,
    force: bool,
    now_ts: u64,
) -> Result<bool, String> {
    if !cfg.enabled {
        return Ok(false);
    }
    let existing = list_history(paper_dir);
    let h = text_hash(content);
    let short_h = &h[..8.min(h.len())];
    if let Some(latest) = existing.first() {
        if !force {
            if let Ok(prev) = fs::read_to_string(&latest.path) {
                if text_hash(&prev) == h {
                    return Ok(false);
                }
            }
            if now_ts.saturating_sub(latest.timestamp) < cfg.interval_secs {
                return Ok(false);
            }
        }
    }
    let dir = history_dir(paper_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("创建版本历史目录失败：{e}"))?;
    let snap = dir.join(format!("{now_ts:012}-{short_h}.md"));
    write_atomic_file(&snap, content.as_bytes())?;

    // Prune by max_versions and max_bytes
    let mut all = list_history(paper_dir);
    while all.len() > cfg.max_versions {
        if let Some(old) = all.pop() {
            let _ = fs::remove_file(old.path);
        }
    }
    let mut total: u64 = all.iter().map(|e| e.size).sum();
    while total > cfg.max_bytes && all.len() > 1 {
        if let Some(old) = all.pop() {
            total = total.saturating_sub(old.size);
            let _ = fs::remove_file(old.path);
        }
    }
    Ok(true)
}

pub fn compute_line_diff(local: &str, disk: &str) -> Vec<(char, String)> {
    let l_lines: Vec<&str> = local.lines().collect();
    let d_lines: Vec<&str> = disk.lines().collect();
    let mut out = Vec::new();
    let max_len = l_lines.len().max(d_lines.len());
    for i in 0..max_len {
        match (l_lines.get(i), d_lines.get(i)) {
            (Some(a), Some(b)) if a == b => {}
            (Some(a), Some(b)) => {
                out.push(('-', (*b).to_owned()));
                out.push(('+', (*a).to_owned()));
            }
            (Some(a), None) => out.push(('+', (*a).to_owned())),
            (None, Some(b)) => out.push(('-', (*b).to_owned())),
            (None, None) => {}
        }
        if out.len() >= 24 {
            break;
        }
    }
    out
}

pub fn save_note_atomic_checked(
    note_path: &Path,
    paper_dir: &Path,
    base_hash: &str,
    new_text: &str,
    cfg: &HistoryConfig,
    force_overwrite: bool,
) -> Result<SaveOutcome, String> {
    if !force_overwrite && note_path.exists() {
        let disk_text = fs::read_to_string(note_path).map_err(|e| format!("读取笔记失败：{e}"))?;
        let disk_hash = text_hash(&disk_text);
        if !base_hash.is_empty() && disk_hash != base_hash && disk_text != new_text {
            return Ok(SaveOutcome::Conflict {
                disk_text,
                disk_hash,
            });
        }
    }
    if note_path.exists() {
        if let Ok(prev) = fs::read_to_string(note_path) {
            let _ = record_history_snapshot(paper_dir, &prev, cfg, force_overwrite, now_unix());
        }
    }
    write_atomic_file(note_path, new_text.as_bytes())?;
    let _ = fs::remove_file(draft_path(paper_dir));
    Ok(SaveOutcome::Saved {
        hash: text_hash(new_text),
    })
}

impl NoteEditorState {
    pub fn full_text(&self) -> String {
        let body = self.lines.join("\n");
        if self.source_mode {
            body
        } else if self.frontmatter.is_empty() {
            body
        } else {
            format!("{}{}", self.frontmatter, body)
        }
    }

    pub fn set_source_mode(&mut self, source: bool) {
        if self.source_mode == source {
            return;
        }
        let full = self.full_text();
        self.source_mode = source;
        self.editing_line = None;
        if source {
            self.frontmatter.clear();
            self.lines = full.lines().map(str::to_owned).collect();
        } else {
            let (fm, body) = split_frontmatter(&full);
            self.frontmatter = fm;
            self.lines = body.lines().map(str::to_owned).collect();
        }
        if self.lines.is_empty() {
            self.lines.push(String::new());
        }
        self.cached_blocks = None;
    }

    pub fn parsed_blocks(&mut self, paper_title: &str) -> Vec<MdBlock> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        paper_title.hash(&mut h);
        self.lines.hash(&mut h);
        let key = h.finish();
        if let Some((k, blocks)) = &self.cached_blocks {
            if *k == key {
                return blocks.clone();
            }
        }
        let body_joined = self.lines.join("\n");
        let parsed = parse_markdown_blocks(&body_joined, paper_title, true);
        self.cached_blocks = Some((key, parsed.clone()));
        parsed
    }
}

impl Shelf {
    pub(super) fn ensure_note_loaded(&mut self, paper_id: usize) {
        if self
            .note_editor
            .as_ref()
            .is_some_and(|e| e.paper_id == paper_id)
        {
            return;
        }
        self.flush_note_save_sync(false);
        let paper = &self.papers[paper_id];
        let folder = paper.folder.clone();
        let note_path = paper
            .note_path()
            .unwrap_or_else(|| folder.join(format!("{}.md", paper.title)));
        let raw = fs::read_to_string(&note_path).unwrap_or_default();
        let base_hash = if note_path.exists() {
            text_hash(&raw)
        } else {
            String::new()
        };
        let (fm, body) = split_frontmatter(&raw);
        let mut lines: Vec<String> = body.lines().map(str::to_owned).collect();
        if lines.is_empty() {
            lines.push(String::new());
        }
        let draft = fs::read_to_string(draft_path(&folder))
            .ok()
            .filter(|d| !d.is_empty() && *d != raw);
        let history_entries = list_history(&folder);
        self.note_editor = Some(NoteEditorState {
            paper_id,
            note_path,
            paper_dir: folder,
            source_mode: false,
            frontmatter: fm,
            lines,
            editing_line: None,
            last_edited_line: None,
            base_hash,
            dirty: false,
            save_seq: 0,
            save_status: "已同步".into(),
            draft_recovery: draft,
            conflict: None,
            show_history: false,
            history_entries,
            cached_blocks: None,
        });
    }

    pub(super) fn sync_note_editing_line_from_input(&mut self, cx: &Context<Self>) -> bool {
        let text = self.note_line_input.read(cx).content.to_string();
        let changed = {
            let Some(ed) = &mut self.note_editor else {
                return false;
            };
            let Some(li) = ed.editing_line else {
                return false;
            };
            ed.last_edited_line = Some(li);
            if li < ed.lines.len() && ed.lines[li] != text {
                Some((ed.paper_id, li))
            } else {
                None
            }
        };
        if let Some((pid, li)) = changed {
            self.push_note_undo(pid, "编辑笔记");
            if let Some(ed) = &mut self.note_editor {
                if li < ed.lines.len() {
                    ed.lines[li] = text;
                }
            }
            return true;
        }
        false
    }

    pub(super) fn push_note_undo(&mut self, paper_id: usize, label: impl Into<String>) {
        let (full_text, last_edited_line) = if let Some(ed) = self
            .note_editor
            .as_ref()
            .filter(|e| e.paper_id == paper_id)
        {
            (ed.full_text(), ed.editing_line.or(ed.last_edited_line))
        } else if let Some(np) = self.papers.get(paper_id).and_then(|p| p.note_path()) {
            let Ok(raw) = fs::read_to_string(&np) else {
                return;
            };
            (raw, None)
        } else {
            return;
        };
        let stack = self.note_undo.entry(paper_id).or_default();
        if stack.last().is_some_and(|s| s.full_text == full_text) {
            return;
        }
        stack.push(NoteSnapshot {
            label: label.into(),
            full_text,
            last_edited_line,
        });
        if stack.len() > 50 {
            let excess = stack.len() - 50;
            stack.drain(0..excess);
        }
        self.note_redo.remove(&paper_id);
    }

    pub(super) fn undo_note_edit(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.active else {
            return false;
        };
        let _ = self.sync_note_editing_line_from_input(cx);
        let Some(snap) = self.note_undo.get_mut(&id).and_then(|v| v.pop()) else {
            return false;
        };
        let Some(np) = self.papers.get(id).and_then(|p| p.note_path()) else {
            return false;
        };
        let cur_text = self
            .note_editor
            .as_ref()
            .filter(|e| e.paper_id == id)
            .map(|e| e.full_text())
            .or_else(|| fs::read_to_string(&np).ok())
            .unwrap_or_default();
        let cur_line = self
            .note_editor
            .as_ref()
            .filter(|e| e.paper_id == id)
            .and_then(|e| e.editing_line.or(e.last_edited_line));
        if write_atomic_file(&np, snap.full_text.as_bytes()).is_err() {
            return false;
        }
        let redo_stack = self.note_redo.entry(id).or_default();
        redo_stack.push(NoteSnapshot {
            label: snap.label.clone(),
            full_text: cur_text,
            last_edited_line: cur_line,
        });
        if redo_stack.len() > 50 {
            let excess = redo_stack.len() - 50;
            redo_stack.drain(0..excess);
        }
        if let Some(ed) = self.note_editor.as_ref().filter(|e| e.paper_id == id) {
            let _ = fs::remove_file(draft_path(&ed.paper_dir));
        }
        if self.note_editor.as_ref().is_some_and(|e| e.paper_id == id) {
            self.note_editor = None;
        }
        self.ensure_note_loaded(id);
        if let Some(ed) = self.note_editor.as_mut().filter(|e| e.paper_id == id) {
            ed.last_edited_line = snap.last_edited_line;
        }
        self.error = format!("已撤销：{}（Ctrl+Y 可重做）", snap.label);
        true
    }

    pub(super) fn redo_note_edit(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.active else {
            return false;
        };
        let _ = self.sync_note_editing_line_from_input(cx);
        let Some(snap) = self.note_redo.get_mut(&id).and_then(|v| v.pop()) else {
            return false;
        };
        let Some(np) = self.papers.get(id).and_then(|p| p.note_path()) else {
            return false;
        };
        let cur_text = self
            .note_editor
            .as_ref()
            .filter(|e| e.paper_id == id)
            .map(|e| e.full_text())
            .or_else(|| fs::read_to_string(&np).ok())
            .unwrap_or_default();
        let cur_line = self
            .note_editor
            .as_ref()
            .filter(|e| e.paper_id == id)
            .and_then(|e| e.editing_line.or(e.last_edited_line));
        if write_atomic_file(&np, snap.full_text.as_bytes()).is_err() {
            return false;
        }
        let undo_stack = self.note_undo.entry(id).or_default();
        undo_stack.push(NoteSnapshot {
            label: snap.label.clone(),
            full_text: cur_text,
            last_edited_line: cur_line,
        });
        if self.note_editor.as_ref().is_some_and(|e| e.paper_id == id) {
            self.note_editor = None;
        }
        self.ensure_note_loaded(id);
        if let Some(ed) = self.note_editor.as_mut().filter(|e| e.paper_id == id) {
            ed.last_edited_line = snap.last_edited_line;
        }
        self.error = format!("已重做：{}", snap.label);
        true
    }

    pub(super) fn ensure_standard_note_sections(&mut self, cx: &mut Context<Self>) {
        let _ = self.sync_note_editing_line_from_input(cx);
        let need_push = self
            .note_editor
            .as_ref()
            .filter(|e| missing_standard_sections(&e.lines) > 0)
            .map(|e| e.paper_id);
        if let Some(pid) = need_push {
            self.push_note_undo(pid, "补全笔记分段");
        }
        let added = {
            let Some(ed) = &mut self.note_editor else {
                return;
            };
            let date = format_date_today();
            let mut count = 0usize;
            for (sec, hint) in STANDARD_NOTE_SECTIONS {
                let heading = format!("## {sec}");
                let exists = ed.lines.iter().any(|l| l.trim() == heading);
                if !exists {
                    if ed.lines.last().is_some_and(|l| !l.trim().is_empty()) {
                        ed.lines.push(String::new());
                    }
                    ed.lines.push(heading);
                    ed.lines.push(String::new());
                    if *sec == "阅读记录" {
                        ed.lines.push(format!("### {date}"));
                        ed.lines.push(String::new());
                        ed.lines.push("- 阅读进度：".into());
                        ed.lines.push("- 新理解：".into());
                        ed.lines.push("- 下次继续：".into());
                    } else if !hint.is_empty() {
                        ed.lines.push((*hint).to_owned());
                    }
                    ed.lines.push(String::new());
                    count += 1;
                }
            }
            if count > 0 {
                ed.cached_blocks = None;
            }
            count
        };
        if added > 0 {
            self.mark_note_dirty_and_schedule(cx);
            self.flush_note_save_sync(false);
            self.error = format!("已补全 {added} 个标准笔记分段（Ctrl+Z 可撤销）");
        } else {
            self.error = "当前笔记已包含全部标准分段".into();
        }
    }

    pub(super) fn mark_note_dirty_and_schedule(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = &mut self.note_editor else {
            return;
        };
        ed.dirty = true;
        ed.save_seq = ed.save_seq.wrapping_add(1);
        ed.save_status = "未保存…".into();
        let seq = ed.save_seq;
        let full = ed.full_text();
        let dp = draft_path(&ed.paper_dir);
        let _ = write_atomic_file(&dp, full.as_bytes());

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(800))
                .await;
            let _ = this.update(cx, |s, cx| {
                if s.note_editor
                    .as_ref()
                    .is_some_and(|e| e.dirty && e.save_seq == seq)
                {
                    s.flush_note_save_sync(false);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn flush_note_save_sync(&mut self, force_overwrite: bool) {
        let cfg = HistoryConfig::from_prefs(&self.tools.prefs);
        let Some(ed) = &mut self.note_editor else {
            return;
        };
        if !ed.dirty && !force_overwrite {
            return;
        }
        let full = ed.full_text();
        match save_note_atomic_checked(
            &ed.note_path,
            &ed.paper_dir,
            &ed.base_hash,
            &full,
            &cfg,
            force_overwrite,
        ) {
            Ok(SaveOutcome::Saved { hash }) => {
                ed.base_hash = hash;
                ed.dirty = false;
                ed.conflict = None;
                ed.draft_recovery = None;
                ed.save_status = "已自动保存".into();
                ed.history_entries = list_history(&ed.paper_dir);
                self.detail_cache = None;
            }
            Ok(SaveOutcome::Conflict {
                disk_text,
                disk_hash,
            }) => {
                let diff_lines = compute_line_diff(&full, &disk_text);
                ed.conflict = Some(NoteConflict {
                    disk_text,
                    disk_hash,
                    diff_lines,
                });
                ed.save_status = "外部冲突待处理".into();
                self.error = "检测到笔记被外部修改，请在右侧笔记面板对比处理".into();
            }
            Err(e) => {
                ed.save_status = "保存失败".into();
                self.error = e;
            }
        }
    }

    pub(super) fn resolve_note_conflict(
        &mut self,
        choice: ConflictChoice,
        cx: &mut Context<Self>,
    ) {
        let Some(ed) = &mut self.note_editor else {
            return;
        };
        let Some(conf) = ed.conflict.take() else {
            return;
        };
        match choice {
            ConflictChoice::KeepLocal => {
                self.flush_note_save_sync(true);
            }
            ConflictChoice::UseDisk => {
                let source = ed.source_mode;
                if source {
                    ed.frontmatter.clear();
                    ed.lines = conf.disk_text.lines().map(str::to_owned).collect();
                } else {
                    let (fm, body) = split_frontmatter(&conf.disk_text);
                    ed.frontmatter = fm;
                    ed.lines = body.lines().map(str::to_owned).collect();
                }
                if ed.lines.is_empty() {
                    ed.lines.push(String::new());
                }
                ed.base_hash = conf.disk_hash;
                ed.dirty = false;
                ed.editing_line = None;
                ed.save_status = "已采用外部版本".into();
                let _ = fs::remove_file(draft_path(&ed.paper_dir));
                self.detail_cache = None;
            }
            ConflictChoice::MergeBoth => {
                let local = ed.full_text();
                let merged = format!(
                    "{local}\n\n<<<<<<< 本地修改\n=======\n{}\n>>>>>>> 外部修改\n",
                    conf.disk_text
                );
                let source = ed.source_mode;
                if source {
                    ed.frontmatter.clear();
                    ed.lines = merged.lines().map(str::to_owned).collect();
                } else {
                    let (fm, body) = split_frontmatter(&merged);
                    ed.frontmatter = fm;
                    ed.lines = body.lines().map(str::to_owned).collect();
                }
                ed.base_hash = conf.disk_hash;
                ed.editing_line = None;
                self.mark_note_dirty_and_schedule(cx);
            }
        }
    }

    pub(super) fn start_edit_note_line(
        &mut self,
        line_idx: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sync_note_editing_line_from_input(cx) {
            self.mark_note_dirty_and_schedule(cx);
        }
        let content = {
            let Some(ed) = &mut self.note_editor else {
                return;
            };
            if line_idx >= ed.lines.len() {
                ed.lines.push(String::new());
            }
            let idx = line_idx.min(ed.lines.len() - 1);
            ed.editing_line = Some(idx);
            ed.last_edited_line = Some(idx);
            ed.lines[idx].clone()
        };
        self.note_line_input.update(cx, |inp, cx| {
            inp.set_content(&content, cx);
        });
        self.note_line_input.focus_handle(cx).focus(w);
    }

    pub(super) fn note_insert_newline(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let _ = self.sync_note_editing_line_from_input(cx);
        let (cur_text, cur_offset) = {
            let inp = self.note_line_input.read(cx);
            (inp.content.to_string(), inp.cursor_offset())
        };
        let mut split_at = cur_offset.min(cur_text.len());
        while split_at > 0 && !cur_text.is_char_boundary(split_at) {
            split_at -= 1;
        }
        let left_part = cur_text[..split_at].to_owned();
        let right_part = cur_text[split_at..].to_owned();
        if let Some(pid) = self.note_editor.as_ref().map(|e| e.paper_id) {
            self.push_note_undo(pid, "新增笔记行");
        }
        let next_idx = {
            let Some(ed) = &mut self.note_editor else {
                return;
            };
            let idx = ed
                .editing_line
                .unwrap_or_else(|| ed.lines.len().saturating_sub(1));
            if idx < ed.lines.len() {
                ed.lines[idx] = left_part;
            }
            let insert_at = (idx + 1).min(ed.lines.len());
            ed.lines.insert(insert_at, right_part.clone());
            ed.editing_line = Some(insert_at);
            ed.last_edited_line = Some(insert_at);
            insert_at
        };
        self.note_line_input.update(cx, |inp, cx| {
            inp.set_content_at(&right_part, 0, cx);
        });
        self.note_line_input.focus_handle(cx).focus(w);
        self.mark_note_dirty_and_schedule(cx);
        let _ = next_idx;
    }

    fn wikilink_autocomplete_matches(&self, cx: &Context<Self>) -> Option<(usize, usize, Vec<String>)> {
        let inp = self.note_line_input.read(cx);
        let text = inp.content.as_str();
        let mut cur = inp.cursor_offset().min(text.len());
        while cur > 0 && !text.is_char_boundary(cur) {
            cur -= 1;
        }
        let before = &text[..cur];
        let open = before.rfind("[[")?;
        let query = &before[open + 2..];
        if query.contains(']') || query.contains('\n') {
            return None;
        }
        let q_low = query.trim().to_lowercase();
        let mut matches = Vec::new();
        for p in &self.papers {
            if q_low.is_empty()
                || p.title.to_lowercase().contains(&q_low)
                || p.keywords.iter().any(|k| k.to_lowercase().contains(&q_low))
            {
                matches.push(p.title.clone());
                if matches.len() >= 6 {
                    break;
                }
            }
        }
        if matches.is_empty() {
            None
        } else {
            Some((open, cur, matches))
        }
    }

    fn apply_wikilink_completion(
        &mut self,
        open: usize,
        cur: usize,
        title: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.note_line_input.read(cx).content.to_string();
        if open > text.len() || cur > text.len() || open > cur {
            return;
        }
        let insert = format!("[[{title}]]");
        let after = text[cur..].strip_prefix("]]").unwrap_or(&text[cur..]);
        let updated = format!("{}{}{}", &text[..open], insert, after);
        let new_cursor = open + insert.len();
        if let Some(pid) = self.note_editor.as_ref().map(|e| e.paper_id) {
            self.push_note_undo(pid, "插入论文双链");
        }
        self.note_line_input.update(cx, |inp, cx| {
            inp.set_content_at(&updated, new_cursor, cx);
        });
        let _ = self.sync_note_editing_line_from_input(cx);
        self.note_line_input.focus_handle(cx).focus(w);
        self.mark_note_dirty_and_schedule(cx);
    }

    pub(super) fn note_insert_line_at(
        &mut self,
        at: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let _ = self.sync_note_editing_line_from_input(cx);
        if let Some(pid) = self.note_editor.as_ref().map(|e| e.paper_id) {
            self.push_note_undo(pid, "插入笔记行");
        }
        let target_idx = {
            let Some(ed) = &mut self.note_editor else {
                return;
            };
            let clamped = at.min(ed.lines.len());
            if clamped < ed.lines.len() && ed.lines[clamped].trim().is_empty() {
                ed.editing_line = Some(clamped);
                ed.last_edited_line = Some(clamped);
                clamped
            } else {
                ed.lines.insert(clamped, String::new());
                ed.editing_line = Some(clamped);
                ed.last_edited_line = Some(clamped);
                clamped
            }
        };
        self.note_line_input.update(cx, |inp, cx| {
            inp.set_content("", cx);
        });
        self.note_line_input.focus_handle(cx).focus(w);
        self.mark_note_dirty_and_schedule(cx);
        let _ = target_idx;
    }

    pub(super) fn note_delete_block_range(
        &mut self,
        start: usize,
        end: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let _ = self.sync_note_editing_line_from_input(cx);
        if let Some(pid) = self.note_editor.as_ref().map(|e| e.paper_id) {
            self.push_note_undo(pid, "删除引用块");
        }
        if let Some(ed) = &mut self.note_editor {
            if start < ed.lines.len() {
                let end_incl = end.min(ed.lines.len() - 1);
                ed.lines.drain(start..=end_incl);
                if start < ed.lines.len() && ed.lines[start].trim().is_empty() {
                    if start == 0 || ed.lines[start - 1].trim().is_empty() {
                        ed.lines.remove(start);
                    }
                }
                ed.editing_line = None;
                ed.last_edited_line = Some(start.saturating_sub(1));
            }
        }
        self.keyboard.focus(w);
        self.mark_note_dirty_and_schedule(cx);
        self.error = "已删除引用块（Ctrl+Z 可撤销）".into();
    }

    pub(super) fn note_paste_image(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(paper_dir) = self.note_editor.as_ref().map(|e| e.paper_dir.clone()) else {
            return;
        };
        let Some(item) = cx.read_from_clipboard() else {
            self.error = "剪贴板为空，请先截图或复制图片".into();
            return;
        };
        let img_entry = item.entries().iter().find_map(|e| match e {
            ClipboardEntry::Image(img) => Some(img.clone()),
            _ => None,
        });
        let Some(img_data) = img_entry else {
            self.error = "剪贴板中未检测到图片".into();
            return;
        };
        let ext = match img_data.format {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Webp => "webp",
            ImageFormat::Gif => "gif",
            _ => "png",
        };
        match save_image_bytes_to_assets(&paper_dir, &img_data.bytes, ext) {
            Ok(md_link) => {
                if let Some(pid) = self.note_editor.as_ref().map(|e| e.paper_id) {
                    self.push_note_undo(pid, "粘贴图片");
                }
                let target_idx = {
                    let Some(ed) = &mut self.note_editor else {
                        return;
                    };
                    let idx = ed.editing_line.unwrap_or(ed.lines.len());
                    if idx < ed.lines.len() && ed.lines[idx].trim().is_empty() {
                        ed.lines[idx] = md_link.clone();
                        idx
                    } else {
                        let at = (idx + 1).min(ed.lines.len());
                        ed.lines.insert(at, md_link.clone());
                        at
                    }
                };
                self.start_edit_note_line(target_idx, w, cx);
                self.mark_note_dirty_and_schedule(cx);
                self.error = "已保存图片到 assets 并插入相对链接".into();
            }
            Err(e) => self.error = e,
        }
    }

    pub(super) fn note_px(&self, delta: f32) -> Pixels {
        px((self.tools.prefs.note_font_size.unwrap_or(14) as f32 + delta).max(10.))
    }

    pub(super) fn insert_captured_screenshot_to_note(
        &mut self,
        paper_id: usize,
        mode: usize,
        page: usize,
        png_bytes: Vec<u8>,
        cx: &mut Context<Self>,
    ) {
        let Some(paper) = self.papers.get(paper_id) else {
            return;
        };
        let paper_dir = paper.folder.clone();
        let folder_name = paper_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&paper.title)
            .to_owned();
        let pdf_name = self
            .views
            .get(&paper_id)
            .and_then(|v| v.path.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or(match mode {
                1 => "双语版.pdf",
                2 => "译文.pdf",
                _ => "原文.pdf",
            })
            .to_owned();
        let mode_label = match mode {
            1 => "双语版",
            2 => "纯译文",
            _ => "原文",
        };
        match save_image_bytes_to_assets(&paper_dir, &png_bytes, "png") {
            Ok(md_img) => {
                let link_line = format!(
                    "[[论文/{folder_name}/{pdf_name}#page={p}|{mode_label} · 第 {p} 页]]",
                    p = page + 1
                );
                self.notes = true;
                self.notes_tab = 2;
                self.ensure_note_loaded(paper_id);
                self.push_note_undo(paper_id, "截屏插入笔记");
                if let Some(ed) = &mut self.note_editor {
                    let insert_at = ed
                        .editing_line
                        .map(|i| (i + 1).min(ed.lines.len()))
                        .unwrap_or(ed.lines.len());
                    ed.lines.insert(insert_at, link_line);
                    ed.lines.insert(insert_at, md_img);
                    if insert_at > 0 && !ed.lines[insert_at - 1].trim().is_empty() {
                        ed.lines.insert(insert_at, String::new());
                    }
                }
                self.mark_note_dirty_and_schedule(cx);
                self.error = format!("已截取第 {} 页区域并插入笔记（附页码链接）", page + 1);
            }
            Err(e) => self.error = format!("截屏保存失败：{e}"),
        }
    }

    pub(super) fn note_format_action(
        &mut self,
        prefix: &str,
        suffix: &str,
        placeholder: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .note_editor
            .as_ref()
            .is_some_and(|e| e.editing_line.is_none())
        {
            let last = self
                .note_editor
                .as_ref()
                .map_or(0, |e| e.lines.len().saturating_sub(1));
            self.start_edit_note_line(last, w, cx);
        }
        self.note_line_input.update(cx, |inp, cx| {
            inp.wrap_or_insert(prefix, suffix, placeholder, cx);
        });
        self.note_line_input.focus_handle(cx).focus(w);
        if self.sync_note_editing_line_from_input(cx) {
            self.mark_note_dirty_and_schedule(cx);
        }
    }

    pub(super) fn note_handle_shortcut(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.note_editor.is_none() {
            return false;
        }
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        if m.control && !m.alt && !m.platform {
            match key {
                "b" => {
                    self.note_format_action("**", "**", "加粗", w, cx);
                    return true;
                }
                "i" => {
                    self.note_format_action("*", "*", "斜体", w, cx);
                    return true;
                }
                "e" | "`" => {
                    self.note_format_action("`", "`", "code", w, cx);
                    return true;
                }
                "m" => {
                    self.note_format_action("$", "$", "x^2", w, cx);
                    return true;
                }
                "x" if m.shift => {
                    self.note_format_action("~~", "~~", "删除线", w, cx);
                    return true;
                }
                "k" => {
                    self.note_format_action("[", "](url)", "链接", w, cx);
                    return true;
                }
                "l" => {
                    self.note_format_action("- [ ] ", "", "待办", w, cx);
                    return true;
                }
                "/" => {
                    if self.sync_note_editing_line_from_input(cx) {
                        self.mark_note_dirty_and_schedule(cx);
                    }
                    if let Some(ed) = &mut self.note_editor {
                        let next = !ed.source_mode;
                        ed.set_source_mode(next);
                    }
                    return true;
                }
                "s" => {
                    let _ = self.sync_note_editing_line_from_input(cx);
                    self.flush_note_save_sync(false);
                    return true;
                }
                "v" => {
                    let has_img = cx.read_from_clipboard().is_some_and(|item| {
                        item.entries()
                            .iter()
                            .any(|entry| matches!(entry, ClipboardEntry::Image(_)))
                    });
                    if has_img {
                        self.note_paste_image(w, cx);
                        return true;
                    }
                    if let Some(clip) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        let norm = clip.replace("\r\n", "\n").replace('\r', "\n");
                        if norm.contains('\n') {
                            let _ = self.sync_note_editing_line_from_input(cx);
                            if let Some(pid) = self.note_editor.as_ref().map(|e| e.paper_id) {
                                self.push_note_undo(pid, "粘贴多行内容");
                            }
                            let (cur_text, cur_off) = {
                                let inp = self.note_line_input.read(cx);
                                (inp.content.to_string(), inp.cursor_offset())
                            };
                            let mut split_at = cur_off.min(cur_text.len());
                            while split_at > 0 && !cur_text.is_char_boundary(split_at) {
                                split_at -= 1;
                            }
                            let prefix = &cur_text[..split_at];
                            let suffix = &cur_text[split_at..];
                            let parts: Vec<&str> = norm.split('\n').collect();
                            let last_len = parts.last().map_or(0, |s| s.len());
                            let last_merged = format!("{}{}", parts.last().copied().unwrap_or(""), suffix);
                            if let Some(ed) = &mut self.note_editor {
                                let idx = ed.editing_line.unwrap_or_else(|| ed.lines.len().saturating_sub(1));
                                if idx < ed.lines.len() {
                                    ed.lines[idx] = format!("{}{}", prefix, parts[0]);
                                    for (offset, p) in parts[1..parts.len() - 1].iter().enumerate() {
                                        ed.lines.insert(idx + 1 + offset, (*p).to_owned());
                                    }
                                    let final_idx = idx + parts.len() - 1;
                                    ed.lines.insert(final_idx, last_merged.clone());
                                    ed.editing_line = Some(final_idx);
                                    ed.last_edited_line = Some(final_idx);
                                }
                            }
                            self.note_line_input.update(cx, |inp, cx| {
                                inp.set_content_at(&last_merged, last_len, cx);
                            });
                            self.note_line_input.focus_handle(cx).focus(w);
                            self.mark_note_dirty_and_schedule(cx);
                            return true;
                        }
                    }
                    return false;
                }
                _ => return false,
            }
        }
        if !m.control && !m.alt && !m.platform {
            match key {
                "up" => {
                    let _ = self.sync_note_editing_line_from_input(cx);
                    if let Some(cur) = self.note_editor.as_ref().and_then(|e| e.editing_line) {
                        if cur > 0 {
                            self.start_edit_note_line(cur - 1, w, cx);
                            return true;
                        }
                    }
                }
                "down" => {
                    let _ = self.sync_note_editing_line_from_input(cx);
                    if let Some(ed) = &self.note_editor {
                        if let Some(cur) = ed.editing_line {
                            if cur + 1 < ed.lines.len() {
                                self.start_edit_note_line(cur + 1, w, cx);
                                return true;
                            }
                        }
                    }
                }
                "backspace" => {
                    let (at_start, sel_empty, cur_text) = {
                        let inp = self.note_line_input.read(cx);
                        (
                            inp.cursor_offset() == 0,
                            inp.is_selection_empty(),
                            inp.content.to_string(),
                        )
                    };
                    if at_start && sel_empty {
                        let _ = self.sync_note_editing_line_from_input(cx);
                        let can_merge = self
                            .note_editor
                            .as_ref()
                            .and_then(|ed| ed.editing_line.map(|c| c > 0 && c < ed.lines.len()))
                            .unwrap_or(false);
                        if can_merge {
                            if let Some(pid) = self.note_editor.as_ref().map(|e| e.paper_id) {
                                self.push_note_undo(pid, "合并上一行");
                            }
                            let merged_info = {
                                let Some(ed) = &mut self.note_editor else {
                                    return false;
                                };
                                let cur = ed.editing_line.unwrap();
                                ed.lines.remove(cur);
                                let prev = cur - 1;
                                let join_pos = ed.lines[prev].len();
                                ed.lines[prev].push_str(&cur_text);
                                ed.editing_line = Some(prev);
                                ed.last_edited_line = Some(prev);
                                (ed.lines[prev].clone(), join_pos)
                            };
                            self.note_line_input.update(cx, |inp, cx| {
                                inp.set_content_at(&merged_info.0, merged_info.1, cx);
                            });
                            self.note_line_input.focus_handle(cx).focus(w);
                            self.mark_note_dirty_and_schedule(cx);
                            return true;
                        }
                    }
                }
                "tab" => {
                    if !m.shift {
                        if let Some((open, cur, matches)) = self.wikilink_autocomplete_matches(cx) {
                            if let Some(first) = matches.first() {
                                self.apply_wikilink_completion(open, cur, first, w, cx);
                                return true;
                            }
                        }
                    }
                    let cur_text = self.note_line_input.read(cx).content.to_string();
                    let updated = if m.shift {
                        cur_text
                            .strip_prefix("  ")
                            .or_else(|| cur_text.strip_prefix('\t'))
                            .unwrap_or(&cur_text)
                            .to_owned()
                    } else {
                        format!("  {cur_text}")
                    };
                    self.note_line_input.update(cx, |inp, cx| {
                        inp.set_content(&updated, cx);
                    });
                    if self.sync_note_editing_line_from_input(cx) {
                        self.mark_note_dirty_and_schedule(cx);
                    }
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    fn render_inline_spans(
        &self,
        raw: &str,
        block_idx: usize,
        sub_idx: usize,
        line: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let spans = parse_inline_spans(raw);
        let mut r = row()
            .flex_wrap()
            .items_center()
            .gap_x_1()
            .w_full()
            .min_w_0();
        for (si, sp) in spans.into_iter().enumerate() {
            let el: AnyElement = match sp {
                InlineSpan::Text(t) => div().min_w_0().child(t).into_any_element(),
                InlineSpan::Bold(t) => div()
                    .min_w_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t)
                    .into_any_element(),
                InlineSpan::Italic(t) => div()
                    .min_w_0()
                    .italic()
                    .text_color(theme::color(SUB))
                    .child(t)
                    .into_any_element(),
                InlineSpan::Code(t) => div()
                    .px_1()
                    .rounded_sm()
                    .bg(rgb(0xf1f3f5))
                    .text_size(self.note_px(-1.))
                    .child(t)
                    .into_any_element(),
                InlineSpan::Strike(t) => div()
                    .min_w_0()
                    .line_through()
                    .text_color(theme::color(SUB))
                    .child(t)
                    .into_any_element(),
                InlineSpan::Math(t) => div()
                    .px_1()
                    .rounded_sm()
                    .bg(theme::color(SOFT))
                    .text_color(theme::color(ACC))
                    .text_size(self.note_px(-1.))
                    .child(t)
                    .into_any_element(),
                InlineSpan::WikiLink {
                    label,
                    target,
                    page,
                } => div()
                    .id(("md-wlink", block_idx * 1000 + sub_idx * 50 + si))
                    .px_1()
                    .rounded_sm()
                    .bg(theme::color(SOFT))
                    .text_color(theme::color(ACC))
                    .text_size(self.note_px(-1.))
                    .cursor_pointer()
                    .hover(|d| d.underline())
                    .child(label)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        if let Some(pg) = page {
                            if let Some(v) = s.views.get_mut(&s.focus) {
                                v.jump_to_page(pg);
                            }
                            s.maybe_sync_pair(false);
                        } else {
                            let needle = annot::wikilink_stem_lower(&target);
                            if needle == "论文书架" {
                                s.active = None;
                            } else if needle == "知识结构树" {
                                s.open_graph_modal();
                            } else if let Some(pid) = s.resolve_wikilink_paper(&target) {
                                s.open(pid, 0);
                            } else {
                                s.start_edit_note_line(line, w, cx);
                            }
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
                InlineSpan::Link { label, url, page } => {
                    let ex_id = extract_jump_page(&url).and_then(|(_, eid)| eid);
                    div()
                        .id(("md-link", block_idx * 1000 + sub_idx * 50 + si))
                        .px_1()
                        .rounded_sm()
                        .bg(theme::color(SOFT))
                        .text_color(theme::color(ACC))
                        .text_size(theme::font(-1.))
                        .cursor_pointer()
                        .hover(|d| d.underline())
                        .child(label)
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            if let Some(pg) = page {
                                s.jump_to_note_ref(pg, ex_id.as_deref(), cx);
                            } else {
                                s.start_edit_note_line(line, w, cx);
                            }
                            cx.notify();
                        }))
                        .into_any_element()
                }
            };
            r = r.child(el);
        }
        r.into_any_element()
    }

    pub(super) fn note_editor_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let id = self.focus;
        self.ensure_note_loaded(id);
        let paper_title = self.papers[id].title.clone();
        let (
            source_mode,
            save_status,
            dirty,
            draft_opt,
            conflict_opt,
            show_history,
            history_entries,
            editing_line,
            lines_clone,
            cached_blocks,
            paper_dir,
        ) = {
            let ed = self.note_editor.as_mut().unwrap();
            let source_mode = ed.source_mode;
            let lines_clone = if source_mode { ed.lines.clone() } else { Vec::new() };
            let blocks = if source_mode { Vec::new() } else { ed.parsed_blocks(&paper_title) };
            (
                source_mode,
                ed.save_status.clone(),
                ed.dirty,
                ed.draft_recovery.clone(),
                ed.conflict.clone(),
                ed.show_history,
                ed.history_entries.clone(),
                ed.editing_line,
                lines_clone,
                blocks,
                ed.paper_dir.clone(),
            )
        };

        let mut root = col().gap_2().flex_1().min_h_0().w_full();

        // Top control bar: Live / Source segmented slider + Save + History
        root = root.child(
            row()
                .flex_shrink_0()
                .gap_1p5()
                .items_center()
                .child(
                    seg_track()
                        .child(
                            seg_item(cx, "md-mode-live", "实时", !source_mode, |s, cx| {
                                if s.sync_note_editing_line_from_input(cx) {
                                    s.mark_note_dirty_and_schedule(cx);
                                }
                                if let Some(ed) = &mut s.note_editor {
                                    ed.set_source_mode(false);
                                }
                            })
                            .h(px(24.))
                            .px(px(9.)),
                        )
                        .child(
                            seg_item(cx, "md-mode-src", "源码", source_mode, |s, cx| {
                                if s.sync_note_editing_line_from_input(cx) {
                                    s.mark_note_dirty_and_schedule(cx);
                                }
                                if let Some(ed) = &mut s.note_editor {
                                    ed.set_source_mode(true);
                                }
                            })
                            .h(px(24.))
                            .px(px(9.)),
                        ),
                )
                .child(if dirty {
                    primary_button(cx, "md-save-now", "保存", |s, cx| {
                        let _ = s.sync_note_editing_line_from_input(cx);
                        s.flush_note_save_sync(false);
                    })
                    .h(px(28.))
                    .px(px(10.))
                    .text_size(theme::font(-1.5))
                } else {
                    tool_button(cx, "md-save-now", "保存", false, |s, cx| {
                        let _ = s.sync_note_editing_line_from_input(cx);
                        s.flush_note_save_sync(false);
                    })
                    .h(px(28.))
                    .px(px(9.))
                    .text_size(theme::font(-1.5))
                })
                .when(
                    self.note_undo.get(&id).is_some_and(|v| !v.is_empty()),
                    |d| {
                        d.child(
                            tool_button(cx, "md-undo-btn", "撤销", false, |s, cx| {
                                s.undo_note_edit(cx);
                            })
                            .h(px(28.))
                            .px(px(8.))
                            .text_size(theme::font(-1.5)),
                        )
                    },
                )
                .child(
                    tool_button(
                        cx,
                        "md-hist-toggle",
                        format!("历史({})", history_entries.len()),
                        show_history,
                        |s, _| {
                            if let Some(ed) = &mut s.note_editor {
                                ed.show_history = !ed.show_history;
                                ed.history_entries = list_history(&ed.paper_dir);
                            }
                        },
                    )
                    .h(px(28.))
                    .px(px(8.))
                    .text_size(theme::font(-1.5)),
                )
                .when(
                    self.note_editor
                        .as_ref()
                        .is_some_and(|e| missing_standard_sections(&e.lines) > 0),
                    |d| {
                        d.child(
                            tool_button(cx, "md-scaffold-sections", "补全分段", false, |s, cx| {
                                s.ensure_standard_note_sections(cx);
                            })
                            .h(px(28.))
                            .px(px(8.))
                            .text_size(theme::font(-1.5)),
                        )
                    },
                )
                .child(div().flex_1())
                .child(
                    div()
                        .text_size(theme::font(-2.))
                        .text_color(theme::color(if dirty { ACC } else { SUB }))
                        .child(save_status),
                ),
        );

        // Formatting bar: B / I / Code / Math / Task / Callout / Table / Paste Image
        let fmt_btn = |cx: &mut Context<Self>,
                       bid: &'static str,
                       label: &'static str,
                       pre: &'static str,
                       suf: &'static str,
                       ph: &'static str| {
            div()
                .id(bid)
                .px_1()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .text_size(theme::font(-1.))
                .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                .child(label)
                .on_click(cx.listener(move |s, _, w, cx| {
                    s.note_format_action(pre, suf, ph, w, cx);
                    cx.notify();
                }))
        };
        root = root.child(
            row()
                .flex_shrink_0()
                .gap_1()
                .flex_wrap()
                .px_1()
                .py_1()
                .bg(theme::color(BG))
                .rounded_md()
                .border_1()
                .border_color(theme::color(LINE))
                .child(fmt_btn(cx, "md-fmt-b", "B", "**", "**", "加粗"))
                .child(fmt_btn(cx, "md-fmt-i", "I", "*", "*", "斜体"))
                .child(fmt_btn(cx, "md-fmt-code", "</>", "`", "`", "code"))
                .child(fmt_btn(cx, "md-fmt-math", "$Σ$", "$", "$", "x^2"))
                .child(fmt_btn(cx, "md-fmt-task", "☑", "- [ ] ", "", "待办"))
                .child(fmt_btn(
                    cx,
                    "md-fmt-callout",
                    "Callout",
                    "> [!note] ",
                    "",
                    "要点",
                ))
                .child(fmt_btn(
                    cx,
                    "md-fmt-table",
                    "表格",
                    "| 列1 | 列2 |",
                    "",
                    "",
                ))
                .child(
                    div()
                        .id("md-fmt-img")
                        .px_1()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .text_size(theme::font(-1.))
                        .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                        .child("贴图")
                        .on_click(cx.listener(|s, _, w, cx| {
                            s.note_paste_image(w, cx);
                            cx.notify();
                        })),
                ),
        );

        // Draft recovery banner
        if let Some(draft_text) = draft_opt {
            root = root.child(
                col()
                    .p_2()
                    .gap_1()
                    .rounded_md()
                    .bg(rgb(0xfff9db))
                    .border_1()
                    .border_color(rgb(0xf59f00))
                    .child(div().text_size(theme::font(-1.)).child("检测到未落盘草稿"))
                    .child(
                        row()
                            .gap_2()
                            .child(button(cx, "md-draft-restore", "恢复草稿", true, move |s, cx| {
                                if let Some(ed) = &mut s.note_editor {
                                    if ed.source_mode {
                                        ed.lines = draft_text.lines().map(str::to_owned).collect();
                                    } else {
                                        let (fm, body) = split_frontmatter(&draft_text);
                                        ed.frontmatter = fm;
                                        ed.lines = body.lines().map(str::to_owned).collect();
                                    }
                                    ed.draft_recovery = None;
                                    ed.editing_line = None;
                                }
                                s.mark_note_dirty_and_schedule(cx);
                            }))
                            .child(button(cx, "md-draft-drop", "丢弃", false, |s, _| {
                                if let Some(ed) = &mut s.note_editor {
                                    let _ = fs::remove_file(draft_path(&ed.paper_dir));
                                    ed.draft_recovery = None;
                                }
                            })),
                    ),
            );
        }

        // External conflict diff & resolution banner
        if let Some(conf) = conflict_opt {
            let mut box_c = col()
                .p_2()
                .gap_1()
                .rounded_md()
                .bg(rgb(0xfff5f5))
                .border_1()
                .border_color(rgb(0xfa5252))
                .child(
                    div()
                        .text_size(theme::font(-1.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("检测到外部修改冲突（已暂停覆盖）"),
                );
            for (tag, line) in conf.diff_lines.iter().take(10) {
                let col_hex = if *tag == '+' { 0x2b8a3e } else { 0xc92a2a };
                box_c = box_c.child(
                    div()
                        .text_size(theme::font(-2.))
                        .text_color(rgb(col_hex))
                        .child(format!("{tag} {}", short(line, 48))),
                );
            }
            box_c = box_c.child(
                row()
                    .gap_1()
                    .child(button(cx, "md-conf-local", "保留本地", true, |s, cx| {
                        s.resolve_note_conflict(ConflictChoice::KeepLocal, cx);
                    }))
                    .child(button(cx, "md-conf-disk", "采用外部", false, |s, cx| {
                        s.resolve_note_conflict(ConflictChoice::UseDisk, cx);
                    }))
                    .child(button(cx, "md-conf-merge", "合并两者", false, |s, cx| {
                        s.resolve_note_conflict(ConflictChoice::MergeBoth, cx);
                    })),
            );
            root = root.child(box_c);
        }

        // Version history drawer
        if show_history {
            let mut hbox = col()
                .p_2()
                .gap_1()
                .rounded_md()
                .bg(theme::color(BG))
                .border_1()
                .border_color(theme::color(LINE))
                .child(muted(if self.tools.prefs.note_history_enabled {
                    format!(
                        "版本历史（最多 {} 版 / 间隔 {} 分 / 上限 {}MB）",
                        self.tools.prefs.note_history_max_versions,
                        self.tools.prefs.note_history_interval_mins,
                        self.tools.prefs.note_history_max_mb
                    )
                } else {
                    "版本历史已关闭（可在设置中重新开启）".into()
                }));
            if history_entries.is_empty() {
                hbox = hbox.child(muted("暂无历史快照"));
            } else {
                for (hi, entry) in history_entries.iter().enumerate() {
                    let hp = entry.path.clone();
                    hbox = hbox.child(
                        row()
                            .justify_between()
                            .gap_2()
                            .child(div().text_size(theme::font(-2.)).child(entry.label.clone()))
                            .child(button(
                                cx,
                                ("md-hist-restore", hi),
                                "恢复",
                                false,
                                move |s, cx| {
                                    if let Ok(text) = fs::read_to_string(&hp) {
                                        if let Some(ed) = &mut s.note_editor {
                                            if ed.source_mode {
                                                ed.lines = text.lines().map(str::to_owned).collect();
                                            } else {
                                                let (fm, body) = split_frontmatter(&text);
                                                ed.frontmatter = fm;
                                                ed.lines = body.lines().map(str::to_owned).collect();
                                            }
                                            ed.editing_line = None;
                                            ed.show_history = false;
                                        }
                                        s.mark_note_dirty_and_schedule(cx);
                                    }
                                },
                            )),
                    );
                }
            }
            root = root.child(hbox);
        }

        // Body: Source mode or Inline Live Preview mode
        let note_sz = self.note_px(0.);
        let mut content = col()
            .id("md-note-scroll")
            .gap_1()
            .flex_1()
            .min_h_0()
            .w_full()
            .text_size(note_sz)
            .overflow_y_scroll();
        if source_mode {
            for (li, line) in lines_clone.iter().enumerate() {
                if editing_line == Some(li) {
                    content = content.child(
                        row()
                            .gap_1()
                            .child(muted(format!("{:>3}", li + 1)).w(px(26.)).flex_shrink_0())
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .px_1()
                                    .text_size(self.note_px(-1.))
                                    .child(self.note_line_input.clone()),
                            ),
                    );
                } else {
                    content = content.child(
                        row()
                            .id(("md-src-line", li))
                            .gap_1()
                            .px_1()
                            .cursor_text()
                            .child(muted(format!("{:>3}", li + 1)).w(px(26.)).flex_shrink_0())
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(self.note_px(-1.))
                                    .child(if line.is_empty() {
                                        " ".to_owned()
                                    } else {
                                        line.clone()
                                    }),
                            )
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.start_edit_note_line(li, w, cx);
                                cx.notify();
                            })),
                    );
                }
            }
        } else {
            let blocks = cached_blocks;
            if blocks.is_empty() && editing_line.is_none() {
                content = content.child(
                    div()
                        .id("md-empty-start")
                        .p_3()
                        .rounded_md()
                        .bg(theme::color(BG))
                        .cursor_text()
                        .child(muted("点击此处开始编写论文笔记（支持 YAML、双链、公式、表格、任务、Callout 与贴图）"))
                        .on_click(cx.listener(|s, _, w, cx| {
                            s.start_edit_note_line(0, w, cx);
                            cx.notify();
                        })),
                );
            }
            let mut rendered_editor = false;
            for (bi, blk) in blocks.into_iter().enumerate() {
                let (blk_start, blk_end) = match &blk {
                    MdBlock::Heading { line, .. }
                    | MdBlock::Task { line, .. }
                    | MdBlock::Image { line, .. }
                    | MdBlock::Bullet { line, .. }
                    | MdBlock::Paragraph { line, .. } => (*line, *line),
                    MdBlock::Callout { start, end, .. }
                    | MdBlock::Quote { start, end, .. }
                    | MdBlock::CodeBlock { start, end, .. }
                    | MdBlock::MathBlock { start, end, .. }
                    | MdBlock::Table { start, end, .. } => (*start, *end),
                };
                if let Some(ed_li) = editing_line {
                    if !rendered_editor && ed_li < blk_start {
                        content = content.child(
                            div()
                                .w_full()
                                .min_w_0()
                                .px_1()
                                .child(self.note_line_input.clone()),
                        );
                        rendered_editor = true;
                    }
                }
                if let Some(ed_li) = editing_line {
                    if ed_li >= blk_start && ed_li <= blk_end && !matches!(blk, MdBlock::Quote { .. }) {
                        rendered_editor = true;
                        let mut edit_row = div().w_full().min_w_0().px_1();
                        if let MdBlock::Heading { level, .. } = &blk {
                            let sz = match level {
                                1 => self.note_px(4.),
                                2 => self.note_px(2.),
                                _ => self.note_px(1.),
                            };
                            edit_row = edit_row.py_1().text_size(sz).font_weight(FontWeight::SEMIBOLD);
                        }
                        content = content.child(edit_row.child(self.note_line_input.clone()));
                        continue;
                    }
                }
                let el: AnyElement = match blk {
                    MdBlock::Heading { line, level, text } => {
                        let sz = match level {
                            1 => self.note_px(4.),
                            2 => self.note_px(2.),
                            _ => self.note_px(1.),
                        };
                        let rendered = self.render_inline_spans(&text, bi, 0, line, cx);
                        div()
                            .id(("md-blk", bi))
                            .w_full()
                            .min_w_0()
                            .px_1()
                            .py_1()
                            .text_size(sz)
                            .font_weight(FontWeight::SEMIBOLD)
                            .cursor_text()
                            .child(rendered)
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.start_edit_note_line(line, w, cx);
                                cx.notify();
                            }))
                            .into_any_element()
                    }
                    MdBlock::Task {
                        line,
                        checked,
                        text,
                    } => {
                        let rendered = self.render_inline_spans(&text, bi, 0, line, cx);
                        row()
                            .id(("md-blk", bi))
                            .w_full()
                            .min_w_0()
                            .gap_2()
                            .py_1()
                            .px_1()
                            .rounded_md()
                            .hover(|d| d.bg(theme::color(BG)))
                            .child(
                                div()
                                    .id(("md-task-chk", bi))
                                    .cursor_pointer()
                                    .text_color(theme::color(if checked { ACC } else { SUB }))
                                    .child(if checked { "☑" } else { "☐" })
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        cx.stop_propagation();
                                        if let Some(ed) = &mut s.note_editor {
                                            if let Some(l) = ed.lines.get_mut(line) {
                                                if checked {
                                                    *l = l
                                                        .replacen("[x]", "[ ]", 1)
                                                        .replacen("[X]", "[ ]", 1);
                                                } else {
                                                    *l = l.replacen("[ ]", "[x]", 1);
                                                }
                                            }
                                        }
                                        s.mark_note_dirty_and_schedule(cx);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id(("md-task-txt", bi))
                                    .flex_1()
                                    .min_w_0()
                                    .cursor_text()
                                    .text_color(theme::color(if checked { SUB } else { INK }))
                                    .child(rendered)
                                    .on_click(cx.listener(move |s, _, w, cx| {
                                        s.start_edit_note_line(line, w, cx);
                                        cx.notify();
                                    })),
                            )
                            .into_any_element()
                    }
                    MdBlock::Callout {
                        start,
                        kind,
                        title,
                        lines,
                        ..
                    } => {
                        let (bg_hex, border_hex) = match kind.as_str() {
                            "warning" | "caution" => (0xfff9db, 0xf59f00),
                            "tip" | "success" => (0xebfbee, 0x37b24d),
                            "danger" | "error" => (0xfff5f5, 0xf03e3e),
                            _ => (0xeaf1ff, ACC),
                        };
                        let mut c = col()
                            .id(("md-blk", bi))
                            .w_full()
                            .min_w_0()
                            .p_2()
                            .gap_1()
                            .rounded_md()
                            .bg(rgb(bg_hex))
                            .border_l_4()
                            .border_color(rgb(border_hex))
                            .cursor_text()
                            .child(
                                div()
                                    .text_size(theme::font(-1.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(border_hex))
                                    .child(title),
                            )
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.start_edit_note_line(start, w, cx);
                                cx.notify();
                            }));
                        for (li_sub, l) in lines.iter().enumerate() {
                            if strip_html_comments(l).trim().is_empty() {
                                continue;
                            }
                            let rendered = self.render_inline_spans(l, bi, li_sub, start, cx);
                            c = c.child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .text_size(theme::font(-1.))
                                    .child(rendered),
                            );
                        }
                        c.into_any_element()
                    }
                    MdBlock::Quote { start, end, lines } => {
                        let jump_info = lines.iter().find_map(|l| {
                            extract_jump_page(l).or_else(|| parse_page_fragment(l).map(|p| (p, None)))
                        });
                        let mut card_body = col().w_full().min_w_0().gap_1();
                        for (li_sub, l) in lines.iter().enumerate() {
                            if strip_html_comments(l).trim().is_empty() {
                                continue;
                            }
                            let rendered = self.render_inline_spans(l, bi, li_sub, start, cx);
                            card_body = card_body.child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .text_size(theme::font(-1.))
                                    .child(rendered),
                            );
                        }
                        let card = div()
                            .id(("md-blk", bi))
                            .w_full()
                            .min_w_0()
                            .pl_3()
                            .pr_2()
                            .py_2()
                            .border_1()
                            .border_color(theme::color(LINE))
                            .border_l_4()
                            .border_color(theme::color(ACC))
                            .bg(theme::color(BG))
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|d| d.bg(theme::color(SOFT)))
                            .child(
                                row()
                                    .w_full()
                                    .items_start()
                                    .gap_2()
                                    .child(card_body.flex_1())
                                    .child(
                                        div()
                                            .id(("md-qdel", bi))
                                            .flex_shrink_0()
                                            .px_1()
                                            .rounded_sm()
                                            .text_size(theme::font(-2.))
                                            .text_color(theme::color(SUB))
                                            .cursor_pointer()
                                            .hover(|d| d.bg(rgb(0xfff5f5)).text_color(rgb(0xc92a2a)))
                                            .child("×")
                                            .on_click(cx.listener(move |s, _, w, cx| {
                                                cx.stop_propagation();
                                                s.note_delete_block_range(start, end, w, cx);
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .on_click(cx.listener(move |s, _, w, cx| {
                                if let Some((pg, ex_id)) = jump_info.as_ref() {
                                    s.jump_to_note_ref(*pg, ex_id.as_deref(), cx);
                                } else {
                                    s.note_insert_line_at(end + 1, w, cx);
                                }
                                cx.notify();
                            }));
                        col()
                            .w_full()
                            .min_w_0()
                            .child(
                                div()
                                    .id(("md-q-before", bi))
                                    .w_full()
                                    .h(px(8.))
                                    .cursor_text()
                                    .on_click(cx.listener(move |s, _, w, cx| {
                                        s.note_insert_line_at(start, w, cx);
                                        cx.notify();
                                    })),
                            )
                            .child(card)
                            .child(
                                div()
                                    .id(("md-q-after", bi))
                                    .w_full()
                                    .h(px(8.))
                                    .cursor_text()
                                    .on_click(cx.listener(move |s, _, w, cx| {
                                        s.note_insert_line_at(end + 1, w, cx);
                                        cx.notify();
                                    })),
                            )
                            .into_any_element()
                    }
                    MdBlock::CodeBlock {
                        start, lang, code, ..
                    } => col()
                        .id(("md-blk", bi))
                        .p_2()
                        .gap_1()
                        .rounded_md()
                        .bg(rgb(0xf1f3f5))
                        .border_1()
                        .border_color(theme::color(LINE))
                        .cursor_text()
                        .when(!lang.is_empty(), |d| d.child(muted(lang)))
                        .child(div().text_size(theme::font(-1.)).child(code))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.start_edit_note_line(start, w, cx);
                            cx.notify();
                        }))
                        .into_any_element(),
                    MdBlock::MathBlock { start, expr, .. } => div()
                        .id(("md-blk", bi))
                        .p_2()
                        .rounded_md()
                        .bg(theme::color(SOFT))
                        .text_color(theme::color(ACC))
                        .text_size(theme::font(-1.))
                        .cursor_text()
                        .child(format!("∑  {expr}"))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.start_edit_note_line(start, w, cx);
                            cx.notify();
                        }))
                        .into_any_element(),
                    MdBlock::Table {
                        start,
                        headers,
                        rows,
                        ..
                    } => {
                        let mut tbl = col()
                            .id(("md-blk", bi))
                            .rounded_md()
                            .border_1()
                            .border_color(theme::color(LINE))
                            .overflow_hidden()
                            .cursor_text()
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.start_edit_note_line(start, w, cx);
                                cx.notify();
                            }));
                        let mut hrow = row().bg(theme::color(BG)).border_b_1().border_color(theme::color(LINE));
                        for h in headers {
                            hrow = hrow.child(
                                div()
                                    .flex_1()
                                    .px_2()
                                    .py_1()
                                    .text_size(theme::font(-1.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(h),
                            );
                        }
                        tbl = tbl.child(hrow);
                        for r in rows {
                            let mut drow = row().border_b_1().border_color(theme::color(LINE));
                            for cell in r {
                                drow = drow.child(
                                    div()
                                        .flex_1()
                                        .px_2()
                                        .py_1()
                                        .text_size(theme::font(-1.))
                                        .child(cell),
                                );
                            }
                            tbl = tbl.child(drow);
                        }
                        tbl.into_any_element()
                    }
                    MdBlock::Image {
                        line,
                        alt,
                        rel_path,
                    } => {
                        let abs = paper_dir.join(&rel_path);
                        let mut box_i = col()
                            .id(("md-blk", bi))
                            .p_1()
                            .gap_1()
                            .rounded_md()
                            .bg(theme::color(BG))
                            .border_1()
                            .border_color(theme::color(LINE))
                            .cursor_text()
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.start_edit_note_line(line, w, cx);
                                cx.notify();
                            }));
                        if abs.is_file() {
                            box_i = box_i.child(
                                gpui::img(abs)
                                    .max_w_full()
                                    .max_h(px(200.))
                                    .object_fit(ObjectFit::Contain),
                            );
                        } else {
                            box_i = box_i.child(muted(format!("图片未找到：{rel_path}")));
                        }
                        if !alt.is_empty() {
                            box_i = box_i.child(muted(alt));
                        }
                        box_i.into_any_element()
                    }
                    MdBlock::Bullet { line, text } => {
                        let rendered = self.render_inline_spans(&text, bi, 0, line, cx);
                        row()
                            .id(("md-blk", bi))
                            .w_full()
                            .min_w_0()
                            .gap_2()
                            .px_1()
                            .cursor_text()
                            .child(muted("•"))
                            .child(div().flex_1().min_w_0().child(rendered))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.start_edit_note_line(line, w, cx);
                                cx.notify();
                            }))
                            .into_any_element()
                    }
                    MdBlock::Paragraph { line, text } => {
                        let rendered = self.render_inline_spans(&text, bi, 0, line, cx);
                        div()
                            .id(("md-blk", bi))
                            .w_full()
                            .min_w_0()
                            .px_1()
                            .py_1()
                            .cursor_text()
                            .child(rendered)
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.start_edit_note_line(line, w, cx);
                                cx.notify();
                            }))
                            .into_any_element()
                    }
                };
                content = content.child(el);
            }
            if editing_line.is_some() && !rendered_editor {
                content = content.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .px_1()
                        .child(self.note_line_input.clone()),
                );
            }
        }

        // Clickable empty canvas at bottom to start writing Markdown anywhere below
        content = content.child(
            div()
                .id("md-add-line")
                .mt_1()
                .flex_1()
                .min_h(px(120.))
                .w_full()
                .px_1()
                .py_1()
                .cursor_text()
                .on_click(cx.listener(|s, _, w, cx| {
                    let next = s.note_editor.as_ref().map_or(0, |e| e.lines.len());
                    s.note_insert_line_at(next, w, cx);
                    cx.notify();
                })),
        );

        let wiki_popup = if editing_line.is_some() {
            self.wikilink_autocomplete_matches(cx).map(|(open, cur, matches)| {
                let mut box_w = col()
                    .id("md-wiki-ac")
                    .w_full()
                    .p_1p5()
                    .gap(px(2.))
                    .rounded_md()
                    .bg(theme::surface())
                    .border_1()
                    .border_color(theme::color(ACC))
                    .shadow_md()
                    .child(
                        div()
                            .px_1()
                            .text_size(theme::font(-2.5))
                            .text_color(theme::color(SUB))
                            .child("[[ 论文双链联想（点击插入 / Tab 补全首项）"),
                    );
                for (mi, title) in matches.into_iter().enumerate() {
                    let title_click = title.clone();
                    box_w = box_w.child(
                        div()
                            .id(("md-wiki-item", mi))
                            .px_2()
                            .py(px(3.))
                            .rounded_sm()
                            .cursor_pointer()
                            .text_size(theme::font(-1.5))
                            .text_color(theme::color(INK))
                            .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                            .child(short(&title, 54))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                cx.stop_propagation();
                                s.apply_wikilink_completion(open, cur, &title_click, w, cx);
                                cx.notify();
                            })),
                    );
                }
                box_w
            })
        } else {
            None
        };

        root.child(content)
            .when_some(wiki_popup, |d, pop| d.child(pop))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        HistoryConfig, InlineSpan, MdBlock, SaveOutcome, compute_line_diff, draft_path,
        extract_jump_page, list_history, parse_inline_spans, parse_markdown_blocks,
        record_history_snapshot, save_image_bytes_to_assets, save_note_atomic_checked,
        split_frontmatter, strip_html_comments, text_hash, write_atomic_file,
    };

    #[test]
    fn strip_html_comments_and_inline_spans_parse_ps8_and_wikilinks() {
        let raw = "[[论文/Decoding Speech From Neural Signals/原文.pdf#page=3|原文 · 第 3 页]] <!--ps8:%7B%22id%22%3A%22ade95%22%7D-->";
        assert_eq!(
            strip_html_comments(raw).trim(),
            "[[论文/Decoding Speech From Neural Signals/原文.pdf#page=3|原文 · 第 3 页]]"
        );
        let spans = parse_inline_spans(raw);
        assert!(spans.iter().any(|s| matches!(
            s,
            InlineSpan::WikiLink { label, page: Some(2), .. } if label == "原文 · 第 3 页"
        )));
        assert!(!spans.iter().any(|s| matches!(s, InlineSpan::Text(t) if t.contains("ps8"))));

        let rich = "重点 **加粗** *斜体* `code` ~~删~~ $E=mc^2$ [第 2 页](papershelf://jump/u?p=2)";
        let rspans = parse_inline_spans(rich);
        assert!(rspans.contains(&InlineSpan::Bold("加粗".into())));
        assert!(rspans.contains(&InlineSpan::Italic("斜体".into())));
        assert!(rspans.contains(&InlineSpan::Code("code".into())));
        assert!(rspans.contains(&InlineSpan::Strike("删".into())));
        assert!(rspans.contains(&InlineSpan::Math("E=mc^2".into())));
        assert!(rspans.iter().any(|s| matches!(
            s,
            InlineSpan::Link { label, page: Some(1), .. } if label == "第 2 页"
        )));
    }
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ps-md-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parse_markdown_blocks_and_hide_duplicate_title_and_yaml() {
        let raw = "---\ntitle: Neural Speech Decoding\ntopics: [BCI]\n---\n\n# Neural Speech Decoding\n\n## Method\n- [ ] Check electrode layout\n- [x] Verify sampling rate\n> [!tip] Key Insight\n> Use high-gamma band.\n> — [第 4 页](papershelf://jump/u1?v=original&p=4&id=ex-1)\n```rust\nlet x = 1;\n```\n$$\nE = mc^2\n$$\n| Model | Acc |\n|---|---|\n| CNN | 92% |\n![](assets/fig1.png)\nSee [[Other Paper]] ^blk1\n";
        let (fm, body) = split_frontmatter(raw);
        assert!(fm.starts_with("---\n"));
        assert!(fm.contains("topics: [BCI]"));

        let blocks = parse_markdown_blocks(&body, "Neural Speech Decoding", true);
        // Leading duplicate H1 should be hidden in live preview
        assert!(!blocks.iter().any(|b| matches!(b, MdBlock::Heading { level: 1, .. })));
        assert!(blocks.iter().any(|b| matches!(b, MdBlock::Heading { level: 2, text, .. } if text == "Method")));
        assert!(blocks.iter().any(|b| matches!(b, MdBlock::Task { checked: false, .. })));
        assert!(blocks.iter().any(|b| matches!(b, MdBlock::Task { checked: true, .. })));
        assert!(blocks.iter().any(|b| matches!(b, MdBlock::Callout { kind, .. } if kind == "tip")));
        assert!(blocks.iter().any(|b| matches!(b, MdBlock::CodeBlock { lang, .. } if lang == "rust")));
        assert!(blocks.iter().any(|b| matches!(b, MdBlock::MathBlock { expr, .. } if expr == "E = mc^2")));
        assert!(blocks.iter().any(|b| matches!(b, MdBlock::Table { headers, rows, .. } if headers.len() == 2 && rows.len() == 1)));
        assert!(blocks.iter().any(|b| matches!(b, MdBlock::Image { rel_path, .. } if rel_path == "assets/fig1.png")));
        assert_eq!(
            extract_jump_page("> — [第 4 页](papershelf://jump/u1?v=original&p=4&id=ex-1)"),
            Some((3, Some("ex-1".to_owned())))
        );
    }

    #[test]
    fn atomic_save_draft_recovery_and_external_conflict_merge() {
        let dir = tmp_dir("conflict");
        let note = dir.join("paper.md");
        let initial = "---\ntitle: Demo\n---\nLine A\nLine B\n";
        write_atomic_file(&note, initial.as_bytes()).unwrap();
        let base_hash = text_hash(initial);
        let cfg = HistoryConfig {
            enabled: true,
            max_versions: 5,
            interval_secs: 600,
            max_bytes: 200 * 1024 * 1024,
        };

        // Draft file created before save, removed upon clean save
        write_atomic_file(&draft_path(&dir), b"draft").unwrap();
        let updated = "---\ntitle: Demo\n---\nLine A\nLine B edited\n";
        let res = save_note_atomic_checked(&note, &dir, &base_hash, updated, &cfg, false).unwrap();
        let new_hash = match res {
            SaveOutcome::Saved { hash } => hash,
            other => panic!("expected Saved, got {other:?}"),
        };
        assert!(!draft_path(&dir).exists());

        // Simulate external modification on disk
        let ext = "---\ntitle: Demo\n---\nLine A\nLine B external\n";
        fs::write(&note, ext).unwrap();
        let local2 = "---\ntitle: Demo\n---\nLine A\nLine B local2\n";
        let conf = save_note_atomic_checked(&note, &dir, &new_hash, local2, &cfg, false).unwrap();
        match conf {
            SaveOutcome::Conflict { disk_text, .. } => {
                assert_eq!(disk_text, ext);
                let diff = compute_line_diff(local2, &disk_text);
                assert!(diff.iter().any(|(c, l)| *c == '-' && l.contains("external")));
                assert!(diff.iter().any(|(c, l)| *c == '+' && l.contains("local2")));
            }
            other => panic!("expected Conflict, got {other:?}"),
        }
        // Disk must not have been overwritten during conflict
        assert_eq!(fs::read_to_string(&note).unwrap(), ext);

        // Force overwrite succeeds and preserves disk version in history
        let forced = save_note_atomic_checked(&note, &dir, &new_hash, local2, &cfg, true).unwrap();
        assert!(matches!(forced, SaveOutcome::Saved { .. }));
        assert_eq!(fs::read_to_string(&note).unwrap(), local2);
        assert!(!list_history(&dir).is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn version_history_respects_interval_cap_and_disable_and_assets_paste() {
        let dir = tmp_dir("hist");
        let cfg = HistoryConfig {
            enabled: true,
            max_versions: 3,
            interval_secs: 600,
            max_bytes: 200 * 1024 * 1024,
        };
        assert!(record_history_snapshot(&dir, "v1", &cfg, false, 1000).unwrap());
        // Within 10-min interval -> skipped
        assert!(!record_history_snapshot(&dir, "v2", &cfg, false, 1200).unwrap());
        // Duplicate content after interval -> skipped
        assert!(!record_history_snapshot(&dir, "v1", &cfg, false, 1700).unwrap());
        // Distinct versions spaced by >= 600s
        assert!(record_history_snapshot(&dir, "v2", &cfg, false, 1700).unwrap());
        assert!(record_history_snapshot(&dir, "v3", &cfg, false, 2400).unwrap());
        assert!(record_history_snapshot(&dir, "v4", &cfg, false, 3100).unwrap());
        // Capped at max_versions = 3
        assert_eq!(list_history(&dir).len(), 3);

        // Disabled config writes nothing
        let off = HistoryConfig {
            enabled: false,
            ..cfg
        };
        assert!(!record_history_snapshot(&dir, "v5", &off, true, 4000).unwrap());

        // Image paste creates assets/ on demand with relative Markdown link
        let link = save_image_bytes_to_assets(&dir, b"\x89PNG\r\n\x1a\nfake", "png").unwrap();
        assert!(link.starts_with("![](assets/img-"));
        assert!(link.ends_with(".png)"));
        let rel = link.trim_start_matches("![](").trim_end_matches(')');
        assert!(dir.join(rel).is_file());

        let _ = fs::remove_dir_all(&dir);
    }
}
