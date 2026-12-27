use super::*;
#[path = "transfer.rs"]
mod transfer;
use serde::{Deserialize, Serialize};
fn default_true() -> bool {
    true
}
fn default_history_versions() -> usize {
    5
}
fn default_history_interval_mins() -> u64 {
    10
}
fn default_history_max_mb() -> u64 {
    200
}
fn default_ai_budget() -> usize {
    32_000
}
fn default_backup_snapshots() -> usize {
    4
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Preferences {
    pub theme: theme::Mode,
    #[serde(default)]
    pub palette: theme::Palette,
    pub notes_width: Option<f32>,
    pub font_size: Option<u8>,
    #[serde(default)]
    pub note_font_size: Option<u8>,
    pub density: usize,
    pub hide_left: bool,
    #[serde(default = "default_true")]
    pub note_history_enabled: bool,
    #[serde(default = "default_history_versions")]
    pub note_history_max_versions: usize,
    #[serde(default = "default_history_interval_mins")]
    pub note_history_interval_mins: u64,
    #[serde(default = "default_history_max_mb")]
    pub note_history_max_mb: u64,
    #[serde(default)]
    pub translate_engine: translate::TranslateEngine,
    #[serde(default)]
    pub full_translate_engine: translate::FullTranslateEngine,
    #[serde(default)]
    pub translate_provider_id: String,
    #[serde(default)]
    pub translate_base_url: String,
    #[serde(default)]
    pub translate_model: String,
    #[serde(default)]
    pub full_translate_output: translate::FullTranslateOutput,
    #[serde(default = "default_true")]
    pub full_translate_keep_backup: bool,
    #[serde(default = "default_true")]
    pub openai_thinking_disabled: bool,
    #[serde(default)]
    pub babeldoc_path: String,
    #[serde(default)]
    pub ai_provider: ai::AiProvider,
    #[serde(default)]
    pub ai_provider_id: String,
    #[serde(default)]
    pub ai_base_url: String,
    #[serde(default)]
    pub ai_model: String,
    #[serde(default)]
    pub ai_reasoning: ai::ReasoningEffort,
    #[serde(default = "default_ai_budget")]
    pub ai_context_budget: usize,
    #[serde(default)]
    pub disabled_skills: Vec<String>,
    #[serde(default = "default_true")]
    pub metadata_online_enabled: bool,
    #[serde(default)]
    pub metadata_citation_monthly: bool,
    #[serde(default)]
    pub ranking_year_mode: metadata::RankingYearMode,
    #[serde(default)]
    pub backup_dir: String,
    #[serde(default = "default_backup_snapshots")]
    pub backup_max_snapshots: usize,
    #[serde(default)]
    pub backup_include_translations: bool,
    #[serde(default)]
    pub col_year: bool,
    #[serde(default)]
    pub col_rank: bool,
    #[serde(default)]
    pub col_citations: bool,
    #[serde(default = "default_true")]
    pub connector_enabled: bool,
    keys: HashMap<String, String>,
    recent: Vec<String>,
    layouts: Vec<(String, Layout)>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Default::default(),
            palette: theme::Palette::default(),
            notes_width: None,
            font_size: None,
            note_font_size: None,
            density: 0,
            hide_left: false,
            note_history_enabled: default_true(),
            note_history_max_versions: default_history_versions(),
            note_history_interval_mins: default_history_interval_mins(),
            note_history_max_mb: default_history_max_mb(),
            translate_engine: translate::TranslateEngine::default(),
            full_translate_engine: translate::FullTranslateEngine::default(),
            translate_provider_id: String::new(),
            translate_base_url: String::new(),
            translate_model: String::new(),
            full_translate_output: translate::FullTranslateOutput::default(),
            full_translate_keep_backup: default_true(),
            openai_thinking_disabled: default_true(),
            babeldoc_path: String::new(),
            ai_provider: ai::AiProvider::default(),
            ai_provider_id: String::new(),
            ai_base_url: String::new(),
            ai_model: String::new(),
            ai_reasoning: ai::ReasoningEffort::default(),
            ai_context_budget: default_ai_budget(),
            disabled_skills: Vec::new(),
            metadata_online_enabled: default_true(),
            metadata_citation_monthly: false,
            ranking_year_mode: metadata::RankingYearMode::default(),
            backup_dir: String::new(),
            backup_max_snapshots: default_backup_snapshots(),
            backup_include_translations: false,
            col_year: false,
            col_rank: false,
            col_citations: false,
            connector_enabled: default_true(),
            keys: HashMap::new(),
            recent: Vec::new(),
            layouts: Vec::new(),
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct Layout {
    #[serde(default)]
    notes_width: Option<f32>,
    left: f32,
    right: f32,
    hide_left: bool,
    hide_right: bool,
    fold: bool,
    notes: bool,
    stacked: bool,
    ratio: f32,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HealthReport {
    pub total_papers: usize,
    pub missing_pdfs: Vec<String>,
    pub missing_notes: Vec<String>,
    pub missing_info_json: Vec<String>,
    pub topic_mismatches: Vec<String>,
    pub orphan_folders: Vec<String>,
}

impl HealthReport {
    pub fn is_healthy(&self) -> bool {
        self.missing_pdfs.is_empty()
            && self.missing_notes.is_empty()
            && self.missing_info_json.is_empty()
            && self.topic_mismatches.is_empty()
            && self.orphan_folders.is_empty()
    }
}

#[derive(Default)]
pub struct Tools {
    pub prefs: Preferences,
    pub transfer: transfer::Transfer,
    pub palette: bool,
    pub settings: bool,
    pub tab_open: bool,
    pub drag_notes: bool,
    pub section: usize,
    pub search: Option<Entity<input::TextInput>>,
    pub recording: Option<usize>,
    pub name: Option<Entity<input::TextInput>>,
    pub color_hex: Option<Entity<input::TextInput>>,
    pub color_slot: usize,
    pub message: String,
    pub tr_model_menu_open: bool,
    pub ai_model_menu_open: bool,
    pub babeldoc_status: String,
    pub health_report: Option<HealthReport>,
}
struct Command(&'static str, &'static str, &'static str, &'static str);
const CMDS: &[Command] = &[
    Command(
        "settings",
        "设置与快捷键",
        "preferences settings sz kjj",
        "Ctrl+,",
    ),
    Command("open", "打开论文", "open paper dklw", "Ctrl+T"),
    Command("search", "查找当前内容", "search find cz", "Ctrl+F"),
    Command("library", "返回文献库", "library wxk fh", "Ctrl+L"),
    Command("left", "切换左侧栏", "sidebar zcl", "Ctrl+B"),
    Command(
        "right",
        "切换右侧面板",
        "details notes ycl xq pz",
        "Ctrl+Alt+B",
    ),
    Command("branches", "折叠或展开分支库", "branches fzk", ""),
    Command("split", "左右分屏", "split left right zyfp", r"Ctrl+\"),
    Command("stack", "上下分屏", "split vertical sxfp", r"Ctrl+Shift+\"),
    Command("swap", "交换两个窗口", "swap jhck", ""),
    Command("merge", "合并分屏", "merge hbfp", ""),
    Command("equal", "均分两个窗口", "equal jfck", ""),
    Command("fit", "适应页宽", "fit width sk syyk", "Ctrl+0"),
    Command("fit_page", "适应整页", "fit page syzy", ""),
    Command("actual_size", "实际大小", "actual size sjdx", ""),
    Command("goto_page", "跳转页码", "goto page tzym", "Ctrl+G"),
    Command("focus_mode", "专注模式", "focus fullscreen zzms", ""),
    Command("toggle_bookmark", "添加或取消书签", "bookmark sq", ""),
    Command("zoom", "放大论文", "zoom in fd", ""),
    Command("shrink", "缩小论文", "zoom out sx", ""),
    Command("hand", "切换抓手", "hand pan zs", ""),
    Command("close", "关闭当前标签", "close gbbq", "Ctrl+W"),
    Command(
        "reopen",
        "恢复关闭的标签",
        "restore reopen hfbq",
        "Ctrl+Shift+T",
    ),
    Command("reset", "恢复默认布局", "reset layout hfmrbj", ""),
    Command("global_search", "全局检索", "global search qjjs", "Ctrl+K"),
    Command("import_files", "导入 PDF 文件", "import pdf file drwj", ""),
    Command("import_dir", "导入目录", "import folder dir drml", ""),
    Command(
        "translate_pdf",
        "PDF 论文版面保留翻译",
        "translate babeldoc pdf fanyi 论文翻译 双语 译文 fy",
        "",
    ),
    Command(
        "health_check",
        "资料库健康检查",
        "health check scan 体检 健康检查 缺损 扫描 一致性 jkc",
        "",
    ),
    Command(
        "graph",
        "专题与双链关系图谱",
        "graph links topic 关系图 图谱 双链 关联 gxt",
        "",
    ),
    Command("backup", "迁移与备份", "backup restore portable qyybf bf", ""),
    Command("palette", "命令面板", "commands mlmb", "Ctrl+P"),
];
fn fuzzy(q: &str, text: &str) -> bool {
    let mut chars = text.chars();
    q.chars().all(|ch| chars.any(|c| c == ch))
}
impl Shelf {
    pub(super) fn command_label(&self, i: usize) -> String {
        CMDS[i].1.to_string()
    }
    pub(super) fn shortcut_hint(&self, name: &str) -> String {
        CMDS.iter()
            .position(|c| c.0 == name)
            .map(|i| self.binding(i))
            .unwrap_or_default()
    }
    pub(super) fn binding(&self, i: usize) -> String {
        let c = &CMDS[i];
        self.tools
            .prefs
            .keys
            .get(c.0)
            .cloned()
            .unwrap_or_else(|| c.3.into())
    }
    fn available(&self, key: &str) -> bool {
        match key {
            "branches" => self.active.is_none(),
            "left" => !self.tools.settings,
            "split" | "stack" => self.active.is_some() && self.tabs.len() > 1,
            "swap" | "merge" | "equal" => self.right.is_some(),
            "fit" | "fit_page" | "actual_size" | "goto_page" | "focus_mode" | "toggle_bookmark" | "zoom" | "shrink" | "hand" => self.active.is_some(),
            "close" => self.active.is_some() && !self.locks.contains(&self.focus),
            "library" => self.active.is_some() || self.tools.settings,
            "reopen" => !self.closed.is_empty(),
            _ => true,
        }
    }
    pub(super) fn commands(&self, q: &str) -> Vec<usize> {
        let mut list: Vec<_> = CMDS
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                if c.0 == "palette" || !self.available(c.0) {
                    return None;
                }
                let text = format!("{} {} {}", c.1, c.2, self.binding(i).to_lowercase());
                if !q.split_whitespace().all(|word| fuzzy(word, &text)) {
                    return None;
                }
                let rank = self
                    .tools
                    .prefs
                    .recent
                    .iter()
                    .position(|v| v == c.0)
                    .unwrap_or(99);
                Some((!text.contains(q.trim()), rank, i))
            })
            .collect();
        list.sort_unstable();
        list.into_iter().map(|v| v.2).collect()
    }
    pub(super) fn show_commands(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.begin_picker(true, w, cx)
    }
    pub(super) fn run_command(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let id = CMDS[i].0;
        if id == "palette" {
            self.show_commands(w, cx);
            return;
        }
        let recent = &mut self.tools.prefs.recent;
        recent.retain(|v| v != id);
        recent.insert(0, id.to_owned());
        recent.truncate(6);
        self.tools.settings = id == "settings";
        self.tools.recording = None;
        self.keyboard.focus(w);
        match id {
            "settings" => {
                self.tools.tab_open = true;
                if self.tools.search.is_none() {
                    let q = input::new(cx, "搜索设置或快捷键");
                    cx.observe(&q, |s, _, cx| {
                        s.tools.recording = None;
                        cx.notify()
                    })
                    .detach();
                    self.tools.search = Some(q);
                }
                if self.tools.name.is_none() {
                    self.tools.name = Some(input::new(cx, "输入布局名称"))
                }
                if self.tools.color_hex.is_none() {
                    self.tools.color_hex = Some(input::new(cx, "#FAF5E8"))
                }
            }
            "open" => self.show_picker(w, cx),
            "search" => {
                if self.active.is_some() {
                    self.find.focus_handle(cx).focus(w)
                } else {
                    self.query.focus_handle(cx).focus(w)
                }
            }
            "library" => {
                self.active = None;
                self.right = None;
            }
            "left" => {
                if self.active.is_some() {
                    self.reader_nav = !self.reader_nav;
                } else {
                    self.tools.prefs.hide_left = !self.tools.prefs.hide_left;
                }
            }
            "right" => {
                if self.active.is_some() {
                    self.notes = !self.notes
                } else {
                    self.details_hidden = !self.details_hidden
                }
            }
            "branches" => {
                self.tools.prefs.hide_left = false;
                self.branches_closed = !self.branches_closed;
            }
            "split" | "stack" => self.split_view(id == "stack"),
            "swap" => std::mem::swap(&mut self.active, &mut self.right),
            "equal" => self.split = 0.5,
            "merge" => self.merge(),
            "hand" => self.hand = !self.hand,
            "zoom" | "shrink" | "fit" => {
                if let Some(v) = self.views.get_mut(&self.focus) {
                    v.scale(
                        match id {
                            "zoom" => 1.1,
                            "shrink" => 1. / 1.1,
                            _ => 0.,
                        },
                        v.width / 2.,
                        v.height / 2.,
                    )
                }
            }
            "fit_page" => self.fit_page_focused(),
            "actual_size" => self.actual_size_focused(),
            "goto_page" => {
                if self.active.is_some() {
                    self.focus_mode = false;
                    self.page_input.focus_handle(cx).focus(w);
                }
            }
            "focus_mode" => {
                if self.active.is_some() {
                    self.focus_mode = !self.focus_mode;
                    self.focus_peek = false;
                }
            }
            "toggle_bookmark" => self.toggle_current_bookmark(),
            "close" => self.close(self.focus),
            "reopen" => self.reopen(),
            "reset" => self.reset_layout(),
            "global_search" => self.open_global_search(w, cx),
            "import_files" => self.prompt_import(false, cx),
            "import_dir" => self.prompt_import(true, cx),
            "backup" => self.open_backup_modal(cx),
            "graph" => self.open_graph_modal(),
            "health_check" => {
                self.run_library_health_check();
                self.tools.section = 3;
                self.show_settings(w, cx);
            }
            "translate_pdf" => {
                let target = if self.active.is_some() {
                    Some(self.focus)
                } else {
                    self.selected
                };
                self.open_translate_workbench_modal(target, cx);
            }
            _ => {}
        }
        cx.notify()
    }
    fn reset_layout(&mut self) {
        self.tools.prefs.notes_width = None;
        self.sidebar = 238.;
        self.details_width = 350.;
        self.tools.prefs.hide_left = false;
        self.details_hidden = false;
        self.branches_closed = false;
        self.notes = false;
        self.stacked = false;
        self.split = 0.5;
    }
    pub(super) fn shortcut(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        if self.tools.recording.is_some() && key == "escape" {
            self.tools.recording = None;
            self.tools.message.clear();
            cx.notify();
            return true;
        }
        if !m.control || m.platform {
            return self.tools.recording.is_some();
        }
        if self.tools.recording.is_none()
            && matches!(
                key,
                "c" | "a"
                    | "v"
                    | "x"
                    | "z"
                    | "y"
                    | "tab"
                    | "1"
                    | "2"
                    | "3"
                    | "4"
                    | "5"
                    | "6"
                    | "7"
                    | "8"
                    | "9"
            )
        {
            return false;
        }
        let chord = format!(
            "Ctrl+{}{}{}",
            if m.alt { "Alt+" } else { "" },
            if m.shift { "Shift+" } else { "" },
            if key == "|" {
                r"\".to_string()
            } else {
                key.to_uppercase()
            }
        );
        let matched = CMDS.iter().position(|c| {
            self.tools
                .prefs
                .keys
                .get(c.0)
                .map(String::as_str)
                .unwrap_or(c.3)
                == chord
        });
        if let Some(i) = self.tools.recording {
            let reserved = matches!(
                key,
                "a" | "c"
                    | "v"
                    | "x"
                    | "z"
                    | "y"
                    | "tab"
                    | "1"
                    | "2"
                    | "3"
                    | "4"
                    | "5"
                    | "6"
                    | "7"
                    | "8"
                    | "9"
            );
            let collision = CMDS
                .iter()
                .enumerate()
                .find(|(k, c)| *k != i && (c.3 == chord || Some(*k) == matched));
            if reserved || key.len() != 1 {
                self.tools.message = "请选择未保留的 Ctrl 组合键".into()
            } else if let Some((_, c)) = collision {
                self.tools.message = format!("此快捷键已用于「{}」", c.1)
            } else {
                self.tools.prefs.keys.insert(CMDS[i].0.into(), chord);
                self.tools.recording = None;
                self.tools.message = "快捷键已更新".into()
            }
            cx.notify();
            return true;
        }
        if let Some(i) = matched {
            if self.tools.settings && CMDS[i].0 == "search" {
                self.tools
                    .search
                    .as_ref()
                    .unwrap()
                    .focus_handle(cx)
                    .focus(w);
                return true;
            }
            if self.tools.settings && CMDS[i].0 == "close" {
                self.close_settings(w);
                cx.notify();
                return true;
            }
            if self.available(CMDS[i].0)
                || matches!(CMDS[i].0, "close" | "split" | "stack" | "reopen")
                    && self.active.is_some()
            {
                self.run_command(i, w, cx);
            }
            return true;
        }
        false
    }
    pub(super) fn close_settings(&mut self, w: &mut Window) {
        self.tools.tab_open = false;
        if self.tools.settings {
            self.exit_settings();
            self.keyboard.focus(w)
        }
    }
    pub(super) fn exit_settings(&mut self) {
        self.tools.settings = false;
        self.tools.recording = None;
        self.tools.message.clear()
    }
    pub(super) fn show_settings(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.run_command(0, w, cx)
    }
    fn current_layout(&self) -> Layout {
        Layout {
            notes_width: self.tools.prefs.notes_width,
            left: self.sidebar,
            right: self.details_width,
            hide_left: self.tools.prefs.hide_left,
            hide_right: self.details_hidden,
            fold: self.branches_closed,
            notes: self.notes,
            stacked: self.stacked,
            ratio: self.split,
        }
    }
    pub(super) fn save_layout(&mut self, cx: &mut Context<Self>) {
        let name = self
            .tools
            .name
            .as_ref()
            .unwrap()
            .read(cx)
            .content
            .trim()
            .to_string();
        if name.is_empty() || name.chars().count() > 32 {
            self.tools.message = "布局名称需要 1 至 32 个字符".into();
            return;
        }
        let layout = self.current_layout();
        self.tools.prefs.layouts.retain(|(n, _)| n != &name);
        self.tools.prefs.layouts.push((name, layout));
        self.tools.message = "布局已保存".into()
    }
    pub(super) fn apply_layout(&mut self, i: usize) {
        let l = self.tools.prefs.layouts[i].1.clone();
        self.set_layout(&l);
        self.exit_settings();
    }
    fn set_layout(&mut self, l: &Layout) {
        self.sidebar = l.left.clamp(178., 390.);
        self.details_width = l.right.clamp(260., 620.);
        self.details_hidden = l.hide_right;
        self.tools.prefs.notes_width = l.notes_width;
        self.notes = l.notes;
        self.stacked = l.stacked;
        self.split = l.ratio.clamp(0.24, 0.76);
        self.branches_closed = l.fold;
        self.tools.prefs.hide_left = l.hide_left;
    }
    pub(super) fn notes_width(&self, w: f32) -> f32 {
        if !self.notes {
            return 0.;
        }
        self.tools
            .prefs
            .notes_width
            .unwrap_or(300.)
            .clamp(220., (w - 610.).clamp(220., 620.))
    }
    pub(super) fn settings_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let input = self.tools.search.clone().unwrap();
        let q = input.read(cx).content.trim().to_lowercase();
        let section = self.tools.section;
        let mut nav = col()
            .h_full().w(px(226.))
            .flex_shrink_0()
            .bg(theme::color(BG))
            .p_4()
            .gap_2()
            .child(
                div()
                    .rounded_md()
                    .border_1()
                    .border_color(theme::color(LINE))
                    .child(input),
            );
        for (i, title) in ["外观", "窗口布局", "快捷键", "导入与导出"]
            .into_iter()
            .enumerate()
        {
            nav = nav.child(button(
                cx,
                ("pref-section", i),
                title,
                q.is_empty() && section == i,
                move |s, cx| {
                    s.tools.section = i;
                    s.tools.message.clear();
                    s.tools.recording = None;
                    if !s.tools.search.as_ref().unwrap().read(cx).content.is_empty() {
                        let q = input::new(cx, "搜索设置或快捷键");
                        cx.observe(&q, |s, _, cx| {
                            s.tools.recording = None;
                            cx.notify()
                        })
                        .detach();
                        s.tools.search = Some(q);
                    }
                },
            ));
        }
        let matches = |i: usize, words: &str| {
            if q.is_empty() {
                section == i
            } else {
                words.contains(&q)
            }
        };
        let mut page = col()
            .id("preferences")
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .px_8()
            .py_5()
            .gap_2()
            .child(
                row()
                    .justify_between()
                    .child(div().text_size(theme::font(7.)).child("设置"))
                    .child(button(
                        cx,
                        "return",
                        "返回工作区   Esc",
                        false,
                        |s, _| s.exit_settings(),
                    )),
            );
        let appearance = matches(
            0,
            "外观 主题 浅色 深色 跟随系统 配色 颜色 调色 暖黄 羊皮 奶油 字体大小 字号 文字 界面缩放 列表 密度 舒适 紧凑 宽松 theme dark light color palette font size",
        );
        let layout = matches(1, "窗口布局 保存 侧栏 面板 分屏 恢复默认 layout")
            || (!q.is_empty()
                && self
                    .tools
                    .prefs
                    .layouts
                    .iter()
                    .any(|(n, _)| n.to_lowercase().contains(&q)));
        if appearance {
            let mut modes = row().gap_2().child("界面主题");
            for (i, (mode, title)) in [
                (theme::Mode::Light, "浅色"),
                (theme::Mode::Dark, "深色"),
                (theme::Mode::System, "跟随系统"),
            ]
            .into_iter()
            .enumerate()
            {
                modes = modes.child(button(
                    cx,
                    ("theme", i),
                    title,
                    self.tools.prefs.theme == mode,
                    move |s, _| s.tools.prefs.theme = mode,
                ));
            }
            page = page
                .child(div().text_size(theme::font(4.)).child("外观"))
                .child(modes)
                .child(muted("主题仅影响软件界面，PDF 原文、译文和插图保留原色。"));
            let pal = self.tools.prefs.palette;
            let slot = self.tools.color_slot.min(4);
            let slot_val = match slot {
                0 => pal.sidebar,
                1 => pal.canvas,
                2 => pal.surface,
                3 => pal.line,
                _ => pal.accent,
            };
            let set_slot = |p: &mut theme::Palette, idx: usize, val: u32| match idx {
                0 => p.sidebar = val,
                1 => p.canvas = val,
                2 => p.surface = val,
                3 => p.line = val,
                _ => p.accent = val,
            };
            let mut preset_row = row().flex_wrap().gap_1p5().items_center().child(muted("快捷预设"));
            for (pi, (pname, preset)) in theme::Palette::PRESETS.iter().enumerate() {
                let active = pal == *preset;
                let p_copy = *preset;
                preset_row = preset_row.child(
                    row()
                        .id(("pal-preset", pi))
                        .h(px(30.))
                        .px_2p5()
                        .gap_1p5()
                        .rounded_lg()
                        .border_1()
                        .cursor_pointer()
                        .when(active, |d| {
                            d.bg(theme::navy())
                                .border_color(theme::navy())
                                .text_color(white())
                                .font_weight(FontWeight::MEDIUM)
                        })
                        .when(!active, |d| {
                            d.bg(theme::surface())
                                .border_color(theme::color(LINE))
                                .hover(|h| h.bg(theme::tool_bg()))
                        })
                        .child(
                            div()
                                .w(px(12.))
                                .h(px(12.))
                                .rounded_full()
                                .bg(rgb(p_copy.canvas))
                                .border_1()
                                .border_color(rgb(p_copy.line)),
                        )
                        .child(
                            div()
                                .w(px(12.))
                                .h(px(12.))
                                .rounded_full()
                                .bg(rgb(p_copy.accent)),
                        )
                        .child(div().text_size(theme::font(-1.)).child(*pname))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.tools.prefs.palette = p_copy;
                            s.tools.message = format!("已切换配色预设：{pname}");
                            cx.notify()
                        })),
                );
            }
            preset_row = preset_row.child(tool_button(
                cx,
                "pal-reset",
                "恢复默认",
                false,
                |s, _| {
                    s.tools.prefs.palette = theme::Palette::default();
                    s.tools.message = "已恢复默认暖黄羊皮配色".into();
                },
            ));
            let global_row = row()
                .flex_wrap()
                .gap_1p5()
                .items_center()
                .child(muted("整体微调"))
                .child(tool_button(cx, "pal-warmer", "整体更暖黄", false, |s, _| {
                    let p = &mut s.tools.prefs.palette;
                    p.sidebar = theme::nudge(p.sidebar, 2, 0, -6);
                    p.canvas = theme::nudge(p.canvas, 1, 0, -6);
                    p.surface = theme::nudge(p.surface, 0, -1, -4);
                    p.line = theme::nudge(p.line, 2, 0, -6);
                }))
                .child(tool_button(cx, "pal-cooler", "整体更素白", false, |s, _| {
                    let p = &mut s.tools.prefs.palette;
                    p.sidebar = theme::nudge(p.sidebar, -2, 0, 6);
                    p.canvas = theme::nudge(p.canvas, -1, 0, 6);
                    p.surface = theme::nudge(p.surface, 0, 1, 4);
                    p.line = theme::nudge(p.line, -2, 0, 6);
                }))
                .child(tool_button(cx, "pal-brighter", "整体更亮", false, |s, _| {
                    let p = &mut s.tools.prefs.palette;
                    p.sidebar = theme::nudge(p.sidebar, 4, 4, 4);
                    p.canvas = theme::nudge(p.canvas, 3, 3, 3);
                    p.surface = theme::nudge(p.surface, 2, 2, 2);
                    p.line = theme::nudge(p.line, 4, 4, 4);
                }))
                .child(tool_button(cx, "pal-darker", "整体更沉稳", false, |s, _| {
                    let p = &mut s.tools.prefs.palette;
                    p.sidebar = theme::nudge(p.sidebar, -4, -4, -4);
                    p.canvas = theme::nudge(p.canvas, -3, -3, -3);
                    p.surface = theme::nudge(p.surface, -2, -2, -2);
                    p.line = theme::nudge(p.line, -4, -4, -4);
                }));
            let slot_defs = [
                (0usize, "左栏与顶栏", pal.sidebar),
                (1, "主画布底色", pal.canvas),
                (2, "文献卡片面", pal.surface),
                (3, "边框与分割线", pal.line),
                (4, "强调色/选中卡", pal.accent),
            ];
            let mut slot_tabs = row().flex_wrap().gap_1p5();
            for (si, sname, sval) in slot_defs {
                let active = slot == si;
                slot_tabs = slot_tabs.child(
                    row()
                        .id(("pal-slot", si))
                        .h(px(30.))
                        .px_2p5()
                        .gap_1p5()
                        .rounded_lg()
                        .border_1()
                        .cursor_pointer()
                        .when(active, |d| {
                            d.bg(theme::pill_active())
                                .border_color(theme::navy())
                                .text_color(theme::color(ACC))
                                .font_weight(FontWeight::SEMIBOLD)
                                .shadow_xs()
                        })
                        .when(!active, |d| {
                            d.bg(theme::canvas_bg())
                                .border_color(theme::color(LINE))
                                .text_color(theme::color(SUB))
                                .hover(|h| h.bg(theme::tool_bg()))
                        })
                        .child(
                            div()
                                .w(px(12.))
                                .h(px(12.))
                                .rounded_full()
                                .bg(rgb(sval))
                                .border_1()
                                .border_color(theme::color(LINE)),
                        )
                        .child(div().text_size(theme::font(-1.)).child(sname))
                        .child(
                            div()
                                .text_size(theme::font(-2.))
                                .text_color(theme::color(SUB))
                                .child(theme::format_hex(sval)),
                        )
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.tools.color_slot = si;
                            if let Some(inp) = s.tools.color_hex.clone() {
                                let hex = theme::format_hex(sval);
                                inp.update(cx, |q, cx| q.replace_text_in_range(None, &hex, w, cx));
                            }
                            cx.notify()
                        })),
                );
            }
            let swatches: &[u32] = match slot {
                0 => &[0xf3ecdb, 0xf4e8cb, 0xf6ebd2, 0xf7eed8, 0xf5eadb, 0xefe7d3, 0xefece4, 0xeae2cc],
                1 => &[0xfaf5e8, 0xfcf4dd, 0xfdf5e2, 0xfbf2d6, 0xfdf6ec, 0xf8f3e3, 0xf8f6f0, 0xf6eedb],
                2 => &[0xfffdf8, 0xfffcf2, 0xfffdf4, 0xfffaf0, 0xfffef9, 0xfefbf0, 0xffffff, 0xfdf9ee],
                3 => &[0xe6dbc4, 0xe7d5b0, 0xe4d2ad, 0xe9d8c2, 0xdfd3ba, 0xe4dfd3, 0xd9cbb0, 0xeadcc0],
                _ => &[0x214875, 0x1f456e, 0x2b4c7e, 0x275a47, 0x355e4b, 0x6b4423, 0x5b3b63, 0x2f3e4e],
            };
            let mut swatch_row = row().flex_wrap().gap_1p5().items_center().child(muted("色豆快选"));
            for (wi, &sw) in swatches.iter().enumerate() {
                let chosen = slot_val == sw;
                swatch_row = swatch_row.child(
                    div()
                        .id(("pal-sw", wi))
                        .w(px(22.))
                        .h(px(22.))
                        .rounded_full()
                        .bg(rgb(sw))
                        .border_2()
                        .border_color(if chosen { theme::navy() } else { theme::color(LINE) })
                        .cursor_pointer()
                        .shadow_xs()
                        .on_click(cx.listener(move |s, _, w, cx| {
                            set_slot(&mut s.tools.prefs.palette, slot, sw);
                            if let Some(inp) = s.tools.color_hex.clone() {
                                let hex = theme::format_hex(sw);
                                inp.update(cx, |q, cx| q.replace_text_in_range(None, &hex, w, cx));
                            }
                            cx.notify()
                        })),
                );
            }
            let nudge_row = row()
                .flex_wrap()
                .gap_1()
                .items_center()
                .child(muted("单通道微调"))
                .child(tool_button(cx, "pal-s-warm", "更暖黄", false, move |s, _| {
                    let cur = match slot {
                        0 => s.tools.prefs.palette.sidebar,
                        1 => s.tools.prefs.palette.canvas,
                        2 => s.tools.prefs.palette.surface,
                        3 => s.tools.prefs.palette.line,
                        _ => s.tools.prefs.palette.accent,
                    };
                    set_slot(&mut s.tools.prefs.palette, slot, theme::nudge(cur, 2, 0, -6));
                }))
                .child(tool_button(cx, "pal-s-cool", "更清淡", false, move |s, _| {
                    let cur = match slot {
                        0 => s.tools.prefs.palette.sidebar,
                        1 => s.tools.prefs.palette.canvas,
                        2 => s.tools.prefs.palette.surface,
                        3 => s.tools.prefs.palette.line,
                        _ => s.tools.prefs.palette.accent,
                    };
                    set_slot(&mut s.tools.prefs.palette, slot, theme::nudge(cur, -2, 0, 6));
                }))
                .child(tool_button(cx, "pal-s-up", "更亮", false, move |s, _| {
                    let cur = match slot {
                        0 => s.tools.prefs.palette.sidebar,
                        1 => s.tools.prefs.palette.canvas,
                        2 => s.tools.prefs.palette.surface,
                        3 => s.tools.prefs.palette.line,
                        _ => s.tools.prefs.palette.accent,
                    };
                    set_slot(&mut s.tools.prefs.palette, slot, theme::nudge(cur, 4, 4, 4));
                }))
                .child(tool_button(cx, "pal-s-dn", "更暗", false, move |s, _| {
                    let cur = match slot {
                        0 => s.tools.prefs.palette.sidebar,
                        1 => s.tools.prefs.palette.canvas,
                        2 => s.tools.prefs.palette.surface,
                        3 => s.tools.prefs.palette.line,
                        _ => s.tools.prefs.palette.accent,
                    };
                    set_slot(&mut s.tools.prefs.palette, slot, theme::nudge(cur, -4, -4, -4));
                }))
                .child(tool_button(cx, "pal-r-p", "R+", false, move |s, _| {
                    let cur = match slot {
                        0 => s.tools.prefs.palette.sidebar,
                        1 => s.tools.prefs.palette.canvas,
                        2 => s.tools.prefs.palette.surface,
                        3 => s.tools.prefs.palette.line,
                        _ => s.tools.prefs.palette.accent,
                    };
                    set_slot(&mut s.tools.prefs.palette, slot, theme::nudge(cur, 5, 0, 0));
                }))
                .child(tool_button(cx, "pal-g-p", "G+", false, move |s, _| {
                    let cur = match slot {
                        0 => s.tools.prefs.palette.sidebar,
                        1 => s.tools.prefs.palette.canvas,
                        2 => s.tools.prefs.palette.surface,
                        3 => s.tools.prefs.palette.line,
                        _ => s.tools.prefs.palette.accent,
                    };
                    set_slot(&mut s.tools.prefs.palette, slot, theme::nudge(cur, 0, 5, 0));
                }))
                .child(tool_button(cx, "pal-b-m", "B-", false, move |s, _| {
                    let cur = match slot {
                        0 => s.tools.prefs.palette.sidebar,
                        1 => s.tools.prefs.palette.canvas,
                        2 => s.tools.prefs.palette.surface,
                        3 => s.tools.prefs.palette.line,
                        _ => s.tools.prefs.palette.accent,
                    };
                    set_slot(&mut s.tools.prefs.palette, slot, theme::nudge(cur, 0, 0, -5));
                }))
                .child(tool_button(cx, "pal-b-p", "B+", false, move |s, _| {
                    let cur = match slot {
                        0 => s.tools.prefs.palette.sidebar,
                        1 => s.tools.prefs.palette.canvas,
                        2 => s.tools.prefs.palette.surface,
                        3 => s.tools.prefs.palette.line,
                        _ => s.tools.prefs.palette.accent,
                    };
                    set_slot(&mut s.tools.prefs.palette, slot, theme::nudge(cur, 0, 0, 5));
                }));
            let hex_row = row()
                .gap_2()
                .items_center()
                .child(muted(format!("精确色号 ({})", theme::format_hex(slot_val))))
                .when_some(self.tools.color_hex.clone(), |d, inp| {
                    d.child(
                        div()
                            .w(px(130.))
                            .bg(theme::pill_active())
                            .border_1()
                            .border_color(theme::color(LINE))
                            .rounded_lg()
                            .overflow_hidden()
                            .child(inp),
                    )
                    .child(primary_button(cx, "pal-apply-hex", "应用色号", move |s, cx| {
                        if let Some(inp) = s.tools.color_hex.as_ref() {
                            let raw = inp.read(cx).content.to_string();
                            if let Some(v) = theme::parse_hex(&raw) {
                                set_slot(&mut s.tools.prefs.palette, slot, v);
                                s.tools.message = format!("已应用色号 {}", theme::format_hex(v));
                            } else {
                                s.tools.message = "请输入 6 位十六进制色号，例如 #FAF5E8".into();
                            }
                        }
                    }))
                });
            let live_preview = col()
                .w_full()
                .p_3()
                .gap_2()
                .rounded_xl()
                .bg(theme::canvas_bg())
                .border_1()
                .border_color(theme::color(LINE))
                .child(
                    col()
                        .px_3()
                        .py_2()
                        .rounded_lg()
                        .bg(theme::navy())
                        .text_color(white())
                        .gap_1()
                        .child(
                            div()
                                .text_size(theme::font(0.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Neural dynamics of cortical microcircuits (选中卡片预览)"),
                        )
                        .child(
                            div()
                                .text_size(theme::font(-2.))
                                .text_color(rgb(0xc8d9ec))
                                .child("Chen et al. · 2024 · Nature Neuroscience"),
                        ),
                )
                .child(
                    col()
                        .px_3()
                        .py_2()
                        .rounded_lg()
                        .bg(theme::surface())
                        .border_1()
                        .border_color(theme::color(LINE))
                        .gap_1()
                        .child(
                            div()
                                .text_size(theme::font(0.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Synaptic plasticity during memory consolidation (普通卡片预览)"),
                        )
                        .child(muted("Henderson & Arisaka · 2023 · Neuron")),
                );
            page = page.child(
                col()
                    .w_full()
                    .bg(theme::surface())
                    .rounded_xl()
                    .border_1()
                    .border_color(theme::color(LINE))
                    .shadow_xs()
                    .p_4()
                    .gap_3()
                    .child(
                        row()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(theme::font(1.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("浅色配色与暖度手调"),
                            )
                            .child(muted("修改实时生效并自动保存")),
                    )
                    .child(preset_row)
                    .child(global_row)
                    .child(slot_tabs)
                    .child(swatch_row)
                    .child(nudge_row)
                    .child(hex_row)
                    .child(live_preview),
            );
            let size = self.tools.prefs.font_size.unwrap_or(theme::DEFAULT_FONT);
            let mut sizes = row().gap_1().child(div().mr_2().child("界面字号"));
            for n in theme::FONT_RANGE {
                sizes = sizes.child(button(
                    cx,
                    ("font-size", n as usize),
                    n.to_string(),
                    size == n,
                    move |s, _| {
                        s.tools.prefs.font_size = Some(n);
                    },
                ));
            }
            let note_size = self.tools.prefs.note_font_size.unwrap_or(14);
            let mut note_sizes = row().gap_1().flex_wrap().child(div().mr_2().child("笔记字号"));
            for n in [12u8, 13, 14, 15, 16, 18, 20, 22] {
                note_sizes = note_sizes.child(button(
                    cx,
                    ("note-font-size", n as usize),
                    n.to_string(),
                    note_size == n,
                    move |s, _| {
                        s.tools.prefs.note_font_size = Some(n);
                    },
                ));
            }
            page = page
                .child(
                    sizes.child(button(cx, "font-reset", "恢复默认", false, |s, _| {
                        s.tools.prefs.font_size = None
                    })),
                )
                .child(muted("即时生效，仅调整软件界面文字。PDF 缩放保持不变。"))
                .child(
                    note_sizes.child(button(cx, "note-font-reset", "恢复默认", false, |s, _| {
                        s.tools.prefs.note_font_size = None
                    })),
                )
                .child(muted("即时生效，独立调整右栏 Markdown 笔记正文与源码字号。"))
                .child(
                    col()
                        .flex_shrink_0()
                        .bg(theme::color(BG))
                        .rounded_md()
                        .px_4()
                        .py_3()
                        .gap_1()
                        .child(
                            div()
                                .text_size(theme::font(1.5))
                                .font_weight(FontWeight::MEDIUM)
                                .child("Decoding Speech From Neural Signals"),
                        )
                        .child("研究专题　脑机接口")
                        .child(muted("阅读中　 ·　24 页　 ·　字号预览")),
                );
            let mut density = row().gap_2().child("文献列表密度");
            for (i, label) in ["舒适", "紧凑", "宽松"].iter().enumerate() {
                density = density.child(button(
                    cx,
                    ("density", i),
                    *label,
                    self.tools.prefs.density == i,
                    move |s, _| s.tools.prefs.density = i,
                ))
            }
            page = page.child(density);
            let hist_on = self.tools.prefs.note_history_enabled;
            let mut hist_row = row()
                .gap_2()
                .child("笔记版本历史")
                .child(button(cx, "hist-on", "开启", hist_on, |s, _| {
                    s.tools.prefs.note_history_enabled = true;
                }))
                .child(button(cx, "hist-off", "关闭", !hist_on, |s, _| {
                    s.tools.prefs.note_history_enabled = false;
                }));
            if hist_on {
                for v in [3usize, 5, 10] {
                    hist_row = hist_row.child(button(
                        cx,
                        ("hist-ver", v),
                        format!("{v}版"),
                        self.tools.prefs.note_history_max_versions == v,
                        move |s, _| s.tools.prefs.note_history_max_versions = v,
                    ));
                }
                for m in [5u64, 10, 30] {
                    hist_row = hist_row.child(button(
                        cx,
                        ("hist-int", m as usize),
                        format!("{m}分"),
                        self.tools.prefs.note_history_interval_mins == m,
                        move |s, _| s.tools.prefs.note_history_interval_mins = m,
                    ));
                }
                for mb in [100u64, 200, 500] {
                    hist_row = hist_row.child(button(
                        cx,
                        ("hist-mb", mb as usize),
                        format!("{mb}MB"),
                        self.tools.prefs.note_history_max_mb == mb,
                        move |s, _| s.tools.prefs.note_history_max_mb = mb,
                    ));
                }
            }
            let mut tr_eng_row = row().gap_2().flex_wrap().child("划句翻译引擎（5词+）");
            for eng in [
                translate::TranslateEngine::Offline,
                translate::TranslateEngine::OpenAI,
                translate::TranslateEngine::Codex,
            ] {
                tr_eng_row = tr_eng_row.child(button(
                    cx,
                    ("pref-tr-eng", eng as usize),
                    eng.label(),
                    self.tools.prefs.translate_engine == eng,
                    move |s, _| s.tools.prefs.translate_engine = eng,
                ));
            }
            let mut tr_mdl_row = row().gap_2().flex_wrap().items_center().child("全文翻译 AI 引擎与模型");
            for feng in [
                translate::FullTranslateEngine::OpenAI,
                translate::FullTranslateEngine::Codex,
            ] {
                tr_mdl_row = tr_mdl_row.child(button(
                    cx,
                    ("pref-tr-full-eng", feng as usize),
                    feng.label(),
                    self.tools.prefs.full_translate_engine == feng,
                    move |s, _| {
                        s.tools.prefs.full_translate_engine = feng;
                        s.tools.tr_model_menu_open = false;
                    },
                ));
            }
            let (tr_prov, tr_mdl) = self.resolve_full_translate_provider_and_model();
            let tr_mdl_label = tr_prov
                .models
                .iter()
                .find(|m| m.id == tr_mdl)
                .map(|m| m.display_name().to_owned())
                .unwrap_or_else(|| tr_mdl.clone());
            let tr_open = self.tools.tr_model_menu_open;
            tr_mdl_row = tr_mdl_row.child(
                row()
                    .id("pref-tr-mdl-dropdown")
                    .px_3()
                    .h(px(30.))
                    .gap_2()
                    .items_center()
                    .rounded_md()
                    .cursor_pointer()
                    .border_1()
                    .border_color(if tr_open {
                        theme::color(ACC)
                    } else {
                        theme::color(LINE)
                    })
                    .bg(theme::surface())
                    .hover(|d| d.bg(theme::color(SOFT)))
                    .child(div().text_size(theme::font(-1.)).child(tr_mdl_label))
                    .child(muted(if tr_open { "▴" } else { "▾" }))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.tools.tr_model_menu_open = !s.tools.tr_model_menu_open;
                        s.tools.ai_model_menu_open = false;
                        cx.notify();
                    })),
            );
            if self.tools.prefs.full_translate_engine == translate::FullTranslateEngine::OpenAI {
                let th_off = self.tools.prefs.openai_thinking_disabled;
                tr_mdl_row = tr_mdl_row.child(button(
                    cx,
                    "pref-tr-thinking",
                    if th_off {
                        "深度思考：已关闭（推荐）"
                    } else {
                        "深度思考：不干预"
                    },
                    th_off,
                    |s, _| {
                        s.tools.prefs.openai_thinking_disabled =
                            !s.tools.prefs.openai_thinking_disabled;
                    },
                ));
            }
            let mut tr_mdl_block = col().gap_1().child(tr_mdl_row);
            if tr_open {
                let mut list = col()
                    .id("pref-tr-mdl-scroll")
                    .max_w(px(380.))
                    .max_h(px(210.))
                    .overflow_y_scroll()
                    .p_1()
                    .gap_0p5()
                    .rounded_md()
                    .bg(theme::surface())
                    .border_1()
                    .border_color(theme::color(LINE))
                    .shadow_sm();
                for (mi, mdl) in tr_prov.models.iter().enumerate() {
                    let active = tr_mdl == mdl.id;
                    let m_id = mdl.id.clone();
                    let p_id = tr_prov.id.clone();
                    list = list.child(
                        row()
                            .id(("pref-tr-mdl-opt", mi))
                            .px_2()
                            .py_1()
                            .gap_2()
                            .items_center()
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(if active { theme::color(SOFT) } else { theme::surface() })
                            .hover(|d| d.bg(theme::color(SOFT)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(theme::font(-1.))
                                    .text_color(if active {
                                        theme::color(ACC)
                                    } else {
                                        theme::color(INK)
                                    })
                                    .child(mdl.display_name().to_owned()),
                            )
                            .when(active, |d| {
                                d.child(div().text_color(theme::color(ACC)).child("✓"))
                            })
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.tools.prefs.translate_provider_id = p_id.clone();
                                s.tools.prefs.translate_model = m_id.clone();
                                s.tools.tr_model_menu_open = false;
                                cx.notify();
                            })),
                    );
                }
                tr_mdl_block = tr_mdl_block.child(list);
            }
            let mut tr_out_row = row().gap_2().flex_wrap().child("全文翻译默认输出");
            for out_m in [
                translate::FullTranslateOutput::Mono,
                translate::FullTranslateOutput::Dual,
                translate::FullTranslateOutput::Both,
            ] {
                tr_out_row = tr_out_row.child(button(
                    cx,
                    ("pref-tr-out", out_m as usize),
                    out_m.label(),
                    self.tools.prefs.full_translate_output == out_m,
                    move |s, _| s.tools.prefs.full_translate_output = out_m,
                ));
            }
            let keep_bak = self.tools.prefs.full_translate_keep_backup;
            tr_out_row = tr_out_row
                .child(button(cx, "pref-tr-bak-on", "留1版备份", keep_bak, |s, _| {
                    s.tools.prefs.full_translate_keep_backup = true;
                }))
                .child(button(cx, "pref-tr-bak-off", "关闭备份", !keep_bak, |s, _| {
                    s.tools.prefs.full_translate_keep_backup = false;
                }));
            let (active_prov, cur_ai_mdl) = self.resolve_active_ai_target();
            let mut ai_prov_row = row().gap_2().flex_wrap().child("AI 接口服务");
            for (pi, prov) in self.ai.models_config.providers.iter().enumerate() {
                let pid = prov.id.clone();
                let first_mdl = prov
                    .models
                    .first()
                    .map(|m| m.id.clone())
                    .unwrap_or_default();
                let prov_models: Vec<String> = prov.models.iter().map(|m| m.id.clone()).collect();
                ai_prov_row = ai_prov_row.child(button(
                    cx,
                    ("pref-ai-prov", pi),
                    prov.name.clone(),
                    active_prov.id == prov.id,
                    move |s, _| {
                        s.tools.prefs.ai_provider_id = pid.clone();
                        if !prov_models.iter().any(|m| m == &s.tools.prefs.ai_model) {
                            s.tools.prefs.ai_model = first_mdl.clone();
                        }
                        s.tools.ai_model_menu_open = false;
                    },
                ));
            }
            let cur_ai_label = active_prov
                .models
                .iter()
                .find(|m| m.id == cur_ai_mdl)
                .map(|m| m.display_name().to_owned())
                .unwrap_or_else(|| cur_ai_mdl.clone());
            let ai_open = self.tools.ai_model_menu_open;
            let ai_mdl_row = row()
                .gap_2()
                .flex_wrap()
                .items_center()
                .child("默认 AI 模型")
                .child(
                    row()
                        .id("pref-ai-mdl-dropdown")
                        .px_3()
                        .h(px(30.))
                        .gap_2()
                        .items_center()
                        .rounded_md()
                        .cursor_pointer()
                        .border_1()
                        .border_color(if ai_open {
                            theme::color(ACC)
                        } else {
                            theme::color(LINE)
                        })
                        .bg(theme::surface())
                        .hover(|d| d.bg(theme::color(SOFT)))
                        .child(div().text_size(theme::font(-1.)).child(cur_ai_label))
                        .child(muted(if ai_open { "▴" } else { "▾" }))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.tools.ai_model_menu_open = !s.tools.ai_model_menu_open;
                            s.tools.tr_model_menu_open = false;
                            cx.notify();
                        })),
                );
            let mut ai_mdl_block = col().gap_1().child(ai_mdl_row);
            if ai_open {
                let mut list = col()
                    .id("pref-ai-mdl-scroll")
                    .max_w(px(380.))
                    .max_h(px(210.))
                    .overflow_y_scroll()
                    .p_1()
                    .gap_0p5()
                    .rounded_md()
                    .bg(theme::surface())
                    .border_1()
                    .border_color(theme::color(LINE))
                    .shadow_sm();
                for (mi, mdl) in active_prov.models.iter().enumerate() {
                    let active = cur_ai_mdl == mdl.id;
                    let m_id = mdl.id.clone();
                    list = list.child(
                        row()
                            .id(("pref-ai-mdl-opt", mi))
                            .px_2()
                            .py_1()
                            .gap_2()
                            .items_center()
                            .rounded_sm()
                            .cursor_pointer()
                            .bg(if active { theme::color(SOFT) } else { theme::surface() })
                            .hover(|d| d.bg(theme::color(SOFT)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(theme::font(-1.))
                                    .text_color(if active {
                                        theme::color(ACC)
                                    } else {
                                        theme::color(INK)
                                    })
                                    .child(mdl.display_name().to_owned()),
                            )
                            .when(active, |d| {
                                d.child(div().text_color(theme::color(ACC)).child("✓"))
                            })
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.tools.prefs.ai_model = m_id.clone();
                                s.tools.ai_model_menu_open = false;
                                cx.notify();
                            })),
                    );
                }
                ai_mdl_block = ai_mdl_block.child(list);
            }
            let ai_cfg_row = row()
                .gap_2()
                .flex_wrap()
                .child("API 与模型配置")
                .child(button(cx, "pref-api-inapp", "软件内填写 API / 模型", true, |s, cx| {
                    s.open_translate_api_modal(cx);
                }))
                .child(button(cx, "pref-ai-edit-json", "打开 ai-models.json", false, |s, _| {
                    let p = ai::open_models_config_in_editor();
                    s.tools.message = format!("已打开 {}", p.display());
                }))
                .child(button(cx, "pref-ai-edit-auth", "打开 auth.json", false, |s, _| {
                    let p = ai::open_auth_config_in_editor();
                    s.tools.message = format!("已打开 {}", p.display());
                }))
                .child(button(cx, "pref-ai-reload-json", "重新加载 JSON", false, |s, _| {
                    match s.reload_ai_models_config() {
                        Ok(m) | Err(m) => s.tools.message = m,
                    }
                }));
            let mut ai_reas_row = row().gap_2().flex_wrap().child("默认推理强度");
            for r in [
                ai::ReasoningEffort::Low,
                ai::ReasoningEffort::Medium,
                ai::ReasoningEffort::High,
            ] {
                ai_reas_row = ai_reas_row.child(button(
                    cx,
                    ("pref-ai-reas", r as usize),
                    r.label(),
                    self.tools.prefs.ai_reasoning == r,
                    move |s, _| s.tools.prefs.ai_reasoning = r,
                ));
            }
            for b in [16_000usize, 32_000, 64_000, 128_000] {
                ai_reas_row = ai_reas_row.child(button(
                    cx,
                    ("pref-ai-bud", b),
                    format!("{}k", b / 1000),
                    self.tools.prefs.ai_context_budget == b,
                    move |s, _| s.tools.prefs.ai_context_budget = b,
                ));
            }
            let (_, auto_babel_msg) = translate::detect_babeldoc_summary(&self.tools.prefs.babeldoc_path);
            let babel_msg = if self.tools.babeldoc_status.is_empty() {
                auto_babel_msg
            } else {
                self.tools.babeldoc_status.clone()
            };
            let has_custom_babel = !self.tools.prefs.babeldoc_path.trim().is_empty();
            let babel_row = row()
                .gap_2()
                .flex_wrap()
                .items_center()
                .child("BabelDOC 引擎")
                .child(button(cx, "pref-babel-detect", "检测翻译引擎", false, |s, _| {
                    let (_, msg) = translate::detect_babeldoc_summary(&s.tools.prefs.babeldoc_path);
                    s.tools.babeldoc_status = msg.clone();
                    s.tools.message = format!("翻译引擎检测完成：{msg}");
                }))
                .child(button(cx, "pref-babel-pick", "手动指定路径…", false, |s, cx| {
                    s.tools.babeldoc_status.clear();
                    s.prompt_babeldoc_path(cx);
                }))
                .when(has_custom_babel, |d| {
                    d.child(button(cx, "pref-babel-reset", "恢复自动检测", false, |s, _| {
                        s.tools.prefs.babeldoc_path.clear();
                        s.tools.babeldoc_status.clear();
                        let (_, msg) = translate::detect_babeldoc_summary("");
                        s.tools.message = format!("已恢复自动检测 · {msg}");
                    }))
                });
            let lib_root = library::root();
            let has_custom_lib = library::custom_root().is_some();
            let env_locked_lib = std::env::var_os("PAPERSHELF_HOME").is_some();
            let lib_badge = if env_locked_lib {
                "环境变量 PAPERSHELF_HOME"
            } else if has_custom_lib {
                "自定义路径"
            } else {
                "默认相对路径 ./PaperShelf"
            };
            let lib_row = row()
                .gap_2()
                .flex_wrap()
                .items_center()
                .child("论文库存储路径")
                .child(button(cx, "pref-lib-pick", "更改目录…", true, |s, cx| {
                    s.prompt_library_root(cx);
                }))
                .child(button(cx, "pref-lib-open", "打开目录", false, |s, _| {
                    let dir = library::root();
                    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                    s.tools.message = format!("已打开论文库目录：{}", dir.display());
                }))
                .when(has_custom_lib && !env_locked_lib, |d| {
                    d.child(button(
                        cx,
                        "pref-lib-reset",
                        "恢复默认 (./PaperShelf)",
                        false,
                        |s, cx| match library::set_custom_root(None) {
                            Ok(active) => {
                                s.reload_library();
                                s.tools.message =
                                    format!("已恢复默认论文库目录：{}", active.display());
                                cx.notify();
                            }
                            Err(e) => {
                                s.tools.message = format!("恢复默认目录失败：{e}");
                            }
                        },
                    ))
                });
            let lib_hint = format!("当前（{lib_badge}）：{}（新电脑空目录首次启动自动初始化空库）", lib_root.display());
            page = page
                .child(lib_row)
                .child(muted(lib_hint))
                .child(hist_row)
                .child(muted("默认保留 5 个有效版本、最小间隔 10 分钟、上限 200MB，可随时关闭。"))
                .child(tr_eng_row)
                .child(tr_mdl_block)
                .child(tr_out_row)
                .child(babel_row)
                .child(muted(babel_msg))
                .child(muted("1–4 词优先查术语库与本地 ECDICT 词典，离线阅读不启动外部推理；API Key 仅存于本地 auth.json。"))
                .child(ai_prov_row)
                .child(ai_mdl_block)
                .child(ai_cfg_row)
                .child(ai_reas_row)
                .child(muted("可直接编辑 ai-models.json 添加任意 OpenAI 兼容接口或自定义模型，保存后点 AI 模型下拉自动热重载；密钥推荐写在 auth.json 并通过 api_key_ref 引用。"))
                .child(
                    row()
                        .gap_2()
                        .flex_wrap()
                        .child("元数据与分级")
                        .child(button(
                            cx,
                            "pref-meta-online",
                            if self.tools.prefs.metadata_online_enabled {
                                "联网查询：开"
                            } else {
                                "联网查询：关（纯离线）"
                            },
                            self.tools.prefs.metadata_online_enabled,
                            |s, _| {
                                s.tools.prefs.metadata_online_enabled =
                                    !s.tools.prefs.metadata_online_enabled;
                            },
                        ))
                        .child(button(
                            cx,
                            "pref-meta-cite-m",
                            if self.tools.prefs.metadata_citation_monthly {
                                "引用数：按月提醒"
                            } else {
                                "引用数：仅手动"
                            },
                            self.tools.prefs.metadata_citation_monthly,
                            |s, _| {
                                s.tools.prefs.metadata_citation_monthly =
                                    !s.tools.prefs.metadata_citation_monthly;
                            },
                        ))
                        .child(button(
                            cx,
                            "pref-rank-yr",
                            format!("分级年份：{}", self.tools.prefs.ranking_year_mode.label()),
                            false,
                            |s, _| {
                                s.tools.prefs.ranking_year_mode =
                                    match s.tools.prefs.ranking_year_mode {
                                        metadata::RankingYearMode::Latest => {
                                            metadata::RankingYearMode::PublicationYear
                                        }
                                        metadata::RankingYearMode::PublicationYear => {
                                            metadata::RankingYearMode::Latest
                                        }
                                    };
                                s.meta
                                    .rebuild_hits_cache(s.tools.prefs.ranking_year_mode);
                            },
                        )),
                );
        }
        if layout {
            page = page
                .child(muted(
                    "保存侧栏、详情宽度、分屏方向和比例。同名保存会更新原布局。",
                ))
                .child(
                    row()
                        .gap_2()
                        .child("窗口布局")
                        .child(
                            div()
                                .w(px(240.))
                                .border_1()
                                .border_color(theme::color(LINE))
                                .rounded_md()
                                .child(self.tools.name.clone().unwrap()),
                        )
                        .child(button(
                            cx,
                            "save-layout",
                            "保存或更新",
                            true,
                            |s, cx| s.save_layout(cx),
                        ))
                        .child(button(
                            cx,
                            "reset-layout",
                            "恢复默认布局",
                            false,
                            |s, _| {
                                s.reset_layout();
                                s.exit_settings()
                            },
                        )),
                );
            for (i, (n, _)) in self.tools.prefs.layouts.iter().enumerate() {
                page = page.child(
                    row()
                        .gap_2()
                        .child(n.clone())
                        .child(button(
                            cx,
                            ("load-layout", i),
                            "应用",
                            true,
                            move |s, _| s.apply_layout(i),
                        ))
                        .child(button(
                            cx,
                            ("del-layout", i),
                            "移除",
                            false,
                            move |s, _| {
                                s.tools.prefs.layouts.remove(i);
                            },
                        )),
                )
            }
        }
        let transfer = matches(3, "导入与导出 迁移 备份 恢复 便携 配置 偏好设置 健康检查 体检 缺损 扫描 浏览器 采集 zotero connector 23119 json import export backup restore health");
        if transfer {
            let conn_on = self.connector.bound_addr.is_some();
            let conn_card = col()
                .w_full()
                .bg(theme::surface())
                .rounded_xl()
                .border_1()
                .border_color(theme::color(LINE))
                .shadow_xs()
                .p_4()
                .gap_2p5()
                .child(
                    row()
                        .justify_between()
                        .child(
                            div()
                                .text_size(theme::font(2.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("浏览器一键采集（Zotero Connector 兼容）"),
                        )
                        .child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_full()
                                .bg(if conn_on {
                                    theme::status_pill("read", false).0
                                } else {
                                    theme::status_pill("unread", false).0
                                })
                                .text_color(if conn_on {
                                    theme::status_pill("read", false).1
                                } else {
                                    theme::status_pill("unread", false).1
                                })
                                .text_size(theme::font(-2.))
                                .child(format!(
                                    "{} · 本次已收 {} 篇",
                                    self.connector.status_text,
                                    self.connector.imported_count()
                                )),
                        ),
                )
                .child(muted(
                    "只需在 Edge / Chrome 安装免费的 Zotero Connector 浏览器扩展（无需安装或打开 Zotero 桌面端），在 arXiv、Nature、IEEE、ScienceDirect、知网等论文页点击扩展图标，即可直接推送 PDF（含校园网权限）、元数据与所选专题到 PaperShelf。",
                ))
                .child(
                    row()
                        .gap_2()
                        .child(if conn_on {
                            tool_button(cx, "conn-toggle", "关闭监听", false, |s, _| {
                                s.tools.prefs.connector_enabled = false;
                                s.connector.stop();
                            })
                        } else {
                            primary_button(cx, "conn-toggle", "开启监听 (23119)", |s, _| {
                                s.tools.prefs.connector_enabled = true;
                                s.connector.restart(&format!("127.0.0.1:{}", connector::DEFAULT_PORT));
                            })
                        })
                        .child(tool_button(cx, "conn-restart", "重新监听", false, |s, _| {
                            s.tools.prefs.connector_enabled = true;
                            s.connector.sync_topics(&s.topics);
                            s.connector.restart(&format!("127.0.0.1:{}", connector::DEFAULT_PORT));
                        })),
                );
            page = page
                .child(conn_card)
                .child(self.transfer_panel(cx))
                .child(self.health_check_panel(cx))
                .child(
                    col()
                        .mt_4()
                        .p_3()
                        .gap_2()
                        .rounded_md()
                        .bg(theme::color(BG))
                        .border_1()
                        .border_color(theme::color(LINE))
                        .child(
                            div()
                                .text_size(theme::font(2.))
                                .font_weight(FontWeight::MEDIUM)
                                .child("迁移与备份（手动增量 · 恢复校验）"),
                        )
                        .child(muted("覆盖正文、笔记、批注、附件、元数据、术语、会话、技能、专题与偏好（译文可选），自动排除密钥、索引、模型与缓存；默认保留 4 个恢复点并保护最后一个。")).child(
                            row().gap_2().child(button(
                                cx,
                                "pref-open-backup",
                                "打开迁移与备份",
                                true,
                                |s, cx| s.open_backup_modal(cx),
                            )),
                        ),
                );
        }
        let ids: Vec<_> = CMDS
            .iter()
            .enumerate()
            .filter(|(i, c)| {
                matches(
                    2,
                    &format!("快捷键 {} {} {}", c.1, c.2, self.binding(*i).to_lowercase()),
                )
            })
            .collect();
        if !transfer && !appearance && !layout && ids.is_empty() {
            page = page.child(muted("没有匹配的设置"))
        }
        if !ids.is_empty() {
            page = page
                .child(div().mt_4().text_size(theme::font(4.)).child("快捷键"))
                .child(muted(
                    "点击组合键后按 Ctrl 加字母或符号，可加 Shift 或 Alt。Esc 取消录制。",
                ));
            for (i, c) in ids {
                let value = self.binding(i);
                let recording = self.tools.recording == Some(i);
                page = page.child(
                    row()
                        .flex_shrink_0()
                        .gap_3()
                        .border_b_1()
                        .border_color(theme::color(LINE))
                        .child(div().w(px(230.)).child(c.1))
                        .child(button(
                            cx,
                            ("record", i),
                            if recording {
                                "请按组合键…".to_owned()
                            } else if value.is_empty() {
                                "未设置".into()
                            } else {
                                value
                            },
                            recording,
                            move |s, _| {
                                s.tools.recording = Some(i);
                                s.tools.message = "正在录制，按 Esc 取消".into()
                            },
                        ))
                        .when(self.tools.prefs.keys.contains_key(c.0), |d| {
                            d.child(button(
                                cx,
                                ("reset-key", i),
                                "恢复默认",
                                false,
                                move |s, _| {
                                    s.tools.prefs.keys.remove(c.0);
                                    s.tools.recording = None;
                                    s.tools.message.clear()
                                },
                            ))
                        }),
                );
            }
        }
        row()
            .flex_1()
            .min_h_0()
            .child(nav)
            .child(page.h_full())
            .into_any_element()
    }

    pub(super) fn run_library_health_check(&mut self) {
        let papers_dir = library::root().join("论文");
        let entries: Vec<(String, PathBuf, String, String, Vec<String>)> = self
            .papers
            .iter()
            .map(|p| {
                (
                    p.title.clone(),
                    p.folder.clone(),
                    p.file.clone(),
                    p.note_file.clone(),
                    p.topics.clone(),
                )
            })
            .collect();
        let report = scan_library_health(&papers_dir, &entries);
        self.tools.message = if report.is_healthy() {
            format!("资料库健康检查通过（共 {} 篇文献，无缺损或不一致）", report.total_papers)
        } else {
            format!(
                "体检完成：缺原文 {} 篇 · 缺笔记 {} 篇 · 缺资料信息 {} 篇 · 专题字段差异 {} 篇 · 未登记目录 {} 个",
                report.missing_pdfs.len(),
                report.missing_notes.len(),
                report.missing_info_json.len(),
                report.topic_mismatches.len(),
                report.orphan_folders.len(),
            )
        };
        self.tools.health_report = Some(report);
    }

    fn health_check_panel(&self, cx: &mut Context<Self>) -> Div {
        let mut card = col()
            .mt_4()
            .p_3()
            .gap_2()
            .rounded_md()
            .bg(theme::color(BG))
            .border_1()
            .border_color(theme::color(LINE))
            .child(
                row()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(theme::font(2.))
                            .font_weight(FontWeight::MEDIUM)
                            .child("资料库健康检查（只读扫描）"),
                    )
                    .child(button(
                        cx,
                        "pref-run-health-check",
                        if self.tools.health_report.is_some() {
                            "重新扫描全库"
                        } else {
                            "立即体检扫描"
                        },
                        true,
                        |s, _| s.run_library_health_check(),
                    )),
            )
            .child(muted(
                "只读扫描全库原文 PDF、Markdown 笔记、资料信息.json 完整性、专题字段一致性及孤立残留目录，不会自动改动任何文件。",
            ));

        if let Some(rep) = &self.tools.health_report {
            if rep.is_healthy() {
                card = card.child(
                    div()
                        .p_2()
                        .px_3()
                        .rounded_md()
                        .bg(rgb(0xecfdf5))
                        .border_1()
                        .border_color(rgb(0xa7f3d0))
                        .text_size(theme::font(-1.))
                        .text_color(rgb(0x065f46))
                        .child(format!(
                            "✓ 全部 {} 篇文献原文、笔记、元数据与目录均完好一致。",
                            rep.total_papers
                        )),
                );
            } else {
                let mut detail = col()
                    .p_2()
                    .px_3()
                    .gap_1p5()
                    .rounded_md()
                    .bg(theme::surface())
                    .border_1()
                    .border_color(theme::color(LINE));
                let add_group = |mut box_col: Div, label: &str, items: &[String]| -> Div {
                    if items.is_empty() {
                        return box_col;
                    }
                    let preview = items
                        .iter()
                        .take(5)
                        .map(|s| short(s, 48))
                        .collect::<Vec<_>>()
                        .join("；");
                    let tail = if items.len() > 5 {
                        format!(" 等共 {} 项", items.len())
                    } else {
                        String::new()
                    };
                    box_col = box_col.child(
                        div()
                            .text_size(theme::font(-1.))
                            .child(format!("• {label}（{}）：{preview}{tail}", items.len())),
                    );
                    box_col
                };
                detail = add_group(detail, "缺失原文 PDF（可在书架右键重连）", &rep.missing_pdfs);
                detail = add_group(detail, "缺失 Markdown 笔记", &rep.missing_notes);
                detail = add_group(detail, "缺失 资料信息.json", &rep.missing_info_json);
                detail = add_group(detail, "资料信息.json 与数据库专题不一致", &rep.topic_mismatches);
                detail = add_group(detail, "未登记进数据库的孤立目录", &rep.orphan_folders);
                card = card.child(detail);
            }
        }
        card
    }

    pub(crate) fn prompt_library_root(&mut self, cx: &mut Context<Self>) {
        if std::env::var_os("PAPERSHELF_HOME").is_some() {
            self.tools.message =
                "当前启动由环境变量 PAPERSHELF_HOME 锁定，请移除该环境变量后再切换目录".into();
            return;
        }
        let f = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("选择论文库存储目录（空目录将自动初始化）".into()),
        });
        cx.spawn(async move |this, cx| {
            let Some(path) = (match f.await {
                Ok(Ok(Some(mut paths))) if !paths.is_empty() => Some(paths.remove(0)),
                _ => None,
            }) else {
                return;
            };
            let _ = this.update(cx, |s, cx| {
                match library::set_custom_root(Some(path)) {
                    Ok(active) => {
                        s.reload_library();
                        s.tools.message = format!("已切换论文库目录：{}", active.display());
                    }
                    Err(e) => {
                        s.tools.message = format!("切换论文库目录失败：{e}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

pub fn scan_library_health(
    papers_dir: &std::path::Path,
    entries: &[(String, PathBuf, String, String, Vec<String>)],
) -> HealthReport {
    let mut rep = HealthReport {
        total_papers: entries.len(),
        ..Default::default()
    };
    let mut known_folders = HashSet::new();

    for (title, folder, pdf_file, note_file, db_topics) in entries {
        if let Some(fname) = folder.file_name().and_then(|s| s.to_str()) {
            known_folders.insert(fname.to_lowercase());
        }
        let pdf_ok = !pdf_file.trim().is_empty() && folder.join(pdf_file).is_file();
        if !pdf_ok {
            rep.missing_pdfs.push(title.clone());
        }
        let has_note = if !note_file.trim().is_empty() && folder.join(note_file).is_file() {
            true
        } else {
            std::fs::read_dir(folder)
                .ok()
                .into_iter()
                .flatten()
                .flatten()
                .any(|e| {
                    e.path().is_file()
                        && e.path()
                            .extension()
                            .and_then(|x| x.to_str())
                            .is_some_and(|x| x.eq_ignore_ascii_case("md"))
                })
        };
        if !has_note {
            rep.missing_notes.push(title.clone());
        }
        let info_path = folder.join("资料信息.json");
        if !info_path.is_file() {
            rep.missing_info_json.push(title.clone());
        } else if let Ok(bytes) = std::fs::read(&info_path) {
            if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                if let Some(arr) = val.get("topics").and_then(|t| t.as_array()) {
                    let mut j_topics: Vec<String> = arr
                        .iter()
                        .filter_map(|v| v.as_str().map(|s| s.trim().to_owned()))
                        .filter(|s| !s.is_empty())
                        .collect();
                    let mut d_topics: Vec<String> = db_topics
                        .iter()
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .collect();
                    j_topics.sort();
                    j_topics.dedup();
                    d_topics.sort();
                    d_topics.dedup();
                    if j_topics != d_topics {
                        rep.topic_mismatches.push(title.clone());
                    }
                }
            }
        }
    }

    if let Ok(rd) = std::fs::read_dir(papers_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if name.starts_with('.') || name == "已保留文件" {
                continue;
            }
            if !known_folders.contains(&name.to_lowercase()) {
                rep.orphan_folders.push(name.to_owned());
            }
        }
    }
    rep.orphan_folders.sort();
    rep
}

#[cfg(test)]
mod tests {
    use super::scan_library_health;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn scan_library_health_detects_missing_files_topic_mismatch_and_orphans() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("ps-health-{}-{nanos}", std::process::id()));
        let papers_dir = root.join("论文");
        let p_ok = papers_dir.join("GoodPaper");
        let p_bad = papers_dir.join("BrokenPaper");
        let p_orphan = papers_dir.join("UnregisteredFolder");
        fs::create_dir_all(&p_ok).unwrap();
        fs::create_dir_all(&p_bad).unwrap();
        fs::create_dir_all(&p_orphan).unwrap();

        fs::write(p_ok.join("原文.pdf"), b"%PDF-1.4 ok").unwrap();
        fs::write(p_ok.join("GoodPaper.md"), b"# Good").unwrap();
        fs::write(
            p_ok.join("资料信息.json"),
            r#"{"topics":["BCI","Speech"]}"#,
        )
        .unwrap();

        // BrokenPaper misses PDF and note, and has mismatched topics in 资料信息.json
        fs::write(p_bad.join("资料信息.json"), r#"{"topics":["Vision"]}"#).unwrap();

        let entries = vec![
            (
                "Good Paper".to_owned(),
                p_ok,
                "原文.pdf".to_owned(),
                "GoodPaper.md".to_owned(),
                vec!["Speech".to_owned(), "BCI".to_owned()],
            ),
            (
                "Broken Paper".to_owned(),
                p_bad,
                "原文.pdf".to_owned(),
                "".to_owned(),
                vec!["BCI".to_owned()],
            ),
        ];

        let rep = scan_library_health(&papers_dir, &entries);
        assert_eq!(rep.total_papers, 2);
        assert_eq!(rep.missing_pdfs, vec!["Broken Paper".to_owned()]);
        assert_eq!(rep.missing_notes, vec!["Broken Paper".to_owned()]);
        assert!(rep.missing_info_json.is_empty());
        assert_eq!(rep.topic_mismatches, vec!["Broken Paper".to_owned()]);
        assert_eq!(rep.orphan_folders, vec!["UnregisteredFolder".to_owned()]);

        let _ = fs::remove_dir_all(&root);
    }
}
