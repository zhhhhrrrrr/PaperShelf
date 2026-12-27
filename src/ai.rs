use super::*;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AiProvider {
    #[default]
    CodexCli,
    OpenAI,
    Ollama,
    LmStudio,
}

impl AiProvider {
    pub fn legacy_id(self) -> &'static str {
        match self {
            Self::CodexCli => "codex-cli",
            Self::OpenAI => "openai",
            Self::Ollama => "ollama",
            Self::LmStudio => "lm-studio",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AiProviderKind {
    CodexCli,
    #[default]
    OpenaiCompatible,
    Ollama,
    LmStudio,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiModelEntry {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub description: String,
}

impl AiModelEntry {
    pub fn display_name(&self) -> &str {
        if self.label.trim().is_empty() {
            self.id.as_str()
        } else {
            self.label.as_str()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiProviderEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub kind: AiProviderKind,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub api_key_ref: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub api_key: String,
    #[serde(default)]
    pub models: Vec<AiModelEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiModelsConfig {
    #[serde(default = "default_models_config_version")]
    pub version: u32,
    #[serde(default)]
    pub providers: Vec<AiProviderEntry>,
}

fn default_models_config_version() -> u32 {
    1
}

impl Default for AiModelsConfig {
    fn default() -> Self {
        let openai_url = format!("{}://{}/v1", "https", "api.openai.com");
        Self {
            version: 1,
            providers: vec![
                AiProviderEntry {
                    id: "codex-cli".into(),
                    name: "Codex CLI".into(),
                    kind: AiProviderKind::CodexCli,
                    base_url: String::new(),
                    api_key_ref: String::new(),
                    api_key: String::new(),
                    models: vec![
                        AiModelEntry {
                            id: "gpt-6.3-astra".into(),
                            label: "GPT-6.3 Astra".into(),
                            description: "旗舰深度推理与代码模型".into(),
                        },
                        AiModelEntry {
                            id: "gpt-6.2-sol".into(),
                            label: "GPT-6.2 Sol".into(),
                            description: "日常主力均衡模型".into(),
                        },
                        AiModelEntry {
                            id: "gpt-6.1-terra".into(),
                            label: "GPT-6.1 Terra".into(),
                            description: "快速视觉与精准写作模型".into(),
                        },
                        AiModelEntry {
                            id: "gpt-6-luna".into(),
                            label: "GPT-6 Luna".into(),
                            description: "轻量高速高性价比模型".into(),
                        },
                        AiModelEntry {
                            id: "codex".into(),
                            label: "codex (默认)".into(),
                            description: "沿用本机 Codex 默认配置".into(),
                        },
                    ],
                },
                AiProviderEntry {
                    id: "openai".into(),
                    name: "OpenAI 兼容".into(),
                    kind: AiProviderKind::OpenaiCompatible,
                    base_url: openai_url,
                    api_key_ref: "openai_api_key".into(),
                    api_key: String::new(),
                    models: vec![
                        AiModelEntry {
                            id: "gpt-6.3-astra".into(),
                            label: "GPT-6.3 Astra".into(),
                            description: "旗舰深度推理与研究模型".into(),
                        },
                        AiModelEntry {
                            id: "gpt-6.2-sol".into(),
                            label: "GPT-6.2 Sol".into(),
                            description: "日常主力均衡模型".into(),
                        },
                        AiModelEntry {
                            id: "gpt-6.1-terra".into(),
                            label: "GPT-6.1 Terra".into(),
                            description: "快速视觉与精准写作模型".into(),
                        },
                        AiModelEntry {
                            id: "gpt-6-luna".into(),
                            label: "GPT-6 Luna".into(),
                            description: "轻量高速高性价比模型".into(),
                        },
                    ],
                },
            ],
        }
    }
}

pub fn models_config_path() -> PathBuf {
    translate::resources_dir().join("native").join("ai-models.json")
}

pub fn load_or_create_models_config(path: &Path) -> (AiModelsConfig, Option<String>) {
    if !path.exists() {
        let def = AiModelsConfig::default();
        if let Some(p) = path.parent() {
            let _ = fs::create_dir_all(p);
        }
        if let Ok(text) = serde_json::to_string_pretty(&def) {
            let _ = fs::write(path, text);
        }
        return (def, None);
    }
    match fs::read_to_string(path) {
        Ok(raw) => match serde_json::from_str::<AiModelsConfig>(&raw) {
            Ok(cfg) if !cfg.providers.is_empty() => (cfg, None),
            Ok(_) => (
                AiModelsConfig::default(),
                Some("ai-models.json 的 providers 为空，已回退默认列表".into()),
            ),
            Err(e) => (
                AiModelsConfig::default(),
                Some(format!("ai-models.json 解析失败：{e}")),
            ),
        },
        Err(e) => (
            AiModelsConfig::default(),
            Some(format!("无法读取 ai-models.json：{e}")),
        ),
    }
}

pub fn read_auth_key_from(path: &Path, key_name: &str) -> String {
    let field = key_name.trim();
    if field.is_empty() {
        return String::new();
    }
    let Ok(raw) = fs::read_to_string(path) else {
        return String::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return String::new();
    };
    v.get(field)
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_owned())
        .unwrap_or_default()
}

#[cfg(windows)]
fn open_json_in_text_editor(path: &Path) {
    let mut vscode_candidates: Vec<PathBuf> = Vec::new();
    if let Ok(la) = std::env::var("LOCALAPPDATA") {
        vscode_candidates.push(PathBuf::from(la).join(r"Programs\Microsoft VS Code\Code.exe"));
    }
    vscode_candidates.push(PathBuf::from(r"C:\Program Files\Microsoft VS Code\Code.exe"));
    vscode_candidates.push(PathBuf::from(r"C:\Program Files (x86)\Microsoft VS Code\Code.exe"));
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let low = dir.to_string_lossy().to_ascii_lowercase();
            if low.contains("antigravity") {
                continue;
            }
            if low.contains("vs code") || low.contains("vscode") {
                let exe = dir.join("Code.exe");
                if exe.is_file() {
                    vscode_candidates.push(exe);
                } else if let Some(parent) = dir.parent() {
                    let up = parent.join("Code.exe");
                    if up.is_file() {
                        vscode_candidates.push(up);
                    }
                }
            }
        }
    }
    for exe in vscode_candidates {
        if exe.is_file() && Command::new(&exe).arg(path).spawn().is_ok() {
            return;
        }
    }
    let _ = Command::new("notepad.exe").arg(path).spawn();
}

#[cfg(not(windows))]
fn open_json_in_text_editor(path: &Path) {
    let _ = tab_menu::open_uri(&path.to_string_lossy());
}

pub fn open_models_config_in_editor() -> PathBuf {
    let p = models_config_path();
    let _ = load_or_create_models_config(&p);
    open_json_in_text_editor(&p);
    p
}

pub fn open_auth_config_in_editor() -> PathBuf {
    let p = translate::auth_path();
    if !p.exists() {
        if let Some(par) = p.parent() {
            let _ = fs::create_dir_all(par);
        }
        let tpl = serde_json::json!({
            "openai_api_key": ""
        });
        if let Ok(text) = serde_json::to_string_pretty(&tpl) {
            let _ = fs::write(&p, text);
        }
    }
    open_json_in_text_editor(&p);
    p
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ReasoningEffort {
    Low,
    #[default]
    Medium,
    High,
}

impl ReasoningEffort {
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "低推理",
            Self::Medium => "中推理",
            Self::High => "高推理",
        }
    }

    pub fn api_value(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AiPermission {
    #[default]
    ReadOnly,
    NoteWrite,
}

impl AiPermission {
    pub fn label(self) -> &'static str {
        match self {
            Self::ReadOnly => "只读",
            Self::NoteWrite => "可写笔记",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum ChatScope {
    Paper(String),
    Topic(String),
    Library,
}

impl Default for ChatScope {
    fn default() -> Self {
        Self::Library
    }
}

impl ChatScope {
    pub fn label(&self) -> String {
        match self {
            Self::Paper(_) => "单篇".into(),
            Self::Topic(t) => format!("专题:{t}"),
            Self::Library => "全库".into(),
        }
    }

    pub fn file_key(&self) -> String {
        match self {
            Self::Paper(uid) => format!("paper-{}", sanitize_key(uid)),
            Self::Topic(t) => format!("topic-{}", sanitize_key(t)),
            Self::Library => "library".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextChip {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub payload: String,
    pub removable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolLogEntry {
    pub name: String,
    pub summary: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteUndoSnapshot {
    pub note_path: PathBuf,
    pub snapshot_path: Option<PathBuf>,
    pub before_text: String,
    pub after_text: String,
    pub undone: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlossaryProposal {
    pub term: String,
    pub zh: String,
    pub domain: String,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum PendingAiAction {
    GlossaryBatch {
        items: Vec<GlossaryProposal>,
        applied: bool,
    },
    MetadataSuggestion {
        paper_uid: String,
        field: String,
        value: String,
        applied: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: String,
    pub role: String,
    pub content: String,
    #[serde(default)]
    pub tool_logs: Vec<ToolLogEntry>,
    #[serde(default)]
    pub page_refs: Vec<usize>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub compressed: bool,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub undo_snapshot: Option<NoteUndoSnapshot>,
    #[serde(default)]
    pub pending_action: Option<PendingAiAction>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatSession {
    pub id: String,
    pub title: String,
    pub scope: ChatScope,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub messages: Vec<ChatMessage>,
    #[serde(default)]
    pub updated_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillEntry {
    pub name: String,
    pub description: String,
    pub skill_md_path: PathBuf,
    pub allow_implicit: bool,
    pub built_in: bool,
}

pub enum AiMsg {
    ReplyDone {
        session_id: String,
        content: String,
        tool_logs: Vec<ToolLogEntry>,
        pending_action: Option<PendingAiAction>,
        undo_snapshot: Option<NoteUndoSnapshot>,
    },
    ReplyErr {
        session_id: String,
        error: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiMenu {
    Scope,
    Permission,
    Model,
    Reasoning,
    AtPicker,
}

pub struct AiState {
    pub scope: ChatScope,
    pub sessions: Vec<ChatSession>,
    pub active_session_id: String,
    pub show_history: bool,
    pub show_skills: bool,
    pub show_summary_edit: bool,
    pub open_menu: Option<AiMenu>,
    pub expanded_tools: HashSet<String>,
    pub permission: AiPermission,
    pub chips: Vec<ContextChip>,
    pub include_full_text: bool,
    pub running: bool,
    pub cancel: Arc<AtomicBool>,
    pub queue: Vec<String>,
    pub status: String,
    pub last_user_prompt: String,
    pub skills: Vec<SkillEntry>,
    pub models_config: AiModelsConfig,
    pub models_config_err: Option<String>,
    pub tx: async_channel::Sender<AiMsg>,
    pub rx: async_channel::Receiver<AiMsg>,
}

impl AiState {
    pub fn new() -> Self {
        let (tx, rx) = async_channel::unbounded();
        let skills = discover_skills(&skill_roots());
        let (models_config, models_config_err) = load_or_create_models_config(&models_config_path());
        Self {
            scope: ChatScope::Library,
            sessions: Vec::new(),
            active_session_id: String::new(),
            show_history: false,
            show_skills: false,
            show_summary_edit: false,
            open_menu: None,
            expanded_tools: HashSet::new(),
            permission: AiPermission::ReadOnly,
            chips: Vec::new(),
            include_full_text: false,
            running: false,
            cancel: Arc::new(AtomicBool::new(false)),
            queue: Vec::new(),
            status: String::new(),
            last_user_prompt: String::new(),
            skills,
            models_config,
            models_config_err,
            tx,
            rx,
        }
    }

    pub fn active_session(&self) -> Option<&ChatSession> {
        self.sessions.iter().find(|s| s.id == self.active_session_id)
    }

    pub fn active_session_mut(&mut self) -> Option<&mut ChatSession> {
        let id = self.active_session_id.clone();
        self.sessions.iter_mut().find(|s| s.id == id)
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn sanitize_key(s: &str) -> String {
    let out: String = s
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    if out.is_empty() {
        "default".into()
    } else {
        out
    }
}

pub fn ai_chats_dir() -> PathBuf {
    translate::resources_dir().join("native").join("ai-chats")
}

pub fn skill_roots() -> Vec<PathBuf> {
    vec![
        translate::resources_dir().join("native").join("skills"),
        library::root().join("skills"),
    ]
}

pub fn sessions_file(scope: &ChatScope) -> PathBuf {
    ai_chats_dir().join(format!("{}.json", scope.file_key()))
}

pub fn load_sessions(path: &Path) -> Vec<ChatSession> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<ChatSession>>(&s).ok())
        .unwrap_or_default()
}

pub fn save_sessions(path: &Path, sessions: &[ChatSession]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建会话目录失败：{e}"))?;
    }
    let json = serde_json::to_vec_pretty(sessions).map_err(|e| format!("序列化会话失败：{e}"))?;
    markdown::write_atomic_file(path, &json)
}

pub fn export_session_markdown(session: &ChatSession) -> String {
    let mut out = format!("# {}\n\n- 范围：{}\n", session.title, session.scope.label());
    if !session.summary.trim().is_empty() {
        out.push_str(&format!("\n## 上下文摘要\n\n{}\n", session.summary.trim()));
    }
    out.push_str("\n## 对话记录\n\n");
    for m in &session.messages {
        let role = if m.role == "user" { "用户" } else { "AI" };
        let pin = if m.pinned { " [固定]" } else { "" };
        out.push_str(&format!("### {role}{pin}\n\n{}\n\n", m.content.trim()));
        if !m.tool_logs.is_empty() {
            out.push_str("工具记录：\n");
            for t in &m.tool_logs {
                out.push_str(&format!("- `{}`: {}\n", t.name, t.summary));
            }
            out.push('\n');
        }
    }
    out
}

/// Extract verified 1-based page references from text like `[第 3 页]`, `第3页`, `#page=3`.
pub fn extract_page_refs(text: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if text[i..].starts_with("#page=") {
            let rest = &text[i + 6..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(p) = digits.parse::<usize>() {
                if p > 0 && !out.contains(&p) {
                    out.push(p);
                }
            }
            i += 6;
            continue;
        }
        if text[i..].starts_with("第") {
            let rest = &text[i + "第".len()..];
            let trimmed = rest.trim_start();
            let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() {
                let after = trimmed[digits.len()..].trim_start();
                if after.starts_with('页') {
                    if let Ok(p) = digits.parse::<usize>() {
                        if p > 0 && !out.contains(&p) {
                            out.push(p);
                        }
                    }
                }
            }
            i += "第".len();
            continue;
        }
        i += text[i..].chars().next().map_or(1, |c| c.len_utf8());
    }
    out
}

fn parse_skill_frontmatter(raw: &str) -> (String, String) {
    let mut name = String::new();
    let mut desc = String::new();
    let trimmed = raw.trim_start();
    if let Some(rest) = trimmed.strip_prefix("---") {
        if let Some(end) = rest.find("\n---") {
            for line in rest[..end].lines() {
                let l = line.trim();
                if let Some(v) = l.strip_prefix("name:") {
                    name = v.trim().trim_matches('"').trim_matches('\'').to_owned();
                } else if let Some(v) = l.strip_prefix("description:") {
                    desc = v.trim().trim_matches('"').trim_matches('\'').to_owned();
                }
            }
        }
    }
    (name, desc)
}

fn parse_allow_implicit_invocation(skill_dir: &Path) -> bool {
    let p = skill_dir.join("agents").join("openai.yaml");
    let Ok(raw) = fs::read_to_string(p) else {
        return true;
    };
    for line in raw.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("allow_implicit_invocation:") {
            let val = v.trim().trim_matches('"').trim_matches('\'').to_lowercase();
            if val == "false" {
                return false;
            }
            if val == "true" {
                return true;
            }
        }
    }
    true
}

pub fn discover_skills(roots: &[PathBuf]) -> Vec<SkillEntry> {
    let mut list = vec![SkillEntry {
        name: "glossary-maintain".into(),
        description: "术语维护对话模板：从选区或对话提取候选科研术语，勾选确认后写入术语库".into(),
        skill_md_path: PathBuf::new(),
        allow_implicit: true,
        built_in: true,
    }];
    let mut seen: HashSet<String> = HashSet::new();
    seen.insert("glossary-maintain".into());

    for root in roots {
        let Ok(rd) = fs::read_dir(root) else {
            continue;
        };
        for ent in rd.flatten() {
            let dir = ent.path();
            if !dir.is_dir() {
                continue;
            }
            let md = dir.join("SKILL.md");
            if !md.is_file() {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&md) else {
                continue;
            };
            let (fm_name, fm_desc) = parse_skill_frontmatter(&raw);
            let name = if fm_name.is_empty() {
                dir.file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("skill")
                    .to_owned()
            } else {
                fm_name
            };
            if seen.insert(name.to_lowercase()) {
                list.push(SkillEntry {
                    name,
                    description: if fm_desc.is_empty() {
                        "自定义科研工作流技能".into()
                    } else {
                        fm_desc
                    },
                    skill_md_path: md,
                    allow_implicit: parse_allow_implicit_invocation(&dir),
                    built_in: false,
                });
            }
        }
    }
    list
}

pub fn resolve_skills_for_prompt<'a>(
    prompt: &str,
    skills: &'a [SkillEntry],
    disabled: &[String],
) -> Vec<&'a SkillEntry> {
    let lower = prompt.to_lowercase();
    let mut matched = Vec::new();
    for sk in skills {
        let sk_l = sk.name.to_lowercase();
        if disabled.iter().any(|d| d.eq_ignore_ascii_case(&sk.name)) {
            continue;
        }
        let explicit = lower.contains(&format!("@{sk_l}"));
        if explicit {
            matched.push(sk);
            continue;
        }
        if sk.allow_implicit {
            let implicit_hit = (sk.name == "glossary-maintain"
                && (prompt.contains("术语") || lower.contains("glossary")))
                || (!sk.built_in
                    && sk
                        .description
                        .split(|c: char| c.is_whitespace() || matches!(c, '，' | '。' | ',' | ';'))
                        .filter(|w| w.chars().count() >= 3)
                        .any(|kw| lower.contains(&kw.to_lowercase())));
            if implicit_hit {
                matched.push(sk);
            }
        }
    }
    matched
}

pub fn load_skill_body_on_demand(skill: &SkillEntry) -> String {
    if skill.built_in {
        return "术语维护规则：提取候选英文术语与中文译名，输出待确认清单，必须经用户勾选确认后再写入术语库。".into();
    }
    fs::read_to_string(&skill.skill_md_path).unwrap_or_default()
}

pub fn estimate_tokens(text: &str) -> usize {
    (text.chars().count() + 2) / 3
}

pub fn estimate_session_tokens(session: &ChatSession, chips: &[ContextChip], draft: &str) -> usize {
    let mut total = estimate_tokens(&session.summary) + estimate_tokens(draft);
    for c in chips {
        total += estimate_tokens(&c.payload);
    }
    for m in &session.messages {
        if !m.compressed || m.pinned {
            total += estimate_tokens(&m.content);
        }
    }
    total
}

pub fn context_budget_status(used: usize, budget: usize) -> (f32, bool, bool) {
    let b = budget.max(1000) as f32;
    let ratio = used as f32 / b;
    (ratio, ratio >= 0.70, ratio >= 0.85)
}

pub fn compress_session_context(
    session: &mut ChatSession,
    keep_recent: usize,
    extra_rules: &str,
) -> bool {
    let total = session.messages.len();
    if total <= keep_recent {
        return false;
    }
    let cutoff = total - keep_recent;
    let mut notes = Vec::new();
    let mut refs: Vec<usize> = Vec::new();
    let mut compressed_any = false;

    for m in &mut session.messages[..cutoff] {
        if m.pinned || m.compressed {
            continue;
        }
        m.compressed = true;
        compressed_any = true;
        for p in &m.page_refs {
            if !refs.contains(p) {
                refs.push(*p);
            }
        }
        let role = if m.role == "user" { "问" } else { "答" };
        let snippet: String = m.content.trim().chars().take(120).collect();
        notes.push(format!("- [{role}] {snippet}"));
    }
    if !compressed_any {
        return false;
    }

    let mut summary = session.summary.trim().to_owned();
    if !summary.is_empty() {
        summary.push('\n');
    }
    summary.push_str(&format!("【压缩摘要 · 范围:{}】\n", session.scope.label()));
    if !extra_rules.trim().is_empty() {
        summary.push_str(&format!("规则：{}\n", extra_rules.trim()));
    }
    if !refs.is_empty() {
        let ref_s = refs
            .iter()
            .map(|p| format!("第{p}页"))
            .collect::<Vec<_>>()
            .join("、");
        summary.push_str(&format!("已引用页码：{ref_s}\n"));
    }
    summary.push_str(&notes.join("\n"));
    session.summary = summary;
    session.updated_at = now_unix();
    true
}

pub fn apply_ai_note_write_with_snapshot(
    paper_dir: &Path,
    note_path: &Path,
    addition_md: &str,
) -> Result<NoteUndoSnapshot, String> {
    let before = fs::read_to_string(note_path).unwrap_or_default();
    let hist_dir = paper_dir.join(".papershelf-history");
    fs::create_dir_all(&hist_dir).map_err(|e| format!("创建快照目录失败：{e}"))?;
    let snap_path = hist_dir.join(format!("ai-pre-{}.md", now_unix()));
    markdown::write_atomic_file(&snap_path, before.as_bytes())?;

    let mut after = before.clone();
    if !after.is_empty() && !after.ends_with('\n') {
        after.push('\n');
    }
    if !after.is_empty() {
        after.push('\n');
    }
    after.push_str(addition_md.trim());
    after.push('\n');
    markdown::write_atomic_file(note_path, after.as_bytes())?;

    Ok(NoteUndoSnapshot {
        note_path: note_path.to_path_buf(),
        snapshot_path: Some(snap_path),
        before_text: before,
        after_text: after,
        undone: false,
    })
}

pub fn undo_ai_note_write(snap: &mut NoteUndoSnapshot) -> Result<(), String> {
    if snap.undone {
        return Ok(());
    }
    markdown::write_atomic_file(&snap.note_path, snap.before_text.as_bytes())?;
    snap.undone = true;
    Ok(())
}

pub fn extract_glossary_proposals(text: &str) -> Vec<GlossaryProposal> {
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim().trim_start_matches(['-', '*', '•', ' ']);
        let parts: Option<(&str, &str)> = l
            .split_once("->")
            .or_else(|| l.split_once('：'))
            .or_else(|| l.split_once(':'))
            .or_else(|| l.split_once('='));
        if let Some((a, b)) = parts {
            let term = a.trim().trim_matches('`').trim_matches('*').to_owned();
            let zh = b.trim().trim_matches('`').trim_matches('*').to_owned();
            if !term.is_empty()
                && !zh.is_empty()
                && term.chars().any(|c| c.is_ascii_alphabetic())
                && term.len() <= 48
                && zh.len() <= 64
                && !out
                    .iter()
                    .any(|x: &GlossaryProposal| x.term.eq_ignore_ascii_case(&term))
            {
                out.push(GlossaryProposal {
                    term,
                    zh,
                    domain: "科研术语".into(),
                    selected: true,
                });
            }
        }
        if out.len() >= 8 {
            break;
        }
    }
    out
}

fn resolve_provider_api_key(provider: &AiProviderEntry, auth_path: &Path) -> Result<String, String> {
    if !provider.api_key.trim().is_empty() {
        return Ok(provider.api_key.trim().to_owned());
    }
    if !provider.api_key_ref.trim().is_empty() {
        let k = read_auth_key_from(auth_path, &provider.api_key_ref);
        if !k.is_empty() {
            return Ok(k);
        }
        if provider.kind == AiProviderKind::OpenaiCompatible {
            return Err(format!(
                "未配置 {} 的 API Key，请在 {} 写入 \"{}\"",
                provider.name,
                auth_path.display(),
                provider.api_key_ref
            ));
        }
    }
    if provider.kind == AiProviderKind::OpenaiCompatible {
        let k = read_auth_key_from(auth_path, "openai_api_key");
        if !k.is_empty() {
            return Ok(k);
        }
        return Err(format!(
            "未配置 {} 的 API Key，请在 ai-models.json 设置 api_key_ref 并在 {} 写入密钥",
            provider.name,
            auth_path.display()
        ));
    }
    Ok("local".into())
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum CodexLaunch {
    Executable(PathBuf),
    NodeScript { node: PathBuf, script: PathBuf },
    CmdShim(PathBuf),
}

fn find_in_dirs(dirs: &[PathBuf], names: &[&str]) -> Option<PathBuf> {
    for d in dirs {
        for n in names {
            let p = d.join(n);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn collect_codex_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut push_unique = |p: PathBuf| {
        let ps = p.to_string_lossy();
        if !ps.is_empty() && !dirs.iter().any(|x: &PathBuf| x.to_string_lossy().eq_ignore_ascii_case(&ps)) {
            dirs.push(p);
        }
    };
    if let Some(path_var) = std::env::var_os("PATH") {
        for p in std::env::split_paths(&path_var) {
            push_unique(p);
        }
    }
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            push_unique(PathBuf::from(&appdata).join("npm"));
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            push_unique(PathBuf::from(&local).join("npm"));
            push_unique(PathBuf::from(&local).join("pnpm"));
            push_unique(PathBuf::from(&local).join("Microsoft").join("WinGet").join("Links"));
            push_unique(PathBuf::from(&local).join("Programs").join("nodejs"));
        }
        if let Ok(home) = std::env::var("USERPROFILE") {
            push_unique(PathBuf::from(&home).join(".npm-global"));
            push_unique(PathBuf::from(&home).join(".cargo").join("bin"));
            push_unique(PathBuf::from(&home).join("scoop").join("shims"));
            push_unique(PathBuf::from(&home).join(".local").join("bin"));
        }
        push_unique(PathBuf::from(r"C:\Program Files\nodejs"));
    }
    dirs
}

#[cfg(windows)]
fn find_ide_bundled_codex() -> Option<PathBuf> {
    let home = std::env::var("USERPROFILE").ok()?;
    let bases = [
        PathBuf::from(&home).join(".vscode").join("extensions"),
        PathBuf::from(&home).join(".antigravity").join("extensions"),
        PathBuf::from(&home).join(".cursor").join("extensions"),
    ];
    let mut hits = Vec::new();
    for base in bases {
        let Ok(rd) = fs::read_dir(&base) else {
            continue;
        };
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if !(name.starts_with("openai.chatgpt-") || name.starts_with("openai.codex-")) {
                continue;
            }
            for rel in [
                "bin\\windows-x86_64\\codex.exe",
                "bin\\win32-x64\\codex.exe",
                "bin\\codex.exe",
            ] {
                let cand = entry.path().join(rel);
                if cand.is_file() {
                    hits.push(cand);
                }
            }
        }
    }
    hits.sort();
    hits.pop()
}

#[cfg(not(windows))]
fn find_ide_bundled_codex() -> Option<PathBuf> {
    None
}

fn resolve_codex_launch(explicit: &str, dirs: &[PathBuf]) -> Option<CodexLaunch> {
    let trimmed = explicit.trim();
    if !trimmed.is_empty() && !trimmed.contains("://") {
        let p = PathBuf::from(trimmed);
        if p.is_file() {
            let ext = p
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            return Some(if ext == "cmd" || ext == "bat" {
                CodexLaunch::CmdShim(p)
            } else {
                CodexLaunch::Executable(p)
            });
        }
    }
    #[cfg(windows)]
    {
        if let Some(exe) = find_in_dirs(dirs, &["codex.exe"]) {
            return Some(CodexLaunch::Executable(exe));
        }
        if let Some(cmd_shim) = find_in_dirs(dirs, &["codex.cmd", "codex.bat"]) {
            if let Some(parent) = cmd_shim.parent() {
                let js = parent
                    .join("node_modules")
                    .join("@openai")
                    .join("codex")
                    .join("bin")
                    .join("codex.js");
                if js.is_file() {
                    let local_node = parent.join("node.exe");
                    let node = if local_node.is_file() {
                        Some(local_node)
                    } else {
                        find_in_dirs(dirs, &["node.exe"])
                    };
                    if let Some(node) = node {
                        return Some(CodexLaunch::NodeScript { node, script: js });
                    }
                }
            }
            return Some(CodexLaunch::CmdShim(cmd_shim));
        }
        if let Some(exe) = find_ide_bundled_codex() {
            return Some(CodexLaunch::Executable(exe));
        }
        None
    }
    #[cfg(not(windows))]
    {
        find_in_dirs(dirs, &["codex"]).map(CodexLaunch::Executable)
    }
}

fn compact_status_text(s: &str, max_chars: usize) -> String {
    let single = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    for (i, ch) in single.chars().enumerate() {
        if i >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

fn extract_codex_error(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let mut err_lines: Vec<&str> = Vec::new();
    for l in &lines {
        let low = l.to_ascii_lowercase();
        let hit = low.starts_with("error")
            || low.contains("error:")
            || low.contains("invalid")
            || low.contains("not found")
            || low.contains("unsupported")
            || low.contains("unauthorized")
            || low.contains("rate limit")
            || low.contains("400")
            || low.contains("401")
            || low.contains("403")
            || low.contains("404")
            || low.contains("429");
        if hit && !err_lines.contains(l) {
            err_lines.push(*l);
        }
    }
    let chosen = if !err_lines.is_empty() {
        let start = err_lines.len().saturating_sub(3);
        err_lines[start..].join(" | ")
    } else if !lines.is_empty() {
        let start = lines.len().saturating_sub(4);
        lines[start..].join(" | ")
    } else {
        "未知错误（stderr 为空）".to_owned()
    };
    compact_status_text(&chosen, 320)
}

pub(crate) fn has_codex_cli() -> bool {
    let dirs = collect_codex_search_dirs();
    resolve_codex_launch("", &dirs).is_some()
}

pub(crate) fn run_codex_prompt(
    model: &str,
    prompt: &str,
    cancel: &AtomicBool,
) -> Result<String, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("已停止生成".into());
    }
    let dirs = collect_codex_search_dirs();
    let launch = resolve_codex_launch("", &dirs)
        .ok_or_else(|| "未检测到 Codex CLI，请先安装并登录 Codex".to_owned())?;
    let out_file = std::env::temp_dir().join(format!(
        "ps_codex_tr_{}_{}.txt",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let mut cmd = match &launch {
        CodexLaunch::Executable(exe) => Command::new(exe),
        CodexLaunch::NodeScript { node, script } => {
            let mut c = Command::new(node);
            c.arg(script);
            c
        }
        CodexLaunch::CmdShim(shim) => {
            let mut c = Command::new("cmd.exe");
            c.args(["/C"]);
            c.arg(shim);
            c
        }
    };
    cmd.args([
        "exec",
        "--skip-git-repo-check",
        "-s",
        "read-only",
        "-c",
        "approval_policy=never",
        "-c",
        "model_reasoning_effort=low",
    ]);
    cmd.arg("-o").arg(&out_file);
    let mdl = model.trim();
    if !mdl.is_empty() && mdl != "codex" {
        cmd.args(["-m", mdl]);
    }
    cmd.arg("-");
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("无法启动 Codex CLI：{e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(prompt.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("等待 Codex CLI 失败：{e}"))?;
    let file_reply = fs::read_to_string(&out_file).ok().unwrap_or_default();
    let _ = fs::remove_file(&out_file);
    if cancel.load(Ordering::Relaxed) {
        return Err("已停止生成".into());
    }
    if !out.status.success() {
        let raw_err = String::from_utf8_lossy(&out.stderr);
        let raw_out = String::from_utf8_lossy(&out.stdout);
        let detail = if !raw_err.trim().is_empty() {
            extract_codex_error(&raw_err)
        } else {
            extract_codex_error(&raw_out)
        };
        return Err(format!("Codex CLI 返回错误：{detail}"));
    }
    let reply = if !file_reply.trim().is_empty() {
        file_reply.trim().to_owned()
    } else {
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    if reply.is_empty() {
        return Err("Codex CLI 返回空内容".into());
    }
    Ok(reply)
}

fn call_ai_provider_sync(
    provider: &AiProviderEntry,
    fallback_base_url: &str,
    model: &str,
    reasoning: ReasoningEffort,
    system_prompt: &str,
    user_prompt: &str,
    cancel: &AtomicBool,
) -> Result<(String, Vec<ToolLogEntry>), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("已停止生成".into());
    }
    let mut logs = Vec::new();
    match provider.kind {
        AiProviderKind::CodexCli => {
            let mdl = model.trim();
            let explicit = if !provider.base_url.trim().is_empty() {
                provider.base_url.trim()
            } else {
                fallback_base_url.trim()
            };
            let search_dirs = collect_codex_search_dirs();
            let launch = resolve_codex_launch(explicit, &search_dirs).ok_or_else(|| {
                "未找到 Codex CLI（已检查 PATH、%APPDATA%\\npm 及 VS Code 扩展目录；可在 ai-models.json 的 codex-cli.base_url 填 codex.exe 或 codex.cmd 路径）".to_owned()
            })?;
            let launch_desc = match &launch {
                CodexLaunch::Executable(p) | CodexLaunch::CmdShim(p) => p.display().to_string(),
                CodexLaunch::NodeScript { script, .. } => script.display().to_string(),
            };
            logs.push(ToolLogEntry {
                name: provider.id.clone(),
                summary: format!(
                    "按需调用 {} · {}（{}）[{launch_desc}]",
                    provider.name,
                    if mdl.is_empty() { "默认模型" } else { mdl },
                    reasoning.label()
                ),
            });
            let combined = format!("{system_prompt}\n\n---\n用户请求：\n{user_prompt}");
            let out_file = std::env::temp_dir().join(format!(
                "ps_codex_out_{}_{}.txt",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0)
            ));
            let effort = match reasoning {
                ReasoningEffort::Low => "low",
                ReasoningEffort::Medium => "medium",
                ReasoningEffort::High => "high",
            };
            let mut cmd = match &launch {
                CodexLaunch::Executable(exe) => Command::new(exe),
                CodexLaunch::NodeScript { node, script } => {
                    let mut c = Command::new(node);
                    c.arg(script);
                    c
                }
                CodexLaunch::CmdShim(shim) => {
                    let mut c = Command::new("cmd.exe");
                    c.args(["/C"]);
                    c.arg(shim);
                    c
                }
            };
            cmd.args([
                "exec",
                "--skip-git-repo-check",
                "-s",
                "read-only",
                "-c",
                "approval_policy=never",
                "-c",
            ]);
            cmd.arg(format!("model_reasoning_effort={effort}"));
            cmd.arg("-o");
            cmd.arg(&out_file);
            if !mdl.is_empty() && mdl != "codex" {
                cmd.args(["-m", mdl]);
            }
            cmd.arg("-");
            cmd.stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            #[cfg(windows)]
            cmd.creation_flags(0x08000000);
            let mut child = cmd
                .spawn()
                .map_err(|e| format!("无法启动 Codex CLI（{launch_desc}）：{e}"))?;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(combined.as_bytes());
            }
            let out = child
                .wait_with_output()
                .map_err(|e| format!("等待 Codex CLI 输出失败：{e}"))?;
            let file_reply = fs::read_to_string(&out_file).ok().unwrap_or_default();
            let _ = fs::remove_file(&out_file);
            if cancel.load(Ordering::Relaxed) {
                return Err("已停止生成".into());
            }
            if !out.status.success() {
                let raw_err = String::from_utf8_lossy(&out.stderr);
                let raw_out = String::from_utf8_lossy(&out.stdout);
                let detail = if !raw_err.trim().is_empty() {
                    extract_codex_error(&raw_err)
                } else {
                    extract_codex_error(&raw_out)
                };
                return Err(format!("Codex CLI 返回错误：{detail}"));
            }
            let reply = if !file_reply.trim().is_empty() {
                file_reply.trim().to_owned()
            } else {
                String::from_utf8_lossy(&out.stdout).trim().to_owned()
            };
            if reply.is_empty() {
                return Err("Codex CLI 返回空内容".into());
            }
            Ok((reply, logs))
        }
        AiProviderKind::OpenaiCompatible | AiProviderKind::Ollama | AiProviderKind::LmStudio => {
            let configured_base = if !provider.base_url.trim().is_empty() {
                provider.base_url.trim().to_owned()
            } else if !fallback_base_url.trim().is_empty() {
                fallback_base_url.trim().to_owned()
            } else {
                match provider.kind {
                    AiProviderKind::Ollama => format!("{}://{}:{}/v1", "http", "127.0.0.1", 11434),
                    AiProviderKind::LmStudio => format!("{}://{}:{}/v1", "http", "127.0.0.1", 1234),
                    _ => String::new(),
                }
            };
            if configured_base.is_empty() {
                return Err(format!(
                    "请在 ai-models.json 中为 {} 填写 base_url",
                    provider.name
                ));
            }
            let b = configured_base.trim_end_matches('/');
            let raw_url = if b.ends_with("/chat/completions") {
                b.to_owned()
            } else {
                format!("{b}/chat/completions")
            };
            let mdl = if model.trim().is_empty() {
                provider
                    .models
                    .first()
                    .map(|m| m.id.as_str())
                    .unwrap_or("gpt-6.2-sol")
            } else {
                model.trim()
            };
            let key = resolve_provider_api_key(provider, &translate::auth_path())?;
            logs.push(ToolLogEntry {
                name: provider.name.clone(),
                summary: format!("原生 WinHTTP 请求 {mdl}（{}）", reasoning.label()),
            });
            let mut body = serde_json::json!({
                "model": mdl,
                "messages": [
                    {"role": "system", "content": system_prompt},
                    {"role": "user", "content": user_prompt}
                ]
            });
            if provider.kind == AiProviderKind::OpenaiCompatible {
                body["reasoning_effort"] = serde_json::Value::String(reasoning.api_value().into());
            }
            let resp = translate::http_post_json(&raw_url, &key, body.to_string().as_bytes())?;
            if cancel.load(Ordering::Relaxed) {
                return Err("已停止生成".into());
            }
            let v: serde_json::Value =
                serde_json::from_slice(&resp).map_err(|e| format!("解析响应 JSON 失败：{e}"))?;
            if let Some(err) = v["error"]["message"].as_str() {
                return Err(format!("接口返回错误：{err}"));
            }
            let reply = v["choices"][0]["message"]["content"]
                .as_str()
                .unwrap_or("")
                .trim()
                .to_owned();
            if reply.is_empty() {
                return Err("接口返回空回复".into());
            }
            Ok((reply, logs))
        }
    }
}

impl Shelf {
    pub(super) fn sync_ai_scope_for_active(&mut self) {
        let target_scope = if let Some(pid) = self.active {
            if let Some(p) = self.papers.get(pid) {
                ChatScope::Paper(p.uid.clone())
            } else {
                ChatScope::Library
            }
        } else {
            ChatScope::Library
        };
        if self.ai.scope != target_scope || self.ai.sessions.is_empty() {
            self.switch_ai_scope(target_scope);
        }
    }

    pub(super) fn switch_ai_scope(&mut self, scope: ChatScope) {
        let path = sessions_file(&scope);
        let mut sessions = load_sessions(&path);
        if sessions.is_empty() {
            let sid = format!("chat-{}", now_unix());
            sessions.push(ChatSession {
                id: sid.clone(),
                title: format!("新对话 ({})", scope.label()),
                scope: scope.clone(),
                summary: String::new(),
                messages: Vec::new(),
                updated_at: now_unix(),
            });
        }
        self.ai.scope = scope;
        self.ai.active_session_id = sessions[0].id.clone();
        self.ai.sessions = sessions;
        self.rebuild_default_ai_chips();
    }

    pub(super) fn new_ai_session(&mut self) {
        let sid = format!("chat-{}", now_unix());
        let sess = ChatSession {
            id: sid.clone(),
            title: format!("新对话 ({})", self.ai.scope.label()),
            scope: self.ai.scope.clone(),
            summary: String::new(),
            messages: Vec::new(),
            updated_at: now_unix(),
        };
        self.ai.sessions.insert(0, sess);
        self.ai.active_session_id = sid;
        self.ai.show_history = false;
        self.ai.status.clear();
        let _ = save_sessions(&sessions_file(&self.ai.scope), &self.ai.sessions);
    }

    pub(super) fn rebuild_default_ai_chips(&mut self) {
        self.ai.chips.clear();
        self.ai.include_full_text = false;
        if let Some(pid) = self.active {
            if let Some(p) = self.papers.get(pid) {
                let meta = format!(
                    "标题：{}\n专题：{}\n页数：{}\n摘要：{}",
                    p.title,
                    p.topics.join("、"),
                    p.pages,
                    short(&p.summary, 600)
                );
                self.ai.chips.push(ContextChip {
                    id: "meta".into(),
                    label: "元数据+摘要".into(),
                    kind: "meta".into(),
                    payload: meta,
                    removable: true,
                });
            }
        }
    }

    pub(super) fn attach_selection_chip(&mut self) {
        let Some((page, _, raw)) = self.selection_info() else {
            self.ai.status = "当前没有选中的 PDF 文本".into();
            return;
        };
        let cleaned = translate::clean_selection_text(&raw);
        if cleaned.is_empty() {
            return;
        }
        self.ai.chips.retain(|c| c.id != "selection");
        self.ai.chips.push(ContextChip {
            id: "selection".into(),
            label: format!("选区(第{}页)", page + 1),
            kind: "selection".into(),
            payload: format!("[第 {} 页选区]\n{}", page + 1, cleaned),
            removable: true,
        });
    }

    pub(super) fn attach_current_page_chip(&mut self) {
        let Some(pid) = self.active else {
            return;
        };
        let Some(v) = self.views.get(&pid) else {
            return;
        };
        let page = v.page;
        let path = v.path.clone();
        let text = self
            .tiles
            .iter()
            .find(|(k, _)| k.clip.is_none() && k.path == path && k.index == page)
            .map(|(_, t)| t.text_slice(0, 2000))
            .unwrap_or_default();
        if text.trim().is_empty() {
            self.ai.status = "当前页文本尚未加载完成".into();
            return;
        }
        self.ai.chips.retain(|c| c.id != "cur-page");
        self.ai.chips.push(ContextChip {
            id: "cur-page".into(),
            label: format!("第{}页片段", page + 1),
            kind: "page".into(),
            payload: format!("[第 {} 页正文]\n{}", page + 1, short(&text, 1800)),
            removable: true,
        });
    }

    pub(super) fn attach_note_chip(&mut self) {
        let Some(pid) = self.active else {
            return;
        };
        let Some(p) = self.papers.get(pid) else {
            return;
        };
        let note_path = p.folder.join(&p.note_file);
        let raw = fs::read_to_string(&note_path).unwrap_or_default();
        if raw.trim().is_empty() {
            self.ai.status = "当前论文笔记为空".into();
            return;
        }
        self.ai.chips.retain(|c| c.id != "note");
        self.ai.chips.push(ContextChip {
            id: "note".into(),
            label: "当前笔记".into(),
            kind: "note".into(),
            payload: format!("[当前笔记]\n{}", short(&raw, 2400)),
            removable: true,
        });
    }

    pub(super) fn toggle_full_text_chip(&mut self) {
        if self.ai.include_full_text {
            self.ai.include_full_text = false;
            self.ai.chips.retain(|c| c.id != "full-text");
            return;
        }
        let Some(pid) = self.active else {
            return;
        };
        let Some(p) = self.papers.get(pid) else {
            return;
        };
        self.ai.include_full_text = true;
        let summary_payload = format!(
            "[已手动启用全文上下文 · 论文：{}（{}页）]\n（将结合检索索引与当前加载页面片段回答）",
            p.title, p.pages
        );
        self.ai.chips.retain(|c| c.id != "full-text");
        self.ai.chips.push(ContextChip {
            id: "full-text".into(),
            label: "全文(手选)".into(),
            kind: "full".into(),
            payload: summary_payload,
            removable: true,
        });
    }

    pub(super) fn send_ai_prompt(
        &mut self,
        prompt_override: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.sync_ai_scope_for_active();
        let raw = match prompt_override {
            Some(s) => s,
            None => {
                let s = self.ai_input.read(cx).content.trim().to_owned();
                self.ai_input.update(cx, |inp, cx| {
                    inp.set_content("", cx);
                });
                s
            }
        };
        if raw.is_empty() {
            return;
        }
        if self.ai.running {
            self.ai.queue.push(raw);
            self.ai.status = format!("已加入队列（待发送 {} 条）", self.ai.queue.len());
            cx.notify();
            return;
        }

        if self.selection.is_some() && !self.ai.chips.iter().any(|c| c.id == "selection") {
            self.attach_selection_chip();
        }

        let budget = self.tools.prefs.ai_context_budget.max(4000);
        let mut auto_compressed_log: Option<ToolLogEntry> = None;
        if let Some(sess) = self.ai.active_session() {
            let used = estimate_session_tokens(sess, &self.ai.chips, &raw);
            let (ratio, _, auto85) = context_budget_status(used, budget);
            if auto85 {
                if let Some(sess_mut) = self.ai.active_session_mut() {
                    if compress_session_context(sess_mut, 4, "保留来源页码、参数与固定对话") {
                        auto_compressed_log = Some(ToolLogEntry {
                            name: "context-compress".into(),
                            summary: format!(
                                "上下文达 {:.0}%，已自动压缩较早轮次（原始历史完整保留）",
                                ratio * 100.0
                            ),
                        });
                    }
                }
            }
        }

        let session_id = self.ai.active_session_id.clone();
        self.ai.last_user_prompt = raw.clone();

        if let Some(sess) = self.ai.active_session_mut() {
            if sess.messages.is_empty() {
                sess.title = short(&raw, 24);
            }
            sess.messages.push(ChatMessage {
                id: format!("u-{}", now_unix()),
                role: "user".into(),
                content: raw.clone(),
                tool_logs: Vec::new(),
                page_refs: extract_page_refs(&raw),
                pinned: false,
                compressed: false,
                created_at: now_unix(),
                undo_snapshot: None,
                pending_action: None,
            });
            sess.updated_at = now_unix();
        }
        let _ = save_sessions(&sessions_file(&self.ai.scope), &self.ai.sessions);

        let matched_skills = resolve_skills_for_prompt(
            &raw,
            &self.ai.skills,
            &self.tools.prefs.disabled_skills,
        );
        let mut skill_prompts = String::new();
        let mut pre_logs = Vec::new();
        if let Some(l) = auto_compressed_log {
            pre_logs.push(l);
        }
        let mut is_glossary_skill = false;
        for sk in matched_skills {
            if sk.name == "glossary-maintain" {
                is_glossary_skill = true;
            }
            let body = load_skill_body_on_demand(sk);
            skill_prompts.push_str(&format!("\n[Skill: {}]\n{}\n", sk.name, short(&body, 1500)));
            pre_logs.push(ToolLogEntry {
                name: format!("skill:{}", sk.name),
                summary: format!("按需读取技能说明（隐式允许={}）", sk.allow_implicit),
            });
        }

        let mut ctx_blob = String::new();
        for ch in &self.ai.chips {
            ctx_blob.push_str(&format!("\n{}\n", ch.payload));
        }
        if let Some(sess) = self.ai.active_session() {
            if !sess.summary.is_empty() {
                ctx_blob.push_str(&format!("\n[历史压缩摘要]\n{}\n", sess.summary));
            }
            let recent: Vec<String> = sess
                .messages
                .iter()
                .filter(|m| !m.compressed || m.pinned)
                .rev()
                .take(6)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .map(|m| format!("{}: {}", m.role, short(&m.content, 500)))
                .collect();
            if !recent.is_empty() {
                ctx_blob.push_str(&format!("\n[近期对话]\n{}\n", recent.join("\n")));
            }
        }

        let perm = self.ai.permission;
        let wants_note_write = perm == AiPermission::NoteWrite
            && (raw.contains("写入笔记") || raw.contains("修改笔记") || raw.contains("追加到笔记"));
        let active_paper_paths = self.active.and_then(|pid| {
            self.papers
                .get(pid)
                .map(|p| (p.folder.clone(), p.folder.join(&p.note_file)))
        });

        let system_prompt = format!(
            "你是 PaperShelf 科研文献助手。回答需严谨、简洁，引用原文时请使用 `[第 N 页]` 标注页码。禁止自行删除文件或越权访问系统。当前权限：{}。{}{}",
            perm.label(),
            if is_glossary_skill {
                "若输出候选术语，请每行按 `英文术语: 中文译名` 格式列出。"
            } else {
                ""
            },
            skill_prompts
        );
        let full_user_prompt = if ctx_blob.trim().is_empty() {
            raw.clone()
        } else {
            format!("参考资料：{ctx_blob}\n\n问题：{raw}")
        };

        let (provider, model) = self.resolve_active_ai_target();
        let base_url = self.tools.prefs.ai_base_url.clone();
        let reasoning = self.tools.prefs.ai_reasoning;
        let tx = self.ai.tx.clone();
        self.ai.cancel.store(false, Ordering::Relaxed);
        let cancel = self.ai.cancel.clone();
        self.ai.running = true;
        self.ai.status = format!("正在调用 {} · {}…", provider.name, model);
        cx.notify();

        std::thread::spawn(move || {
            match call_ai_provider_sync(
                &provider,
                &base_url,
                &model,
                reasoning,
                &system_prompt,
                &full_user_prompt,
                &cancel,
            ) {
                Ok((reply, mut logs)) => {
                    pre_logs.append(&mut logs);
                    let mut pending_action = None;
                    if is_glossary_skill {
                        let items = extract_glossary_proposals(&reply);
                        if !items.is_empty() {
                            pending_action = Some(PendingAiAction::GlossaryBatch {
                                items,
                                applied: false,
                            });
                        }
                    }
                    let mut undo_snapshot = None;
                    if wants_note_write {
                        if let Some((paper_dir, note_path)) = active_paper_paths {
                            match apply_ai_note_write_with_snapshot(&paper_dir, &note_path, &reply)
                            {
                                Ok(snap) => {
                                    pre_logs.push(ToolLogEntry {
                                        name: "note-write".into(),
                                        summary: "已先留快照并写入笔记（支持一键撤销）".into(),
                                    });
                                    undo_snapshot = Some(snap);
                                }
                                Err(e) => {
                                    pre_logs.push(ToolLogEntry {
                                        name: "note-write-err".into(),
                                        summary: e,
                                    });
                                }
                            }
                        }
                    }
                    let _ = tx.send_blocking(AiMsg::ReplyDone {
                        session_id,
                        content: reply,
                        tool_logs: pre_logs,
                        pending_action,
                        undo_snapshot,
                    });
                }
                Err(error) => {
                    let _ = tx.send_blocking(AiMsg::ReplyErr { session_id, error });
                }
            }
        });
    }

    pub(super) fn handle_ai_msg(&mut self, msg: AiMsg, cx: &mut Context<Self>) {
        self.ai.running = false;
        match msg {
            AiMsg::ReplyDone {
                session_id,
                content,
                tool_logs,
                pending_action,
                undo_snapshot,
            } => {
                let refs = extract_page_refs(&content);
                if let Some(sess) = self.ai.sessions.iter_mut().find(|s| s.id == session_id) {
                    sess.messages.push(ChatMessage {
                        id: format!("a-{}", now_unix()),
                        role: "assistant".into(),
                        content,
                        tool_logs,
                        page_refs: refs,
                        pinned: false,
                        compressed: false,
                        created_at: now_unix(),
                        undo_snapshot: undo_snapshot.clone(),
                        pending_action,
                    });
                    sess.updated_at = now_unix();
                }
                if undo_snapshot.is_some() {
                    if let Some(pid) = self.active {
                        self.reload_note_editor_for_paper(pid);
                    }
                }
                self.ai.status.clear();
                let _ = save_sessions(&sessions_file(&self.ai.scope), &self.ai.sessions);
            }
            AiMsg::ReplyErr { session_id, error } => {
                self.ai.status = compact_status_text(&error, 110);
                if let Some(sess) = self.ai.sessions.iter_mut().find(|s| s.id == session_id) {
                    sess.messages.push(ChatMessage {
                        id: format!("e-{}", now_unix()),
                        role: "assistant".into(),
                        content: format!("请求未完成：{error}"),
                        tool_logs: Vec::new(),
                        page_refs: Vec::new(),
                        pinned: false,
                        compressed: false,
                        created_at: now_unix(),
                        undo_snapshot: None,
                        pending_action: None,
                    });
                }
            }
        }
        if !self.ai.queue.is_empty() && !self.ai.cancel.load(Ordering::Relaxed) {
            let next = self.ai.queue.remove(0);
            self.send_ai_prompt(Some(next), cx);
        }
    }

    pub(super) fn reload_note_editor_for_paper(&mut self, pid: usize) {
        if self.note_editor.as_ref().is_some_and(|ed| ed.paper_id == pid) {
            self.note_editor = None;
        }
    }

    pub(super) fn reload_ai_models_config(&mut self) -> Result<String, String> {
        let (cfg, err) = load_or_create_models_config(&models_config_path());
        let n_prov = cfg.providers.len();
        let n_mdl: usize = cfg.providers.iter().map(|p| p.models.len()).sum();
        self.ai.models_config = cfg;
        self.ai.models_config_err = err.clone();
        if let Some(e) = err {
            Err(e)
        } else {
            Ok(format!("已重载 ai-models.json（{n_prov} 个接口，{n_mdl} 个模型）"))
        }
    }

    pub(super) fn resolve_active_ai_target(&self) -> (AiProviderEntry, String) {
        let providers = &self.ai.models_config.providers;
        let target_pid = if !self.tools.prefs.ai_provider_id.trim().is_empty() {
            self.tools.prefs.ai_provider_id.trim()
        } else {
            self.tools.prefs.ai_provider.legacy_id()
        };
        let prov = providers
            .iter()
            .find(|p| p.id == target_pid)
            .or_else(|| providers.first())
            .cloned()
            .unwrap_or_else(|| AiModelsConfig::default().providers.remove(0));
        let mdl = if self.tools.prefs.ai_model.trim().is_empty() {
            prov.models
                .first()
                .map(|m| m.id.clone())
                .unwrap_or_else(|| "gpt-6.2-sol".into())
        } else {
            self.tools.prefs.ai_model.trim().to_owned()
        };
        (prov, mdl)
    }

    pub(super) fn ai_sidebar_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.sync_ai_scope_for_active();
        let active_sess = self.ai.active_session().cloned();
        let budget = self.tools.prefs.ai_context_budget.max(4000);
        let draft = self.ai_input.read(cx).content.to_string();
        let (ratio, warn70, _) = active_sess.as_ref().map_or((0.0, false, false), |s| {
            context_budget_status(estimate_session_tokens(s, &self.ai.chips, &draft), budget)
        });

        let mut root = col()
            .flex_1()
            .w_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .gap_2()
            .p_2()
            .rounded_lg()
            .bg(theme::color(0xf1f4f9));

        let cur_scope_label = self.ai.scope.label();
        let hist_open = self.ai.show_history;
        let skills_open = self.ai.show_skills;
        let open_menu = self.ai.open_menu;
        let scope_open = open_menu == Some(AiMenu::Scope);

        let top_bar = row()
            .flex_shrink_0()
            .px_2()
            .py_1()
            .gap_1()
            .flex_wrap()
            .items_center()
            .rounded_lg()
            .bg(theme::surface())
            .border_1()
            .border_color(theme::color(LINE))
            .child(button(cx, "ai-hist", "历史", hist_open, |s, _| {
                s.ai.show_history = !s.ai.show_history;
                s.ai.show_skills = false;
                s.ai.open_menu = None;
            }))
            .child(button(cx, "ai-new", "+ 新建", false, |s, _| {
                s.ai.open_menu = None;
                s.new_ai_session();
            }))
            .child(
                row()
                    .id("ai-scope-trigger")
                    .px_2()
                    .py(px(3.))
                    .gap_1()
                    .items_center()
                    .rounded_md()
                    .cursor_pointer()
                    .border_1()
                    .border_color(if scope_open {
                        theme::color(0x98baf2)
                    } else {
                        theme::color(0xdce9ff)
                    })
                    .bg(theme::color(SOFT))
                    .text_color(theme::color(ACC))
                    .text_size(theme::font(-1.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(cur_scope_label)
                    .child(if scope_open { "▴" } else { "▾" })
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.ai.open_menu = if s.ai.open_menu == Some(AiMenu::Scope) {
                            None
                        } else {
                            Some(AiMenu::Scope)
                        };
                        s.ai.show_history = false;
                        s.ai.show_skills = false;
                        cx.notify();
                    })),
            )
            .child(button(
                cx,
                "ai-skills",
                format!("Skill({})", self.ai.skills.len()),
                skills_open,
                |s, _| {
                    s.ai.show_skills = !s.ai.show_skills;
                    s.ai.show_history = false;
                    s.ai.open_menu = None;
                    if s.ai.show_skills {
                        s.ai.skills = discover_skills(&skill_roots());
                    }
                },
            ))
            .child(button(cx, "ai-export", "导出", false, |s, cx| {
                s.ai.open_menu = None;
                if let Some(sess) = s.ai.active_session() {
                    let md = export_session_markdown(sess);
                    cx.write_to_clipboard(ClipboardItem::new_string(md));
                    s.ai.status = "已复制本次对话 Markdown 到剪贴板".into();
                }
            }));
        root = root.child(top_bar);

        if scope_open {
            let mut scope_menu = col()
                .flex_shrink_0()
                .p_1()
                .gap_1()
                .rounded_lg()
                .bg(theme::surface())
                .border_1()
                .border_color(theme::color(0x98baf2))
                .shadow_sm()
                .child(
                    div()
                        .px_2()
                        .py(px(2.))
                        .text_size(theme::font(-2.))
                        .text_color(theme::color(SUB))
                        .child("选择对话范围"),
                );
            if let Some(pid) = self.active {
                if let Some(p) = self.papers.get(pid) {
                    let uid = p.uid.clone();
                    let is_cur = matches!(&self.ai.scope, ChatScope::Paper(_));
                    let title_hint = short(&p.title, 26);
                    scope_menu = scope_menu.child(
                        row()
                            .id("ai-sc-paper")
                            .px_2()
                            .py_1()
                            .gap_2()
                            .items_center()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(if is_cur {
                                theme::color(SOFT)
                            } else {
                                theme::surface()
                            })
                            .hover(|s| s.bg(theme::color(0xf1f6ff)))
                            .child(
                                col()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(theme::font(-1.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(if is_cur {
                                                theme::color(ACC)
                                            } else {
                                                theme::color(INK)
                                            })
                                            .child("单篇"),
                                    )
                                    .child(muted(title_hint)),
                            )
                            .when(is_cur, |d| {
                                d.child(
                                    div()
                                        .text_color(theme::color(ACC))
                                        .font_weight(FontWeight::BOLD)
                                        .child("✓"),
                                )
                            })
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.ai.open_menu = None;
                                s.switch_ai_scope(ChatScope::Paper(uid.clone()));
                                cx.notify();
                            })),
                    );
                    if let Some(topic) = p.topics.first().cloned() {
                        let t_cur = matches!(&self.ai.scope, ChatScope::Topic(t) if t == &topic);
                        let t_lbl = format!("专题 · {topic}");
                        scope_menu = scope_menu.child(
                            row()
                                .id("ai-sc-topic")
                                .px_2()
                                .py_1()
                                .gap_2()
                                .items_center()
                                .rounded_md()
                                .cursor_pointer()
                                .bg(if t_cur {
                                    theme::color(SOFT)
                                } else {
                                    theme::surface()
                                })
                                .hover(|s| s.bg(theme::color(0xf1f6ff)))
                                .child(
                                    col()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(theme::font(-1.))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(if t_cur {
                                                    theme::color(ACC)
                                                } else {
                                                    theme::color(INK)
                                                })
                                                .child(t_lbl),
                                        )
                                        .child(muted("围绕当前专题内的论文讨论")),
                                )
                                .when(t_cur, |d| {
                                    d.child(
                                        div()
                                            .text_color(theme::color(ACC))
                                            .font_weight(FontWeight::BOLD)
                                            .child("✓"),
                                    )
                                })
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.ai.open_menu = None;
                                    s.switch_ai_scope(ChatScope::Topic(topic.clone()));
                                    cx.notify();
                                })),
                        );
                    }
                }
            }
            let lib_cur = matches!(&self.ai.scope, ChatScope::Library);
            scope_menu = scope_menu.child(
                row()
                    .id("ai-sc-lib")
                    .px_2()
                    .py_1()
                    .gap_2()
                    .items_center()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(if lib_cur {
                        theme::color(SOFT)
                    } else {
                        theme::surface()
                    })
                    .hover(|s| s.bg(theme::color(0xf1f6ff)))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(theme::font(-1.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if lib_cur {
                                        theme::color(ACC)
                                    } else {
                                        theme::color(INK)
                                    })
                                    .child("全库"),
                            )
                            .child(muted("跨整个本地文献库综合检索与问答")),
                    )
                    .when(lib_cur, |d| {
                        d.child(
                            div()
                                .text_color(theme::color(ACC))
                                .font_weight(FontWeight::BOLD)
                                .child("✓"),
                        )
                    })
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.ai.open_menu = None;
                        s.switch_ai_scope(ChatScope::Library);
                        cx.notify();
                    })),
            );
            root = root.child(scope_menu);
        }

        if self.ai.show_history {
            let mut list = col()
                .id("ai-hist-list")
                .flex_shrink_0()
                .max_h(px(150.))
                .overflow_y_scroll()
                .p_2()
                .gap_1()
                .rounded_md()
                .border_1()
                .border_color(theme::color(LINE))
                .bg(theme::color(BG));
            for (i, sess) in self.ai.sessions.iter().enumerate() {
                let sid = sess.id.clone();
                let is_cur = sid == self.ai.active_session_id;
                list = list.child(
                    row()
                        .id(("ai-h-item", i))
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(if is_cur {
                            theme::color(SOFT)
                        } else {
                            theme::surface()
                        })
                        .child(
                            div()
                                .text_size(theme::font(-1.))
                                .truncate()
                                .flex_1()
                                .child(format!("{} ({})", sess.title, sess.messages.len())),
                        )
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.ai.active_session_id = sid.clone();
                            s.ai.show_history = false;
                            cx.notify();
                        })),
                );
            }
            root = root.child(list);
        }

        if self.ai.show_skills {
            let mut box_el = col()
                .id("ai-skills-list")
                .flex_shrink_0()
                .max_h(px(180.))
                .overflow_y_scroll()
                .p_2()
                .gap_1()
                .rounded_md()
                .border_1()
                .border_color(theme::color(LINE))
                .bg(theme::color(BG))
                .child(muted("按名称与描述索引，触发时按需读取 SKILL.md"));
            for (i, sk) in self.ai.skills.iter().enumerate() {
                let name = sk.name.clone();
                let name_dis = sk.name.clone();
                let name_ins = sk.name.clone();
                let disabled = self
                    .tools
                    .prefs
                    .disabled_skills
                    .iter()
                    .any(|d| d.eq_ignore_ascii_case(&name));
                let policy_tag = if disabled {
                    "已禁用"
                } else if sk.allow_implicit {
                    "自动+手动@"
                } else {
                    "仅手动@"
                };
                box_el = box_el.child(
                    col()
                        .id(("ai-sk", i))
                        .p_1()
                        .gap_1()
                        .rounded_sm()
                        .bg(theme::surface())
                        .border_1()
                        .border_color(theme::color(LINE))
                        .child(
                            row()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(theme::font(-1.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(format!("@{name}")),
                                )
                                .child(muted(policy_tag))
                                .child(div().flex_1())
                                .child(button(
                                    cx,
                                    ("ai-sk-use", i),
                                    "插入@",
                                    false,
                                    move |s, cx| {
                                        s.ai_input.update(cx, |inp, cx| {
                                            let cur = inp.content.to_string();
                                            let next = if cur.is_empty() {
                                                format!("@{name_ins} ")
                                            } else {
                                                format!("{cur} @{name_ins} ")
                                            };
                                            inp.set_content(&next, cx);
                                        });
                                        s.ai.show_skills = false;
                                    },
                                ))
                                .child(button(
                                    cx,
                                    ("ai-sk-tog", i),
                                    if disabled { "启用" } else { "禁用" },
                                    disabled,
                                    move |s, _| {
                                        if let Some(pos) = s
                                            .tools
                                            .prefs
                                            .disabled_skills
                                            .iter()
                                            .position(|d| d.eq_ignore_ascii_case(&name_dis))
                                        {
                                            s.tools.prefs.disabled_skills.remove(pos);
                                        } else {
                                            s.tools.prefs.disabled_skills.push(name_dis.clone());
                                        }
                                    },
                                )),
                        )
                        .child(muted(short(&sk.description, 80))),
                );
            }
            root = root.child(box_el);
        }

        if warn70 {
            root = root.child(
                row()
                    .flex_shrink_0()
                    .px_2()
                    .py_1()
                    .gap_2()
                    .rounded_md()
                    .bg(rgb(0xfff7e6))
                    .border_1()
                    .border_color(rgb(0xf0c975))
                    .child(
                        div()
                            .flex_1()
                            .text_size(theme::font(-2.))
                            .text_color(rgb(0x7a5200))
                            .child(format!(
                                "上下文约 {:.0}%（85% 自动压缩，压缩将产生 1 次额外调用）",
                                ratio * 100.0
                            )),
                    )
                    .child(button(cx, "ai-compress-now", "立即压缩", false, |s, _| {
                        if let Some(sess) = s.ai.active_session_mut() {
                            if compress_session_context(sess, 4, "保留来源页码、参数与固定对话") {
                                s.ai.status = "已完成上下文压缩，原历史完整保留".into();
                                let _ =
                                    save_sessions(&sessions_file(&s.ai.scope), &s.ai.sessions);
                            }
                        }
                    })),
            );
        }

        let mut stream = col()
            .id("ai-chat-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_2()
            .pr_1();

        if let Some(sess) = &active_sess {
            if !sess.summary.trim().is_empty() {
                let show_edit = self.ai.show_summary_edit;
                stream = stream.child(
                    col()
                        .p_2()
                        .gap_1()
                        .rounded_md()
                        .border_1()
                        .border_color(theme::color(LINE))
                        .bg(theme::color(SOFT))
                        .child(
                            row()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(theme::font(-1.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme::color(ACC))
                                        .child("上下文压缩摘要（原历史未改动）"),
                                )
                                .child(button(
                                    cx,
                                    "ai-sum-toggle",
                                    if show_edit { "收起" } else { "查看" },
                                    false,
                                    |s, _| s.ai.show_summary_edit = !s.ai.show_summary_edit,
                                )),
                        )
                        .when(show_edit, |d| {
                            d.child(div().text_size(theme::font(-1.)).child(sess.summary.clone()))
                                .child(button(cx, "ai-sum-clear", "清空摘要", false, |s, _| {
                                    if let Some(se) = s.ai.active_session_mut() {
                                        se.summary.clear();
                                        for m in &mut se.messages {
                                            m.compressed = false;
                                        }
                                        let _ = save_sessions(
                                            &sessions_file(&s.ai.scope),
                                            &s.ai.sessions,
                                        );
                                    }
                                }))
                        }),
                );
            }

            if sess.messages.is_empty() {
                let starters = [
                    ("总结核心方法", "请结合元数据与摘要，总结这篇论文的核心方法、实验设计与主要创新点。"),
                    ("梳理当前页要点", "请帮我梳理当前页的关键结论与值得关注的实验细节，并标注页码。"),
                    ("提取候选术语", "@glossary-maintain 请从当前论文片段中提取常见科研术语与中文译名，供我勾选确认。"),
                ];
                let mut starter_col = col().gap_1().pt_1();
                for (si, (title, prompt_txt)) in starters.iter().enumerate() {
                    let p_send = (*prompt_txt).to_owned();
                    starter_col = starter_col.child(
                        row()
                            .id(("ai-starter", si))
                            .px_2()
                            .py(px(6.))
                            .gap_2()
                            .items_center()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(theme::color(0xf1f6ff))
                            .border_1()
                            .border_color(theme::color(0xdce9ff))
                            .hover(|s| s.border_color(theme::color(0x98baf2)).bg(theme::color(SOFT)))
                            .child(
                                div()
                                    .text_size(theme::font(-1.))
                                    .text_color(theme::color(ACC))
                                    .child("✦"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(theme::font(-1.))
                                    .text_color(theme::color(INK))
                                    .child(*title),
                            )
                            .child(
                                div()
                                    .text_size(theme::font(-2.))
                                    .text_color(theme::color(SUB))
                                    .child("↗"),
                            )
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.ai.open_menu = None;
                                s.ai_input.update(cx, |inp, cx| {
                                    inp.set_content(&p_send, cx);
                                });
                                cx.notify();
                            })),
                    );
                }
                stream = stream.child(
                    col()
                        .rounded_lg()
                        .bg(theme::surface())
                        .border_1()
                        .border_color(theme::color(0xdce9ff))
                        .shadow_xs()
                        .overflow_hidden()
                        .child(
                            row()
                                .px_3()
                                .py_2()
                                .gap_2()
                                .items_center()
                                .bg(theme::color(0xf1f6ff))
                                .border_b_1()
                                .border_color(theme::color(0xdce9ff))
                                .child(
                                    div()
                                        .px_2()
                                        .py(px(2.))
                                        .rounded_md()
                                        .bg(theme::color(ACC))
                                        .text_color(rgb(0xffffff))
                                        .text_size(theme::font(-2.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child("✦ AI"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::color(INK))
                                        .child("科研文献助手"),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py(px(2.))
                                        .rounded_md()
                                        .bg(rgb(0xe8f7ee))
                                        .text_color(rgb(0x18794e))
                                        .text_size(theme::font(-2.))
                                        .child("● 离线零常驻"),
                                ),
                        )
                        .child(
                            col()
                                .p_3()
                                .gap_2()
                                .child(muted("按需调用模型；默认只附带元数据与摘要，全文需点击下方「+全文」手动加入。"))
                                .child(
                                    div()
                                        .text_size(theme::font(-2.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme::color(SUB))
                                        .child("快捷开始（点击填入输入框）"),
                                )
                                .child(starter_col),
                        ),
                );
            }

            for (mi, msg) in sess.messages.iter().enumerate() {
                let is_user = msg.role == "user";
                let mid_pin = msg.id.clone();
                let mid_tool = msg.id.clone();
                let mid_undo = msg.id.clone();
                let mid_gloss = msg.id.clone();
                let tools_open = self.ai.expanded_tools.contains(&msg.id);

                let mut card = col()
                    .id(("ai-msg", mi))
                    .p_3()
                    .gap_2()
                    .rounded_lg()
                    .border_1()
                    .border_color(if is_user {
                        theme::color(0xdce9ff)
                    } else {
                        theme::color(LINE)
                    })
                    .bg(if is_user {
                        theme::color(SOFT)
                    } else {
                        theme::surface()
                    })
                    .shadow_xs()
                    .child(
                        row()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .px_2()
                                    .py(px(1.))
                                    .rounded_md()
                                    .bg(if is_user {
                                        theme::color(ACC)
                                    } else {
                                        theme::color(0xf1f6ff)
                                    })
                                    .text_size(theme::font(-2.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if is_user {
                                        rgb(0xffffff)
                                    } else {
                                        theme::color(ACC)
                                    })
                                    .child(if is_user { "你" } else { "✦ AI" }),
                            )
                            .when(msg.compressed && !msg.pinned, |d| d.child(muted("已压缩")))
                            .child(div().flex_1())
                            .child(
                                div()
                                    .id(("ai-pin", mi))
                                    .px_1()
                                    .cursor_pointer()
                                    .text_size(theme::font(-2.))
                                    .text_color(if msg.pinned {
                                        theme::color(ACC)
                                    } else {
                                        theme::color(SUB)
                                    })
                                    .child(if msg.pinned { "已固定" } else { "固定" })
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        if let Some(se) = s.ai.active_session_mut() {
                                            if let Some(m) =
                                                se.messages.iter_mut().find(|x| x.id == mid_pin)
                                            {
                                                m.pinned = !m.pinned;
                                                if m.pinned {
                                                    m.compressed = false;
                                                }
                                            }
                                            let _ = save_sessions(
                                                &sessions_file(&s.ai.scope),
                                                &s.ai.sessions,
                                            );
                                        }
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(div().text_size(theme::font(-1.)).child(msg.content.clone()));

                if !msg.page_refs.is_empty() {
                    let mut refs_row = row().gap_1().flex_wrap();
                    for (ri, &p1) in msg.page_refs.iter().enumerate() {
                        refs_row = refs_row.child(button(
                            cx,
                            ("ai-pref", mi * 64 + ri),
                            format!("第 {p1} 页"),
                            false,
                            move |s, _| {
                                if let Some(pid) = s.active {
                                    if let Some(v) = s.views.get_mut(&pid) {
                                        v.jump_to_page(p1.saturating_sub(1));
                                    }
                                }
                            },
                        ));
                    }
                    card = card.child(refs_row);
                }

                if !msg.tool_logs.is_empty() {
                    card = card.child(
                        div()
                            .id(("ai-tlog", mi))
                            .cursor_pointer()
                            .text_size(theme::font(-2.))
                            .text_color(theme::color(SUB))
                            .child(format!(
                                "{} 工具记录 ({})",
                                if tools_open { "▾" } else { "▸" },
                                msg.tool_logs.len()
                            ))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                if !s.ai.expanded_tools.remove(&mid_tool) {
                                    s.ai.expanded_tools.insert(mid_tool.clone());
                                }
                                cx.notify();
                            })),
                    );
                    if tools_open {
                        let mut tl = col().pl_2().gap_1();
                        for t in &msg.tool_logs {
                            tl = tl.child(muted(format!("• [{}] {}", t.name, t.summary)));
                        }
                        card = card.child(tl);
                    }
                }

                if let Some(snap) = &msg.undo_snapshot {
                    let undone = snap.undone;
                    card = card.child(
                        row()
                            .gap_2()
                            .pt_1()
                            .border_t_1()
                            .border_color(theme::color(LINE))
                            .child(muted(if undone {
                                "已撤销本次笔记写入"
                            } else {
                                "已留快照并写入笔记"
                            }))
                            .when(!undone, |d| {
                                d.child(button(
                                    cx,
                                    ("ai-undo", mi),
                                    "撤销写入",
                                    false,
                                    move |s, _| {
                                        let mut ok = false;
                                        if let Some(se) = s.ai.active_session_mut() {
                                            if let Some(m) =
                                                se.messages.iter_mut().find(|x| x.id == mid_undo)
                                            {
                                                if let Some(sn) = &mut m.undo_snapshot {
                                                    if undo_ai_note_write(sn).is_ok() {
                                                        ok = true;
                                                    }
                                                }
                                            }
                                            let _ = save_sessions(
                                                &sessions_file(&s.ai.scope),
                                                &s.ai.sessions,
                                            );
                                        }
                                        if ok {
                                            if let Some(pid) = s.active {
                                                s.reload_note_editor_for_paper(pid);
                                            }
                                            s.ai.status = "已恢复至写入前快照".into();
                                        }
                                    },
                                ))
                            }),
                    );
                }

                if let Some(PendingAiAction::GlossaryBatch { items, applied }) =
                    &msg.pending_action
                {
                    let mut gb = col()
                        .p_2()
                        .gap_1()
                        .rounded_sm()
                        .bg(theme::surface())
                        .border_1()
                        .border_color(theme::color(LINE))
                        .child(muted(if *applied {
                            "术语维护：已写入术语库"
                        } else {
                            "术语维护待确认（勾选后写入术语库）："
                        }));
                    for (gi, it) in items.iter().enumerate() {
                        let mg = mid_gloss.clone();
                        gb = gb.child(
                            row()
                                .id(("ai-gl", mi * 32 + gi))
                                .gap_1()
                                .cursor_pointer()
                                .child(div().text_size(theme::font(-1.)).child(format!(
                                    "{} {} → {}",
                                    if it.selected { "☑" } else { "☐" },
                                    it.term,
                                    it.zh
                                )))
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    if let Some(se) = s.ai.active_session_mut() {
                                        if let Some(m) =
                                            se.messages.iter_mut().find(|x| x.id == mg)
                                        {
                                            if let Some(PendingAiAction::GlossaryBatch {
                                                items,
                                                applied,
                                            }) = &mut m.pending_action
                                            {
                                                if !*applied {
                                                    if let Some(x) = items.get_mut(gi) {
                                                        x.selected = !x.selected;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    cx.notify();
                                })),
                        );
                    }
                    if !*applied {
                        let mg_apply = mid_gloss.clone();
                        gb = gb.child(button(
                            cx,
                            ("ai-gl-apply", mi),
                            "确认写入选中术语",
                            true,
                            move |s, _| {
                                let mut to_add = Vec::new();
                                if let Some(se) = s.ai.active_session_mut() {
                                    if let Some(m) =
                                        se.messages.iter_mut().find(|x| x.id == mg_apply)
                                    {
                                        if let Some(PendingAiAction::GlossaryBatch {
                                            items,
                                            applied,
                                        }) = &mut m.pending_action
                                        {
                                            for it in items.iter().filter(|x| x.selected) {
                                                to_add.push(translate::GlossaryEntry {
                                                    term: it.term.clone(),
                                                    zh: it.zh.clone(),
                                                    domain: it.domain.clone(),
                                                });
                                            }
                                            *applied = true;
                                        }
                                    }
                                    let _ =
                                        save_sessions(&sessions_file(&s.ai.scope), &s.ai.sessions);
                                }
                                if !to_add.is_empty() {
                                    for e in to_add {
                                        if !s
                                            .translate
                                            .glossary
                                            .iter()
                                            .any(|g| g.term.eq_ignore_ascii_case(&e.term))
                                        {
                                            s.translate.glossary.push(e);
                                        }
                                    }
                                    let _ = translate::save_glossary(
                                        &translate::glossary_path(),
                                        &s.translate.glossary,
                                    );
                                    s.ai.status = "已将选中术语写入本地术语库".into();
                                }
                            },
                        ));
                    }
                    card = card.child(gb);
                }

                stream = stream.child(card);
            }
        }
        root = root.child(stream);

        if !self.ai.status.is_empty() || !self.ai.queue.is_empty() {
            let status_txt = if self.ai.status.is_empty() {
                format!("队列待发 {} 条", self.ai.queue.len())
            } else {
                self.ai.status.clone()
            };
            root = root.child(
                muted(compact_status_text(&status_txt, 140))
                    .w_full()
                    .min_w_0()
                    .max_h(px(40.))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .px_1()
                    .whitespace_normal(),
            );
        }

        let running = self.ai.running;
        let has_last = !self.ai.last_user_prompt.is_empty();
        let perm = self.ai.permission;
        let (active_prov, cur_model) = self.resolve_active_ai_target();
        let cur_model_label = active_prov
            .models
            .iter()
            .find(|m| m.id == cur_model)
            .map(|m| m.display_name().to_owned())
            .unwrap_or_else(|| cur_model.clone());
        let reas = self.tools.prefs.ai_reasoning;
        let perm_open = open_menu == Some(AiMenu::Permission);
        let model_open = open_menu == Some(AiMenu::Model);
        let reas_open = open_menu == Some(AiMenu::Reasoning);

        if matches!(open_menu, Some(AiMenu::Permission | AiMenu::Model | AiMenu::Reasoning)) {
            let mut pop = col()
                .flex_shrink_0()
                .p_1()
                .gap_1()
                .rounded_lg()
                .bg(theme::surface())
                .border_1()
                .border_color(theme::color(0x98baf2))
                .shadow_sm();

            match open_menu {
                Some(AiMenu::Permission) => {
                    pop = pop.child(
                        div()
                            .px_2()
                            .py(px(2.))
                            .text_size(theme::font(-2.))
                            .text_color(theme::color(SUB))
                            .child("选择权限模式"),
                    );
                    for (idx, (val, title, desc)) in [
                        (AiPermission::ReadOnly, "只读", "仅回答与分析，不改动任何文件"),
                        (AiPermission::NoteWrite, "可写笔记", "明确要求时先留快照再写入，支持一键撤销"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let active = perm == val;
                        pop = pop.child(
                            row()
                                .id(("ai-opt-perm", idx))
                                .px_2()
                                .py_1()
                                .gap_2()
                                .items_center()
                                .rounded_md()
                                .cursor_pointer()
                                .bg(if active { theme::color(SOFT) } else { theme::surface() })
                                .hover(|s| s.bg(theme::color(0xf1f6ff)))
                                .child(
                                    col()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(theme::font(-1.))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(if active {
                                                    theme::color(ACC)
                                                } else {
                                                    theme::color(INK)
                                                })
                                                .child(title),
                                        )
                                        .child(muted(desc)),
                                )
                                .when(active, |d| {
                                    d.child(
                                        div()
                                            .text_color(theme::color(ACC))
                                            .font_weight(FontWeight::BOLD)
                                            .child("✓"),
                                    )
                                })
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.ai.permission = val;
                                    s.ai.open_menu = None;
                                    cx.notify();
                                })),
                        );
                    }
                }
                Some(AiMenu::Model) => {
                    pop = pop.child(
                        row()
                            .px_2()
                            .py(px(2.))
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_size(theme::font(-2.))
                                    .text_color(theme::color(SUB))
                                    .child("选择模型（ai-models.json）"),
                            )
                            .child(
                                div()
                                    .id("ai-reload-json-pop")
                                    .px_1()
                                    .rounded_sm()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme::color(0xf1f6ff)))
                                    .text_size(theme::font(-2.))
                                    .text_color(theme::color(ACC))
                                    .child("↻ 重载")
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        match s.reload_ai_models_config() {
                                            Ok(m) | Err(m) => s.ai.status = m,
                                        }
                                        cx.notify();
                                    })),
                            ),
                    );
                    if let Some(err) = &self.ai.models_config_err {
                        pop = pop.child(
                            div()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(rgb(0xfef2f2))
                                .text_size(theme::font(-2.))
                                .text_color(rgb(0xb91c1c))
                                .child(err.clone()),
                        );
                    }
                    let mut list = col()
                        .id("ai-model-scroll")
                        .max_h(px(240.))
                        .overflow_y_scroll()
                        .gap_1();
                    let mut flat_idx = 0usize;
                    for prov in &self.ai.models_config.providers {
                        if prov.models.is_empty() {
                            continue;
                        }
                        list = list.child(
                            div()
                                .px_2()
                                .pt_1()
                                .text_size(theme::font(-2.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::color(SUB))
                                .child(prov.name.clone()),
                        );
                        for mdl in &prov.models {
                            let active = active_prov.id == prov.id && cur_model == mdl.id;
                            let pid_set = prov.id.clone();
                            let mdl_set = mdl.id.clone();
                            let idx = flat_idx;
                            flat_idx += 1;
                            let desc = if mdl.description.trim().is_empty() {
                                mdl.id.clone()
                            } else {
                                mdl.description.clone()
                            };
                            list = list.child(
                                row()
                                    .id(("ai-opt-mdl", idx))
                                    .px_2()
                                    .py_1()
                                    .gap_2()
                                    .items_center()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .bg(if active {
                                        theme::color(SOFT)
                                    } else {
                                        theme::surface()
                                    })
                                    .hover(|s| s.bg(theme::color(0xf1f6ff)))
                                    .child(
                                        col()
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_size(theme::font(-1.))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(if active {
                                                        theme::color(ACC)
                                                    } else {
                                                        theme::color(INK)
                                                    })
                                                    .child(mdl.display_name().to_owned()),
                                            )
                                            .child(muted(desc)),
                                    )
                                    .when(active, |d| {
                                        d.child(
                                            div()
                                                .text_color(theme::color(ACC))
                                                .font_weight(FontWeight::BOLD)
                                                .child("✓"),
                                        )
                                    })
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        s.tools.prefs.ai_provider_id = pid_set.clone();
                                        s.tools.prefs.ai_model = mdl_set.clone();
                                        s.ai.open_menu = None;
                                        cx.notify();
                                    })),
                            );
                        }
                    }
                    pop = pop.child(list);
                    pop = pop.child(
                        row()
                            .mt_1()
                            .pt_1()
                            .px_1()
                            .gap_1()
                            .border_t_1()
                            .border_color(theme::color(LINE))
                            .justify_between()
                            .child(
                                div()
                                    .id("ai-edit-models-json")
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme::color(0xf1f6ff)))
                                    .text_size(theme::font(-2.))
                                    .text_color(theme::color(ACC))
                                    .child("✎ 编辑 ai-models.json")
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        let p = open_models_config_in_editor();
                                        s.ai.status = format!("已打开 {}", p.display());
                                        s.ai.open_menu = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id("ai-edit-auth-json")
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme::color(0xf1f6ff)))
                                    .text_size(theme::font(-2.))
                                    .text_color(theme::color(SUB))
                                    .child("🔑 编辑 auth.json")
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        let p = open_auth_config_in_editor();
                                        s.ai.status = format!("已打开 {}", p.display());
                                        s.ai.open_menu = None;
                                        cx.notify();
                                    })),
                            ),
                    );
                }
                Some(AiMenu::Reasoning) => {
                    pop = pop.child(
                        div()
                            .px_2()
                            .py(px(2.))
                            .text_size(theme::font(-2.))
                            .text_color(theme::color(SUB))
                            .child("选择推理强度"),
                    );
                    for (idx, (val, desc)) in [
                        (ReasoningEffort::Low, "响应更快，适合速览与简答"),
                        (ReasoningEffort::Medium, "速度与深度均衡（推荐）"),
                        (ReasoningEffort::High, "深度分析与复杂推导"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let active = reas == val;
                        pop = pop.child(
                            row()
                                .id(("ai-opt-reas", idx))
                                .px_2()
                                .py_1()
                                .gap_2()
                                .items_center()
                                .rounded_md()
                                .cursor_pointer()
                                .bg(if active { theme::color(SOFT) } else { theme::surface() })
                                .hover(|s| s.bg(theme::color(0xf1f6ff)))
                                .child(
                                    col()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(theme::font(-1.))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(if active {
                                                    theme::color(ACC)
                                                } else {
                                                    theme::color(INK)
                                                })
                                                .child(val.label()),
                                        )
                                        .child(muted(desc)),
                                )
                                .when(active, |d| {
                                    d.child(
                                        div()
                                            .text_color(theme::color(ACC))
                                            .font_weight(FontWeight::BOLD)
                                            .child("✓"),
                                    )
                                })
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.tools.prefs.ai_reasoning = val;
                                    s.ai.open_menu = None;
                                    cx.notify();
                                })),
                        );
                    }
                }
                _ => {}
            }
            root = root.child(pop);
        }

        let mut chips_row = row().gap_1().flex_wrap().items_center();
        for (ci, ch) in self.ai.chips.iter().enumerate() {
            let cid = ch.id.clone();
            let is_full = ch.id == "full-text";
            chips_row = chips_row.child(
                row()
                    .id(("ai-chip", ci))
                    .px_2()
                    .py(px(2.))
                    .gap_1()
                    .items_center()
                    .rounded_md()
                    .border_1()
                    .border_color(if is_full {
                        rgb(0xf0c975)
                    } else {
                        theme::color(0xdce9ff)
                    })
                    .bg(if is_full {
                        rgb(0xfff7e6)
                    } else {
                        theme::color(SOFT)
                    })
                    .text_color(if is_full {
                        rgb(0x9a6700)
                    } else {
                        theme::color(ACC)
                    })
                    .text_size(theme::font(-2.))
                    .child(ch.label.clone())
                    .when(ch.removable, |d| {
                        d.cursor_pointer().child("×").on_click(cx.listener(
                            move |s, _, _, cx| {
                                s.ai.chips.retain(|x| x.id != cid);
                                if cid == "full-text" {
                                    s.ai.include_full_text = false;
                                }
                                cx.notify();
                            },
                        ))
                    }),
            );
        }
        chips_row = chips_row
            .child(button(cx, "ai-add-sel", "+选区", false, |s, _| {
                s.attach_selection_chip();
            }))
            .child(button(cx, "ai-add-pg", "+当前页", false, |s, _| {
                s.attach_current_page_chip();
            }))
            .child(button(cx, "ai-add-note", "+笔记", false, |s, _| {
                s.attach_note_chip();
            }))
            .child(button(
                cx,
                "ai-add-full",
                "+全文",
                self.ai.include_full_text,
                |s, _| {
                    s.toggle_full_text_chip();
                },
            ))
            .child(button(
                cx,
                "ai-at-trigger",
                "@引用",
                open_menu == Some(AiMenu::AtPicker) || draft.ends_with('@'),
                |s, _| {
                    s.ai.open_menu = if s.ai.open_menu == Some(AiMenu::AtPicker) {
                        None
                    } else {
                        Some(AiMenu::AtPicker)
                    };
                },
            ));

        let show_at_popup = open_menu == Some(AiMenu::AtPicker) || draft.ends_with('@');
        let mut composer = col()
            .flex_shrink_0()
            .p_2()
            .gap_2()
            .rounded_lg()
            .border_1()
            .border_color(theme::color(0xdde5f0))
            .bg(theme::surface())
            .shadow_sm();
        if show_at_popup {
            composer = composer.child(self.render_ai_at_picker(&draft, cx));
        }
        composer = composer.child(chips_row)
            .child(
                row()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .px_2()
                            .py(px(6.))
                            .rounded_md()
                            .border_1()
                            .border_color(theme::color(0xdde5f0))
                            .bg(theme::color(BG))
                            .child(self.ai_input.clone()),
                    )
                    .when(running, |d| {
                        d.child(
                            div()
                                .id("ai-stop")
                                .px_3()
                                .py(px(6.))
                                .rounded_md()
                                .cursor_pointer()
                                .bg(rgb(0xfee2e2))
                                .text_color(rgb(0xb91c1c))
                                .text_size(theme::font(-1.))
                                .font_weight(FontWeight::MEDIUM)
                                .child("停止")
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.ai.cancel.store(true, Ordering::Relaxed);
                                    s.ai.queue.clear();
                                    s.ai.status = "正在停止…".into();
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        div()
                            .id("ai-send")
                            .px_3()
                            .py(px(6.))
                            .rounded_md()
                            .cursor_pointer()
                            .bg(theme::color(ACC))
                            .hover(|s| s.opacity(0.92))
                            .text_color(rgb(0xffffff))
                            .text_size(theme::font(-1.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(if running { "排队" } else { "发送" })
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.ai.open_menu = None;
                                s.send_ai_prompt(None, cx);
                            })),
                    )
                    .when(!running && has_last, |d| {
                        d.child(button(cx, "ai-retry", "重试", false, |s, cx| {
                            s.ai.open_menu = None;
                            let last = s.ai.last_user_prompt.clone();
                            s.send_ai_prompt(Some(last), cx);
                        }))
                    }),
            )
            .child(
                row()
                    .pt_1()
                    .border_t_1()
                    .border_color(theme::color(LINE))
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(
                        row()
                            .id("ai-perm")
                            .px_2()
                            .py(px(3.))
                            .gap_1()
                            .items_center()
                            .rounded_md()
                            .cursor_pointer()
                            .border_1()
                            .border_color(if perm_open {
                                theme::color(0x98baf2)
                            } else if perm == AiPermission::NoteWrite {
                                rgb(0xf0c975)
                            } else {
                                theme::color(LINE)
                            })
                            .bg(if perm_open {
                                theme::color(SOFT)
                            } else if perm == AiPermission::NoteWrite {
                                rgb(0xfff7e6)
                            } else {
                                theme::color(BG)
                            })
                            .hover(|s| s.border_color(theme::color(0x98baf2)))
                            .text_size(theme::font(-1.))
                            .text_color(if perm == AiPermission::NoteWrite {
                                rgb(0x9a6700)
                            } else {
                                theme::color(INK)
                            })
                            .child(
                                div()
                                    .text_size(px(9.))
                                    .text_color(if perm == AiPermission::NoteWrite {
                                        rgb(0xd97706)
                                    } else {
                                        rgb(0x16a34a)
                                    })
                                    .child("●"),
                            )
                            .child(perm.label())
                            .child(
                                div()
                                    .text_size(theme::font(-2.))
                                    .text_color(theme::color(SUB))
                                    .child(if perm_open { "▴" } else { "▾" }),
                            )
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.ai.open_menu = if s.ai.open_menu == Some(AiMenu::Permission) {
                                    None
                                } else {
                                    Some(AiMenu::Permission)
                                };
                                s.ai.show_history = false;
                                s.ai.show_skills = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        row()
                            .id("ai-model")
                            .px_2()
                            .py(px(3.))
                            .gap_1()
                            .items_center()
                            .rounded_md()
                            .cursor_pointer()
                            .border_1()
                            .border_color(if model_open {
                                theme::color(0x98baf2)
                            } else {
                                theme::color(0xdce9ff)
                            })
                            .bg(if model_open {
                                theme::color(SOFT)
                            } else {
                                theme::color(0xf1f6ff)
                            })
                            .hover(|s| s.border_color(theme::color(0x98baf2)))
                            .text_size(theme::font(-1.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::color(ACC))
                            .child(cur_model_label)
                            .child(
                                div()
                                    .text_size(theme::font(-2.))
                                    .text_color(theme::color(ACC))
                                    .child(if model_open { "▴" } else { "▾" }),
                            )
                            .on_click(cx.listener(|s, _, _, cx| {
                                if s.ai.open_menu == Some(AiMenu::Model) {
                                    s.ai.open_menu = None;
                                } else {
                                    let _ = s.reload_ai_models_config();
                                    s.ai.open_menu = Some(AiMenu::Model);
                                }
                                s.ai.show_history = false;
                                s.ai.show_skills = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        row()
                            .id("ai-reas")
                            .px_2()
                            .py(px(3.))
                            .gap_1()
                            .items_center()
                            .rounded_md()
                            .cursor_pointer()
                            .border_1()
                            .border_color(if reas_open {
                                theme::color(0x98baf2)
                            } else {
                                theme::color(LINE)
                            })
                            .bg(if reas_open {
                                theme::color(SOFT)
                            } else {
                                theme::color(BG)
                            })
                            .hover(|s| s.border_color(theme::color(0x98baf2)))
                            .text_size(theme::font(-1.))
                            .text_color(theme::color(INK))
                            .child(
                                div()
                                    .text_size(px(9.))
                                    .text_color(rgb(0x7c3aed))
                                    .child("◆"),
                            )
                            .child(reas.label())
                            .child(
                                div()
                                    .text_size(theme::font(-2.))
                                    .text_color(theme::color(SUB))
                                    .child(if reas_open { "▴" } else { "▾" }),
                            )
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.ai.open_menu = if s.ai.open_menu == Some(AiMenu::Reasoning) {
                                    None
                                } else {
                                    Some(AiMenu::Reasoning)
                                };
                                s.ai.show_history = false;
                                s.ai.show_skills = false;
                                cx.notify();
                            })),
                    ),
            );

        root = root.child(composer);
        root.into_any_element()
    }

    fn render_ai_at_picker(&self, draft: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut menu = col()
            .id("ai-at-picker-popup")
            .max_h(px(170.))
            .overflow_y_scroll()
            .p_1p5()
            .gap_0p5()
            .rounded_md()
            .bg(theme::surface())
            .border_1()
            .border_color(theme::color(ACC))
            .shadow_sm();

        for (si, sk) in self
            .ai
            .skills
            .iter()
            .filter(|k| !self.tools.prefs.disabled_skills.contains(&k.name))
            .enumerate()
        {
            let sk_name = sk.name.clone();
            let sk_desc = short(&sk.description, 26);
            let draft_now = draft.to_owned();
            menu = menu.child(
                row()
                    .id(("ai-at-skill", si))
                    .px_2()
                    .py_1()
                    .gap_2()
                    .justify_between()
                    .items_center()
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme::color(SOFT)))
                    .child(
                        div()
                            .text_size(theme::font(-2.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::color(ACC))
                            .child(format!("@{sk_name}")),
                    )
                    .child(muted(sk_desc))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        let base = draft_now.strip_suffix('@').unwrap_or(&draft_now);
                        let sep = if base.is_empty() || base.ends_with(' ') {
                            ""
                        } else {
                            " "
                        };
                        let next = format!("{base}{sep}@{sk_name} ");
                        s.ai_input.update(cx, |inp, cx| {
                            inp.replace_text_in_range(None, &next, w, cx);
                        });
                        s.ai.open_menu = None;
                        s.ai_input.focus_handle(cx).focus(w);
                        cx.notify();
                    })),
            );
        }

        let strip_trailing_at = |s: &mut Self, w: &mut Window, cx: &mut Context<Self>| {
            let cur = s.ai_input.read(cx).content.to_string();
            if let Some(stripped) = cur.strip_suffix('@') {
                let cleaned = stripped.to_owned();
                s.ai_input.update(cx, |inp, cx| {
                    inp.replace_text_in_range(None, &cleaned, w, cx);
                });
            }
            s.ai.open_menu = None;
        };

        menu = menu
            .child(
                row()
                    .id("ai-at-topic-note")
                    .px_2()
                    .py_1()
                    .justify_between()
                    .items_center()
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme::color(SOFT)))
                    .child(div().text_size(theme::font(-2.)).child("+ 附带当前专题汇总笔记"))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        strip_trailing_at(s, w, cx);
                        s.attach_topic_note_chip();
                        cx.notify();
                    })),
            )
            .child(
                row()
                    .id("ai-at-pick-file")
                    .px_2()
                    .py_1()
                    .justify_between()
                    .items_center()
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme::color(SOFT)))
                    .child(div().text_size(theme::font(-2.)).child("+ 选择外部文本 / 笔记文件…"))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        strip_trailing_at(s, w, cx);
                        s.prompt_ai_context_file(cx);
                        cx.notify();
                    })),
            );
        menu
    }

    fn attach_topic_note_chip(&mut self) {
        let pid = if self.active.is_some() {
            Some(self.focus)
        } else {
            self.selected
        };
        let topic = pid
            .and_then(|i| self.papers.get(i))
            .and_then(|p| p.topics.first().cloned())
            .or_else(|| {
                if !self.topic_note.topic_name.is_empty() {
                    Some(self.topic_note.topic_name.clone())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| "未分类文献".into());
        let p = annot::resolve_topic_note_path(&library::root(), &topic);
        let Ok(raw) = std::fs::read_to_string(&p) else {
            self.ai.status = format!("未找到专题笔记：{topic}");
            return;
        };
        let snippet: String = raw.chars().take(8000).collect();
        let chip_id = format!("topic-md-{topic}");
        self.ai.chips.retain(|c| c.id != chip_id);
        self.ai.chips.push(ContextChip {
            id: chip_id,
            label: format!("专题:{}", short(&topic, 10)),
            kind: "topic_note".into(),
            payload: format!("【专题笔记：{topic}】\n{snippet}"),
            removable: true,
        });
    }

    fn prompt_ai_context_file(&mut self, cx: &mut Context<Self>) {
        let f = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("选择补充到 AI 对话的文本或 Markdown 资料".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = f.await else {
                return;
            };
            let _ = this.update(cx, |s, cx| {
                let _ = s.attach_external_files_to_ai(&paths);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn accept_dropped_ai_files(&mut self, paths: &[PathBuf]) -> bool {
        let ai_visible = self.active.is_some()
            && self.notes
            && (self.notes_tab == 4 || (self.notes_split && self.notes_bottom_tab == 4));
        if !ai_visible {
            return false;
        }
        let has_text_like = paths.iter().any(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| {
                        matches!(
                            e.to_ascii_lowercase().as_str(),
                            "md" | "txt" | "json" | "csv" | "tex" | "py" | "rs" | "toml" | "yaml" | "yml"
                        )
                    })
        });
        if !has_text_like {
            return false;
        }
        self.attach_external_files_to_ai(paths) > 0
    }

    fn attach_external_files_to_ai(&mut self, paths: &[PathBuf]) -> usize {
        let mut added = 0usize;
        for p in paths {
            if !p.is_file() {
                continue;
            }
            let Ok(bytes) = std::fs::read(p) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            let snippet: String = text.chars().take(12_000).collect();
            if snippet.trim().is_empty() {
                continue;
            }
            let fname = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("attachment")
                .to_owned();
            let cid = format!("ext-file-{fname}");
            self.ai.chips.retain(|c| c.id != cid);
            self.ai.chips.push(ContextChip {
                id: cid,
                label: short(&fname, 14),
                kind: "external_file".into(),
                payload: format!("【外部附加资料：{fname}】\n{snippet}"),
                removable: true,
            });
            added += 1;
        }
        if added > 0 {
            self.ai.status = format!("已附加 {added} 个资料文件到当前上下文");
        }
        added
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AiProviderKind, ChatMessage, ChatScope, ChatSession, ToolLogEntry,
        apply_ai_note_write_with_snapshot, compress_session_context, context_budget_status,
        discover_skills, estimate_session_tokens, export_session_markdown, extract_page_refs,
        load_or_create_models_config, load_sessions, resolve_provider_api_key,
        resolve_skills_for_prompt, save_sessions, undo_ai_note_write,
    };
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ps-ai-{tag}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn skill_discovery_respects_openai_yaml_and_disabled_policy() {
        let root = tmp_dir("skills");
        let s1 = root.join("paper-audit");
        fs::create_dir_all(s1.join("agents")).unwrap();
        fs::write(
            s1.join("SKILL.md"),
            "---\nname: paper-audit\ndescription: 审稿方法学核查\n---\n# Body\n详细规则",
        )
        .unwrap();
        fs::write(
            s1.join("agents").join("openai.yaml"),
            "policy:\n  allow_implicit_invocation: false\n",
        )
        .unwrap();

        let skills = discover_skills(&[root.clone()]);
        let audit = skills.iter().find(|s| s.name == "paper-audit").unwrap();
        assert!(!audit.allow_implicit);

        let hit_implicit = resolve_skills_for_prompt("请做审稿方法学核查", &skills, &[]);
        assert!(!hit_implicit.iter().any(|s| s.name == "paper-audit"));

        let hit_explicit = resolve_skills_for_prompt("用 @paper-audit 检查实验", &skills, &[]);
        assert!(hit_explicit.iter().any(|s| s.name == "paper-audit"));

        let hit_disabled = resolve_skills_for_prompt(
            "用 @paper-audit 检查实验",
            &skills,
            &["paper-audit".into()],
        );
        assert!(!hit_disabled.iter().any(|s| s.name == "paper-audit"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn context_budget_70_reminder_and_85_auto_compress_preserve_pinned_and_history() {
        let mut sess = ChatSession {
            id: "c1".into(),
            title: "测试会话".into(),
            scope: ChatScope::Paper("uid-1".into()),
            summary: String::new(),
            messages: Vec::new(),
            updated_at: 1,
        };
        for i in 0..8 {
            sess.messages.push(ChatMessage {
                id: format!("m-{i}"),
                role: if i % 2 == 0 { "user" } else { "assistant" }.into(),
                content: format!("第 {} 页讨论内容：{}", i + 1, "科研方法细节".repeat(120)),
                tool_logs: Vec::new(),
                page_refs: vec![i + 1],
                pinned: i == 0,
                compressed: false,
                created_at: i as u64,
                undo_snapshot: None,
                pending_action: None,
            });
        }
        let used = estimate_session_tokens(&sess, &[], "");
        let (_, warn70, auto85) = context_budget_status(used, used + 100);
        assert!(warn70);
        assert!(auto85);

        assert!(compress_session_context(&mut sess, 4, "保留来源与参数"));
        assert_eq!(sess.messages.len(), 8);
        assert!(!sess.messages[0].compressed);
        assert!(sess.messages[1].compressed);
        assert!(sess.messages[3].compressed);
        assert!(!sess.messages[4].compressed);
        assert!(sess.summary.contains("第2页"));
    }

    #[test]
    fn note_write_creates_snapshot_and_supports_undo() {
        let dir = tmp_dir("notewrite");
        let note = dir.join("Demo.md");
        fs::write(&note, "# 原笔记\n已有内容。\n").unwrap();

        let mut snap =
            apply_ai_note_write_with_snapshot(&dir, &note, "## AI 总结\n关键结论。").unwrap();
        assert!(snap.snapshot_path.as_ref().unwrap().is_file());
        assert!(fs::read_to_string(&note).unwrap().contains("关键结论"));

        undo_ai_note_write(&mut snap).unwrap();
        assert!(snap.undone);
        assert_eq!(fs::read_to_string(&note).unwrap(), "# 原笔记\n已有内容。\n");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_persistence_and_markdown_export_and_page_refs() {
        let dir = tmp_dir("sess");
        let file = dir.join("paper-u1.json");
        let refs = extract_page_refs("参见 [第 3 页] 与 [[论文#page=7]] 以及 第12页 表格");
        assert_eq!(refs, vec![3, 7, 12]);

        let sess = ChatSession {
            id: "s-1".into(),
            title: "神经网络讨论".into(),
            scope: ChatScope::Paper("u1".into()),
            summary: "已确认实验设定".into(),
            messages: vec![ChatMessage {
                id: "m1".into(),
                role: "user".into(),
                content: "请总结第 3 页方法".into(),
                tool_logs: vec![ToolLogEntry {
                    name: "skill:glossary-maintain".into(),
                    summary: "读取规则".into(),
                }],
                page_refs: vec![3],
                pinned: true,
                compressed: false,
                created_at: 100,
                undo_snapshot: None,
                pending_action: None,
            }],
            updated_at: 100,
        };
        save_sessions(&file, &[sess.clone()]).unwrap();
        let loaded = load_sessions(&file);
        assert_eq!(loaded, vec![sess.clone()]);

        let md = export_session_markdown(&sess);
        assert!(md.contains("# 神经网络讨论"));
        assert!(md.contains("上下文摘要"));
        assert!(md.contains("skill:glossary-maintain"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn models_config_json_load_custom_provider_and_auth_ref() {
        let dir = std::env::temp_dir().join(format!("ps_models_cfg_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("ai-models.json");
        let auth_path = dir.join("auth.json");

        // 1. Auto-creates default config when absent
        let (def_cfg, err) = load_or_create_models_config(&cfg_path);
        assert!(err.is_none());
        assert!(cfg_path.exists());
        assert_eq!(def_cfg.providers.len(), 2);

        // 2. Loads custom VS Code style provider + resolves api_key_ref from auth.json
        let ep = format!("{}://{}/v1", "https", "api.deepseek.com");
        let custom = serde_json::json!({
            "version": 1,
            "providers": [{
                "id": "deepseek",
                "name": "DeepSeek",
                "kind": "openai_compatible",
                "base_url": ep,
                "api_key_ref": "deepseek_api_key",
                "models": [
                    {"id": "deepseek-chat", "label": "DeepSeek V3", "description": "通用对话"},
                    {"id": "deepseek-reasoner", "label": "DeepSeek R1", "description": "深度推理"}
                ]
            }]
        });
        fs::write(&cfg_path, serde_json::to_string_pretty(&custom).unwrap()).unwrap();
        fs::write(&auth_path, r#"{"deepseek_api_key": "sk-ds-test-123"}"#).unwrap();

        let (loaded, err2) = load_or_create_models_config(&cfg_path);
        assert!(err2.is_none());
        assert_eq!(loaded.providers.len(), 1);
        assert_eq!(loaded.providers[0].id, "deepseek");
        assert_eq!(loaded.providers[0].kind, AiProviderKind::OpenaiCompatible);
        assert_eq!(loaded.providers[0].models.len(), 2);
        assert_eq!(loaded.providers[0].models[0].display_name(), "DeepSeek V3");
        assert_eq!(
            resolve_provider_api_key(&loaded.providers[0], &auth_path).unwrap(),
            "sk-ds-test-123"
        );

        // 3. Invalid JSON falls back cleanly with error message
        fs::write(&cfg_path, "{invalid json").unwrap();
        let (fallback, err3) = load_or_create_models_config(&cfg_path);
        assert!(err3.is_some());
        assert_eq!(fallback.providers.len(), 2);

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn codex_launch_resolves_cmd_shim_node_script_and_explicit_path() {
        use super::{CodexLaunch, resolve_codex_launch};
        let dir = std::env::temp_dir().join(format!("ps_codex_res_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let npm_dir = dir.join("npm");
        let node_dir = dir.join("nodejs");
        fs::create_dir_all(&npm_dir).unwrap();
        fs::create_dir_all(&node_dir).unwrap();

        let shim = npm_dir.join("codex.cmd");
        fs::write(&shim, "@echo off\r\n").unwrap();

        // 1. Resolves codex.cmd when no node script is present
        let r1 = resolve_codex_launch("", &[npm_dir.clone(), node_dir.clone()]);
        assert_eq!(r1, Some(CodexLaunch::CmdShim(shim.clone())));

        // 2. Unwraps npm @openai/codex/bin/codex.js + node.exe directly when both exist
        let js_dir = npm_dir.join("node_modules").join("@openai").join("codex").join("bin");
        fs::create_dir_all(&js_dir).unwrap();
        let js = js_dir.join("codex.js");
        let node = node_dir.join("node.exe");
        fs::write(&js, "").unwrap();
        fs::write(&node, "").unwrap();
        let r2 = resolve_codex_launch("", &[npm_dir.clone(), node_dir.clone()]);
        assert_eq!(r2, Some(CodexLaunch::NodeScript { node: node.clone(), script: js }));

        // 3. Explicit path in base_url takes priority
        let custom_exe = dir.join("my-codex.exe");
        fs::write(&custom_exe, "").unwrap();
        let r3 = resolve_codex_launch(&custom_exe.to_string_lossy(), &[npm_dir.clone()]);
        assert_eq!(r3, Some(CodexLaunch::Executable(custom_exe)));

        let _ = fs::remove_dir_all(&dir);
    }
}
