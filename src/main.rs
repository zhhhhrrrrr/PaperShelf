mod ai;
mod annot;
mod backup;
mod branch;
mod connector;
mod detail;
mod docking;
mod favorite;
mod filter;
#[cfg(windows)]
mod frame;
mod import_trash;
mod input;
mod library;
mod list;
mod markdown;
mod metadata;
mod pdf;
mod preview;
mod reader;
mod reader_ui;
mod search;
mod session;
mod tab_menu;
mod tabs;
mod theme;
mod tools;
mod translate;
mod worker;
use gpui::{prelude::*, *};
use library::{MODES, Paper};
use reader::{Tile, View};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use worker::{Done, Job, Key};
const TAB_HEIGHT: f32 = 48.;
const TOOL_HEIGHT: f32 = 48.;
const ANNOT_BAR_HEIGHT: f32 = 36.;
const PAPER_TOP: f32 = TAB_HEIGHT + TOOL_HEIGHT;
const INK: u32 = 0x1f242d;
const ACC: u32 = 0x214875;
const SUB: u32 = 0x6e6352;
const LINE: u32 = 0xe6dbc4;
const SOFT: u32 = 0xe5ecf4;
const BG: u32 = 0xfaf5e8;
fn row() -> Div {
    div().flex().items_center()
}
fn col() -> Div {
    div().flex().flex_col()
}
fn muted(s: impl Into<SharedString>) -> Div {
    div()
        .text_size(theme::font(-1.))
        .text_color(theme::color(SUB))
        .child(s.into())
}
fn short(s: &str, n: usize) -> String {
    if s.chars().count() > n {
        format!("{}…", s.chars().take(n).collect::<String>())
    } else {
        s.into()
    }
}
fn button(
    cx: &mut Context<Shelf>,
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    selected: bool,
    f: impl Fn(&mut Shelf, &mut Context<Shelf>) + 'static,
) -> Stateful<Div> {
    row()
        .id(id)
        .h(px(32.))
        .px(px(10.))
        .rounded_lg()
        .cursor_pointer()
        .whitespace_nowrap()
        .flex_shrink_0()
        .when(selected, |d| {
            d.bg(theme::color(SOFT))
                .text_color(theme::color(ACC))
                .font_weight(FontWeight::MEDIUM)
        })
        .hover(|d| d.bg(theme::tool_hover_bg()).text_color(theme::color(ACC)))
        .child(title.into())
        .on_click(cx.listener(move |s, _, _, cx| {
            f(s, cx);
            cx.notify()
        }))
}
fn primary_button(
    cx: &mut Context<Shelf>,
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    f: impl Fn(&mut Shelf, &mut Context<Shelf>) + 'static,
) -> Stateful<Div> {
    row()
        .id(id)
        .h(px(32.))
        .px(px(13.))
        .rounded_lg()
        .bg(theme::navy())
        .text_color(white())
        .font_weight(FontWeight::MEDIUM)
        .shadow_xs()
        .cursor_pointer()
        .whitespace_nowrap()
        .flex_shrink_0()
        .hover(|d| d.bg(theme::navy_hover()))
        .child(title.into())
        .on_click(cx.listener(move |s, _, _, cx| {
            f(s, cx);
            cx.notify()
        }))
}
fn tool_button(
    cx: &mut Context<Shelf>,
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    selected: bool,
    f: impl Fn(&mut Shelf, &mut Context<Shelf>) + 'static,
) -> Stateful<Div> {
    row()
        .id(id)
        .h(px(32.))
        .px(px(10.))
        .rounded_lg()
        .cursor_pointer()
        .whitespace_nowrap()
        .flex_shrink_0()
        .when(selected, |d| {
            d.bg(theme::color(SOFT))
                .text_color(theme::color(ACC))
                .font_weight(FontWeight::MEDIUM)
        })
        .when(!selected, |d| {
            d.bg(theme::tool_bg()).text_color(theme::color(INK))
        })
        .hover(|d| d.bg(theme::tool_hover_bg()).text_color(theme::color(ACC)))
        .child(title.into())
        .on_click(cx.listener(move |s, _, _, cx| {
            f(s, cx);
            cx.notify()
        }))
}
fn seg_track() -> Div {
    row()
        .p(px(3.))
        .gap_0p5()
        .rounded_lg()
        .bg(theme::track_bg())
        .flex_shrink_0()
}
fn seg_item(
    cx: &mut Context<Shelf>,
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    active: bool,
    f: impl Fn(&mut Shelf, &mut Context<Shelf>) + 'static,
) -> Stateful<Div> {
    row()
        .id(id)
        .h(px(26.))
        .px(px(9.))
        .rounded_md()
        .cursor_pointer()
        .whitespace_nowrap()
        .flex_shrink_0()
        .text_size(theme::font(-1.))
        .when(active, |d| {
            d.bg(theme::pill_active())
                .text_color(theme::color(ACC))
                .font_weight(FontWeight::SEMIBOLD)
                .shadow_xs()
        })
        .when(!active, |d| {
            d.text_color(theme::color(SUB))
                .hover(|h| h.text_color(theme::color(INK)))
        })
        .child(title.into())
        .on_click(cx.listener(move |s, _, _, cx| {
            f(s, cx);
            cx.notify()
        }))
}
fn status_pill_el(status: &str, on_navy: bool, caret: bool) -> Div {
    let (bg, fg) = theme::status_pill(status, on_navy);
    let text = match (status, caret) {
        ("read", true) => "已读 ⌄",
        ("read", false) => "已读",
        ("unread", true) => "待读 ⌄",
        ("unread", false) => "待读",
        (_, true) => "阅读中 ⌄",
        (_, false) => "阅读中",
    };
    row()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(bg)
        .text_color(fg)
        .text_size(theme::font(-2.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(text)
}
fn rank_pill_el(rank_txt: &str, on_navy: bool) -> Div {
    if rank_txt.is_empty() || rank_txt == "—" {
        return div()
            .text_size(theme::font(-1.))
            .text_color(if on_navy {
                rgb(0xd4e2f2)
            } else {
                theme::color(SUB)
            })
            .child("—");
    }
    let (bg, fg, border) = theme::rank_pill(on_navy);
    row()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_color(fg)
        .text_size(theme::font(-2.))
        .font_weight(FontWeight::MEDIUM)
        .max_w(px(82.))
        .truncate()
        .child(rank_txt.to_owned())
}
fn meta_pill_el(text: impl Into<SharedString>, on_navy: bool) -> Div {
    let (bg, fg, border) = theme::meta_pill(on_navy);
    row()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_color(fg)
        .text_size(theme::font(-2.))
        .whitespace_nowrap()
        .flex_shrink_0()
        .child(text.into())
}
fn nav_item(
    cx: &mut Context<Shelf>,
    id: impl Into<ElementId>,
    icon: &'static str,
    label: impl Into<SharedString>,
    count: usize,
    active: bool,
    f: impl Fn(&mut Shelf, &mut Context<Shelf>) + 'static,
) -> Stateful<Div> {
    let (pill_bg, pill_fg) = theme::nav_count_pill(active);
    row()
        .id(id)
        .w_full()
        .h(px(34.))
        .px_2p5()
        .gap_2()
        .rounded_lg()
        .cursor_pointer()
        .when(active, |d| {
            d.bg(theme::pill_active())
                .text_color(theme::color(ACC))
                .font_weight(FontWeight::SEMIBOLD)
                .shadow_xs()
        })
        .when(!active, |d| {
            d.text_color(theme::color(INK))
                .hover(|h| h.bg(theme::tool_bg()).text_color(theme::color(ACC)))
        })
        .child(
            div()
                .font_family("Segoe MDL2 Assets")
                .text_size(theme::font(-1.))
                .w(px(16.))
                .flex_shrink_0()
                .text_color(if active {
                    theme::color(ACC)
                } else {
                    theme::color(SUB)
                })
                .child(icon),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(label.into()),
        )
        .child(
            div()
                .px_1p5()
                .py_0p5()
                .rounded_full()
                .bg(pill_bg)
                .text_color(pill_fg)
                .text_size(theme::font(-2.5))
                .font_weight(FontWeight::MEDIUM)
                .flex_shrink_0()
                .child(count.to_string()),
        )
        .on_click(cx.listener(move |s, _, _, cx| {
            f(s, cx);
            cx.notify()
        }))
}
#[derive(Clone)]
struct DragTab(usize, String);
impl Render for DragTab {
    fn render(&mut self, win: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if win.mouse_position().y >= px(PAPER_TOP) {
            return div();
        }
        row()
            .bg(theme::color(SOFT))
            .text_color(theme::color(ACC))
            .p_2()
            .rounded_md()
            .text_size(theme::font(-1.))
            .border_1()
            .border_color(theme::color(LINE))
            .shadow_sm()
            .child(self.1.clone())
    }
}
struct Shelf {
    state_file: Option<PathBuf>,
    history: session::Session,
    save_task: Option<Task<()>>,
    pan: Option<reader::Pan>,
    hand: bool,
    visible_docs: Vec<PathBuf>,
    modes: HashMap<usize, [bool; 3]>,
    keyboard: FocusHandle,
    papers: Vec<Paper>,
    topics: Vec<String>,
    keywords: Vec<(String, usize)>,
    translated_ids: HashSet<usize>,
    combo: filter::ComboFilter,
    active_smart: Option<filter::ActiveSmart>,
    list: list::ListState,
    filter: usize,
    branches_closed: bool,
    smart_closed: bool,
    keywords_closed: bool,
    branch_dialog: Option<branch::BranchDialog>,
    branch_menu: Option<branch::BranchMenu>,
    batch_running: bool,
    batch_progress: Option<(usize, usize, String)>,
    batch_failures: Option<branch::BatchReport>,
    recent: Vec<usize>,
    selected: Option<usize>,
    details_hidden: bool,
    details_width: f32,
    ghost: Option<docking::Ghost>,
    stacked: bool,
    drag_details: bool,
    picker: Option<Entity<input::TextInput>>,
    pick_tabs: bool,
    tools: tools::Tools,
    pick_index: usize,
    query: Entity<input::TextInput>,
    find: Entity<input::TextInput>,
    tabs: Vec<usize>,
    pins: HashSet<usize>,
    locks: HashSet<usize>,
    closed: Vec<(usize, usize, bool)>,
    status_popup: Option<(usize, Point<Pixels>, usize)>,
    menu: Option<tab_menu::Menu>,
    preview: Option<preview::Preview>,
    detail_cache: Option<(usize, detail::NoteInfo)>,
    views: HashMap<usize, View>,
    active: Option<usize>,
    right: Option<usize>,
    focus: usize,
    split: f32,
    dragging: bool,
    sidebar: f32,
    drag_left: bool,
    tx: async_channel::Sender<Job>,
    sizes: HashMap<PathBuf, Vec<pdf::Size>>,
    tiles: HashMap<Key, Tile>,
    pending: HashSet<Key>,
    loading: HashSet<PathBuf>,
    error: String,
    failed: HashSet<PathBuf>,
    selection: Option<(Key, usize, usize)>,
    selecting: bool,
    excerpt_section_menu: bool,
    note_undo: HashMap<usize, Vec<markdown::NoteSnapshot>>,
    note_redo: HashMap<usize, Vec<markdown::NoteSnapshot>>,
    connector_toast: Option<(usize, String, Option<String>)>,
    notes: bool,
    notes_tab: usize,
    notes_split: bool,
    notes_bottom_tab: usize,
    annot_all_pages: bool,
    doc_annots: HashMap<PathBuf, Vec<(usize, pdf::PdfAnnot)>>,
    doc_annots_loading: HashSet<PathBuf>,
    topic_note: annot::TopicNoteState,
    topic_line_input: Entity<input::TextInput>,
    topic_paper_filter: Entity<input::TextInput>,
    graph_modal_open: bool,
    graph_center_id: Option<usize>,
    annot_color: usize,
    annot_tool: Option<pdf::AnnotKind>,
    box_mode: bool,
    snip_mode: bool,
    box_drag: Option<(usize, [f32; 2], [f32; 2])>,
    hover_annot: Option<(PathBuf, usize, usize)>,
    selected_annot: Option<(PathBuf, usize, usize)>,
    editing_annot: Option<(PathBuf, usize, usize)>,
    pending_edit_annot_id: Option<(PathBuf, usize, String)>,
    annot_edit_input: Entity<input::TextInput>,
    note_line_input: Entity<input::TextInput>,
    note_editor: Option<markdown::NoteEditorState>,
    excerpts_cache: HashMap<String, Vec<annot::Excerpt>>,
    flash_rect: Option<(usize, Vec<pdf::Rect>)>,
    reader_nav: bool,
    reader_nav_tab: usize,
    outlines: HashMap<PathBuf, Vec<pdf::OutlineItem>>,
    outline_loading: HashSet<PathBuf>,
    page_input: Entity<input::TextInput>,
    zoom_input: Entity<input::TextInput>,
    zoom_menu: Option<Point<Pixels>>,
    mode_menu: Option<Point<Pixels>>,
    find_menu: Option<Point<Pixels>>,
    filter_menu: Option<Point<Pixels>>,
    annot_bar: bool,
    find_opts: worker::FindOptions,
    focus_mode: bool,
    focus_peek: bool,
    pair_view: Option<(usize, View)>,
    pair_focused: bool,
    sync_scroll: bool,
    global_index: search::SearchIndex,
    global_search: Option<search::GlobalSearchModal>,
    import_dialog: Option<import_trash::ImportDialog>,
    trash_view: bool,
    trash_items: Vec<import_trash::TrashItem>,
    trash_confirm: Option<String>,
    translate: translate::TranslateState,
    ai: ai::AiState,
    ai_input: Entity<input::TextInput>,
    meta: metadata::MetaState,
    backup: backup::BackupState,
    connector: connector::ConnectorState,
}
impl Shelf {
    fn new(cx: &mut Context<Self>) -> Self {
        let (tx, events) = worker::run();
        let mut error = String::new();
        let papers = library::read().unwrap_or_else(|e| {
            error = e.to_string();
            vec![]
        });
        let mut counts = HashMap::new();
        for p in &papers {
            for t in &p.topics {
                *counts.entry(t.clone()).or_insert(0usize) += 1
            }
        }
        let mut counts = counts.into_iter().collect::<Vec<_>>();
        counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let topics: Vec<String> = counts.into_iter().map(|(s, _)| s).collect();
        let keywords = filter::collect_keywords(&papers);
        let translated_ids: HashSet<usize> = papers
            .iter()
            .enumerate()
            .filter(|(_, p)| p.path(1).is_some() || p.path(2).is_some())
            .map(|(i, _)| i)
            .collect();
        let query = input::new(cx, "搜索标题、专题、关键词或总结");
        let find = input::new(cx, "查找 PDF 正文");
        let page_input = input::new(cx, "页码");
        let zoom_input = input::new(cx, "%");
        let annot_edit_input = input::new(cx, "输入批注内容…");
        let note_line_input = input::new_seamless(cx, "");
        let topic_line_input = input::new_seamless(cx, "");
        let topic_paper_filter = input::new(cx, "筛选同专题论文…");
        let ai_input = input::new(cx, "向 AI 提问，支持 @skill 或回车发送…");
        cx.observe(&note_line_input, |s, _, cx| {
            if s.sync_note_editing_line_from_input(cx) {
                s.mark_note_dirty_and_schedule(cx);
            }
            cx.notify();
        })
        .detach();
        cx.observe(&topic_line_input, |s, _, cx| {
            if s.sync_topic_editing_line_from_input(cx) {
                s.schedule_topic_note_save(cx);
                cx.notify();
            }
        })
        .detach();
        cx.observe(&topic_paper_filter, |_, _, cx| {
            cx.notify();
        })
        .detach();
        cx.observe(&find, |s, f, cx| {
            let raw = f.read(cx).content.trim();
            let q = if s.find_opts.case_sensitive {
                raw.to_owned()
            } else {
                raw.to_lowercase()
            };
            for v in s.views.values_mut() {
                if !v.hit.is_empty() && v.hit != q {
                    v.clear_find()
                }
            }
            cx.notify()
        })
        .detach();
        cx.observe(&query, |s, q, cx| {
            let text = q.read(cx).content.trim().to_lowercase();
            if s.list.query != text {
                s.list.query = text;
                s.list.reset();
                s.selected = None;
                s.error.clear();
            }
            cx.notify()
        })
        .detach();
        let translate = translate::TranslateState::new();
        let translate_rx = translate.rx.clone();
        cx.spawn(async move |this, cx| {
            while let Ok(msg) = translate_rx.recv().await {
                if this
                    .update(cx, |s, cx| {
                        s.handle_translate_msg(msg);
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let ai = ai::AiState::new();
        let ai_rx = ai.rx.clone();
        cx.spawn(async move |this, cx| {
            while let Ok(msg) = ai_rx.recv().await {
                if this
                    .update(cx, |s, cx| {
                        s.handle_ai_msg(msg, cx);
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let meta = metadata::MetaState::new(&papers);
        let meta_rx = meta.rx.clone();
        cx.spawn(async move |this, cx| {
            while let Ok(msg) = meta_rx.recv().await {
                if this
                    .update(cx, |s, cx| {
                        s.handle_meta_msg(msg);
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let is_smoke = std::env::args().any(|a| a == "--smoke");
        let connector = connector::ConnectorState::start(library::root(), topics.clone(), !is_smoke);
        let connector_rx = connector.rx.clone();
        cx.spawn(async move |this, cx| {
            while let Ok(ev) = connector_rx.recv().await {
                if this
                    .update(cx, |s, cx| {
                        s.handle_connector_event(ev, cx);
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            while let Ok(done) = events.recv().await {
                if this
                    .update(cx, |s, cx| {
                        s.receive(done, cx);
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self {
            state_file: None,
            history: Default::default(),
            save_task: None,
            visible_docs: vec![],
            modes: HashMap::new(),
            pan: None,
            hand: false,
            keyboard: cx.focus_handle(),
            papers,
            topics,
            keywords,
            translated_ids,
            combo: Default::default(),
            active_smart: None,
            list: Default::default(),
            filter: 0,
            branches_closed: false,
            smart_closed: false,
            keywords_closed: true,
            branch_dialog: None,
            branch_menu: None,
            batch_running: false,
            batch_progress: None,
            batch_failures: None,
            recent: vec![],
            selected: None,
            details_hidden: false,
            details_width: 350.,
            ghost: None,
            stacked: false,
            drag_details: false,
            picker: None,
            pick_tabs: false,
            tools: Default::default(),
            pick_index: 0,
            query,
            find,
            tabs: vec![],
            pins: Default::default(),
            locks: Default::default(),
            closed: vec![],
            status_popup: None,
            menu: None,
            preview: None,
            detail_cache: None,
            views: HashMap::new(),
            active: None,
            right: None,
            focus: 0,
            split: 0.5,
            dragging: false,
            sidebar: 238.,
            drag_left: false,
            tx,
            sizes: HashMap::new(),
            tiles: HashMap::new(),
            pending: HashSet::new(),
            loading: HashSet::new(),
            error,
            failed: HashSet::new(),
            selection: None,
            selecting: false,
            excerpt_section_menu: false,
            note_undo: HashMap::new(),
            note_redo: HashMap::new(),
            connector_toast: None,
            notes: false,
            notes_tab: 0,
            notes_split: false,
            notes_bottom_tab: 2,
            annot_all_pages: false,
            doc_annots: HashMap::new(),
            doc_annots_loading: HashSet::new(),
            topic_note: annot::TopicNoteState::default(),
            topic_line_input,
            topic_paper_filter,
            graph_modal_open: false,
            graph_center_id: None,
            annot_color: 0,
            annot_tool: None,
            box_mode: false,
            snip_mode: false,
            box_drag: None,
            hover_annot: None,
            selected_annot: None,
            editing_annot: None,
            pending_edit_annot_id: None,
            annot_edit_input,
            note_line_input,
            note_editor: None,
            excerpts_cache: HashMap::new(),
            flash_rect: None,
            reader_nav: false,
            reader_nav_tab: 0,
            outlines: HashMap::new(),
            outline_loading: HashSet::new(),
            page_input,
            zoom_input,
            zoom_menu: None,
            mode_menu: None,
            find_menu: None,
            filter_menu: None,
            annot_bar: false,
            find_opts: Default::default(),
            focus_mode: false,
            focus_peek: false,
            pair_view: None,
            pair_focused: false,
            sync_scroll: true,
            global_index: search::load_index(&search::index_path()),
            global_search: None,
            import_dialog: None,
            trash_view: false,
            trash_items: import_trash::list_trash(&library::root()),
            trash_confirm: None,
            translate,
            ai,
            ai_input,
            meta,
            backup: backup::BackupState::default(),
            connector,
        }
    }
    fn handle_connector_event(&mut self, ev: connector::ConnectorEvent, cx: &mut Context<Self>) {
        match ev {
            connector::ConnectorEvent::Imported {
                uid,
                title,
                topic,
                duplicate,
            } => {
                if duplicate {
                    if let Some(idx) = self.papers.iter().position(|p| p.uid == uid) {
                        self.connector_toast = Some((idx, title.clone(), topic.clone()));
                        let toast_idx = idx;
                        cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .timer(std::time::Duration::from_secs(12))
                                .await;
                            let _ = this.update(cx, |s, cx| {
                                if s.connector_toast.as_ref().is_some_and(|(i, _, _)| *i == toast_idx) {
                                    s.connector_toast = None;
                                    cx.notify();
                                }
                            });
                        })
                        .detach();
                    }
                    self.error = format!("浏览器推送的论文已在库中：《{title}》");
                } else {
                    self.reload_library();
                    if let Some(idx) = self.papers.iter().position(|p| p.uid == uid) {
                        self.selected = Some(idx);
                        self.connector_toast = Some((idx, title.clone(), topic.clone()));
                        let toast_idx = idx;
                        cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .timer(std::time::Duration::from_secs(12))
                                .await;
                            let _ = this.update(cx, |s, cx| {
                                if s.connector_toast.as_ref().is_some_and(|(i, _, _)| *i == toast_idx) {
                                    s.connector_toast = None;
                                    cx.notify();
                                }
                            });
                        })
                        .detach();
                    }
                    self.error = match topic {
                        Some(t) => format!("已从浏览器入库：《{title}》→ {t}"),
                        None => format!("已从浏览器入库：《{title}》"),
                    };
                }
            }
            connector::ConnectorEvent::AssignTopic { uid, topic } => {
                if let Some(idx) = self.papers.iter().position(|p| p.uid == uid) {
                    self.assign(vec![idx], topic.clone(), true, cx);
                    self.error = format!("已归入专题：{topic}");
                }
            }
            connector::ConnectorEvent::Error(e) => {
                self.error = format!("浏览器接收失败：{e}");
            }
        }
    }
    fn open(&mut self, id: usize, mode: usize) {
        let Some(path) = self.papers[id].path(mode) else {
            self.error = "未找到该版本的本地 PDF".into();
            return;
        };
        if !self.list.chosen.contains(&id) {
            self.list.chosen.clear();
            self.list.anchor = None;
        }
        self.recent.retain(|&i| i != id);
        self.recent.insert(0, id);
        self.selected = Some(id);
        self.flush_note_save_sync(false);
        let paper = &self.papers[id];
        self.modes
            .entry(id)
            .or_insert_with(|| [paper.path(0).is_some(), paper.path(1).is_some(), paper.path(2).is_some()]);
        self.error.clear();
        self.selection = None;
        self.zoom_menu = None;
        self.mode_menu = None;
        self.find_menu = None;
        if !self.tabs.contains(&id) {
            self.closed.retain(|e| e.0 != id);
            self.tabs.push(id)
        }
        if self.views.get(&id).is_none_or(|v| v.path != path) {
            let mut v = View::new(path.clone(), mode);
            if let Some(old) = self.views.get(&id) {
                v.page = old.page;
                v.jump = true;
                old.cancel()
            } else if let Some(p) = self.history.positions.get(&paper.uid) {
                if p.mode == mode {
                    p.apply(&mut v)
                } else {
                    v.page = p.page;
                    v.jump = true
                }
            }
            self.views.insert(id, v);
        }
        if self.pair_view.as_ref().is_some_and(|(pid, _)| *pid != id) {
            if let Some((_, pv)) = self.pair_view.take() {
                pv.cancel();
            }
            self.pair_focused = false;
        }
        if self.active != Some(id) && self.right != Some(id) {
            self.active = Some(id);
            self.right = None
        }
        self.focus = id;
        self.failed.remove(&path);
        if !self.sizes.contains_key(&path) && self.loading.insert(path.clone()) {
            let _ = self.tx.try_send(Job::Open(path.clone()));
        }
        if !self.outlines.contains_key(&path) && self.outline_loading.insert(path.clone()) {
            let _ = self.tx.try_send(Job::Outline(path));
        }
    }
    fn open_background(&mut self, id: usize) {
        let mode = self
            .views
            .get(&id)
            .map(|v| v.mode)
            .or_else(|| {
                self.history
                    .positions
                    .get(&self.papers[id].uid)
                    .map(|p| p.mode)
                    .filter(|m| *m <= 2 && self.papers[id].path(*m).is_some())
            })
            .unwrap_or(0);
        let Some(path) = self.papers[id].path(mode).or_else(|| self.papers[id].path(0)) else {
            self.error = "未找到该版本的本地 PDF".into();
            return;
        };
        let actual_mode = if self.papers[id].path(mode).is_some() { mode } else { 0 };
        let paper = &self.papers[id];
        self.modes
            .entry(id)
            .or_insert_with(|| [paper.path(0).is_some(), paper.path(1).is_some(), paper.path(2).is_some()]);
        let already = self.tabs.contains(&id);
        if !already {
            self.closed.retain(|e| e.0 != id);
            self.tabs.push(id);
        }
        if !self.views.contains_key(&id) {
            let mut v = View::new(path, actual_mode);
            if let Some(p) = self.history.positions.get(&paper.uid) {
                if p.mode == actual_mode {
                    p.apply(&mut v)
                } else {
                    v.page = p.page;
                    v.jump = true
                }
            }
            self.views.insert(id, v);
        }
        self.recent.retain(|&i| i != id);
        self.recent.insert(0, id);
        self.error = if already {
            format!("已在标签栏打开：{}", short(&self.papers[id].title, 28))
        } else {
            format!("已在后台打开：{}", short(&self.papers[id].title, 28))
        };
    }
    fn clear_recent(&mut self) {
        self.recent.clear();
        if self.filter == 2 {
            self.selected = None;
            self.list.reset();
        }
        self.error = "已清除最近阅读记录（未删除任何论文）".into();
    }
    fn split_view(&mut self, stacked: bool) {
        let Some(a) = self.active else { return };
        if self.right.is_none() {
            let Some(&b) = self.tabs.iter().rev().find(|&&b| b != a) else {
                self.error = "请先打开另一篇论文，再分屏".into();
                return;
            };
            self.right = Some(b);
        }
        self.stacked = stacked;
        self.error.clear();
    }
    fn merge(&mut self) {
        self.active = Some(self.focus);
        self.right = None;
        self.dragging = false;
    }
    fn switch_tab(&mut self, id: usize) {
        self.exit_settings();
        if self.right.is_some() && (self.active == Some(id) || self.right == Some(id)) {
            self.focus = id;
            self.selection = None;
        } else {
            self.tab(id)
        }
    }
    fn tab(&mut self, id: usize) {
        let mode = self
            .views
            .get(&id)
            .map(|v| v.mode)
            .or_else(|| {
                self.history
                    .positions
                    .get(&self.papers[id].uid)
                    .map(|p| p.mode)
                    .filter(|m| *m <= 2 && self.papers[id].path(*m).is_some())
            })
            .unwrap_or(0);
        self.open(id, mode);
        if self.views.contains_key(&id) {
            self.active = Some(id);
            self.right = None
        }
    }
    fn close(&mut self, id: usize) {
        if self.locks.contains(&id) {
            self.error = "标签已锁定，右键解锁后可关闭".into();
            return;
        }
        let Some(index) = self.tabs.iter().position(|&i| i == id) else {
            return;
        };
        self.closed.retain(|e| e.0 != id);
        self.closed.push((id, index, self.pins.remove(&id)));
        if self.closed.len() > 50 {
            self.closed.remove(0);
        }
        self.flush_note_save_sync(false);
        if self.note_editor.as_ref().is_some_and(|e| e.paper_id == id) {
            self.note_editor = None;
        }
        self.error.clear();
        self.remember_position(id);
        self.tabs.retain(|x| *x != id);
        if self.pair_view.as_ref().is_some_and(|(pid, _)| *pid == id) {
            if let Some((_, pv)) = self.pair_view.take() {
                pv.cancel();
            }
            self.pair_focused = false;
        }
        if let Some(v) = self.views.remove(&id) {
            v.cancel()
        }
        if self.active == Some(id) {
            self.active = self
                .right
                .take()
                .or_else(|| self.tabs.get(index).or(self.tabs.last()).copied())
        }
        if self.right == Some(id) {
            self.right = None
        }
        if self.focus == id {
            self.focus = self.active.unwrap_or(0);
        }
        self.selection = None;
    }
    fn receive(&mut self, done: Done, cx: &mut Context<Self>) {
        match done {
            Done::Error(e) => self.error = e,
            Done::Open(p, r) => {
                self.loading.remove(&p);
                match r {
                    Ok(s) => {
                        self.sizes.insert(p, s);
                    }
                    Err(e) => {
                        self.failed.insert(p);
                        self.error = e
                    }
                }
            }
            Done::Paint(k, r) => {
                self.pending.remove(&k);
                match r {
                    Ok(r) => {
                        let wanted_by_view = self
                            .views
                            .values()
                            .any(|v| v.path == k.path && v.visible.contains(&k));
                        let wanted_by_pair = self
                            .pair_view
                            .as_ref()
                            .is_some_and(|(_, pv)| pv.path == k.path && pv.visible.contains(&k));
                        let wanted_by_preview = self
                            .preview
                            .as_ref()
                            .is_some_and(|p| p.path == k.path && p.visible.contains(&k));
                        if wanted_by_view || wanted_by_pair || wanted_by_preview {
                            if k.clip.is_none() {
                                if let Some((ref pp, ppage, ref pid)) = self.pending_edit_annot_id {
                                    if *pp == k.path && ppage == k.index {
                                        if let Some(a) = r.annots.iter().find(|a| a.id == *pid) {
                                            self.selected_annot = Some((k.path.clone(), k.index, a.index));
                                            self.editing_annot = Some((k.path.clone(), k.index, a.index));
                                            self.pending_edit_annot_id = None;
                                        }
                                    }
                                }
                            }
                            self.tiles.insert(k, Tile::new(r));
                        }
                    }
                    Err(e) => {
                        self.failed.insert(k.path);
                        self.error = e
                    }
                }
            }
            Done::Found(rev, ticket, q, result) => {
                if let Some(v) = self.views.values_mut().find(|v| {
                    Arc::ptr_eq(&rev, &v.search)
                        && rev.load(Ordering::Relaxed) == ticket
                        && v.hit == q
                }) {
                    v.scanning = false;
                    match result {
                        Ok(hits) => {
                            let i = hits.partition_point(|m| m.page < v.page);
                            v.hits = hits;
                            v.show_hit(if i == v.hits.len() { 0 } else { i });
                        }
                        Err(e) => {
                            v.clear_find();
                            self.error = format!("查找失败 · {e}")
                        }
                    }
                }
            }
            Done::Outline(p, items) => {
                self.outline_loading.remove(&p);
                self.outlines.insert(p, items);
            }
            Done::AnnotSaved(path, res) => match res {
                Ok(()) => {
                    self.doc_annots.remove(&path);
                    self.doc_annots_loading.remove(&path);
                    if self.annot_all_pages {
                        self.ensure_doc_annots_scanned(&path);
                    }
                    self.tiles.retain(|k, _| k.path != path);
                    self.pending.retain(|k| k.path != path);
                    for v in self.views.values_mut() {
                        if v.path == path {
                            v.visible.clear();
                            v.rev.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    if let Some((_, pv)) = &mut self.pair_view {
                        if pv.path == path {
                            pv.visible.clear();
                            pv.rev.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    self.error = "批注已保存".into();
                }
                Err(e) => {
                    self.pending_edit_annot_id = None;
                    self.error = e;
                }
            },
            Done::Annots(path, items) => {
                self.doc_annots_loading.remove(&path);
                self.doc_annots.insert(path, items);
            }
            Done::Captured(paper_id, mode, page, _rect, res) => match res {
                Ok(png_bytes) => {
                    self.insert_captured_screenshot_to_note(paper_id, mode, page, png_bytes, cx);
                }
                Err(e) => {
                    self.error = format!("截屏失败：{e}");
                }
            },
        }
    }
    fn library_ids(&self, query: &str) -> Vec<usize> {
        let terms: Vec<_> = query.split_whitespace().collect();
        let smart = self.active_smart_rule();
        let combo_active = self.combo.is_active();
        let matches = |id: usize| {
            let p = &self.papers[id];
            let text_ok = terms.iter().all(|word| p.terms.contains(*word));
            if !text_ok {
                return false;
            }
            let status = self.list_status(id);
            let has_trans = self.paper_has_translation(id);
            if let Some(rule) = &smart {
                if !filter::matches_smart(p, status, has_trans, rule, |b| {
                    self.in_branch_name(id, b)
                }) {
                    return false;
                }
            }
            if combo_active && !filter::matches_combo(p, status, has_trans, &self.combo) {
                return false;
            }
            if let Some(rf) = &self.combo.rank_filter {
                let hits = self.paper_ranking_hits(&p.uid);
                let ok = if rf == "__any__" {
                    hits.iter().any(|h| h.match_kind != metadata::MatchKind::FuzzyCandidate)
                } else if rf == "A" {
                    metadata::rank_sort_weight(hits) == 10
                } else if rf == "B" {
                    metadata::rank_sort_weight(hits) == 20
                } else {
                    hits.iter().any(|h| h.rank.eq_ignore_ascii_case(rf))
                };
                if !ok {
                    return false;
                }
            }
            true
        };
        if self.filter == 2 {
            return self
                .recent
                .iter()
                .copied()
                .filter(|&id| matches(id))
                .collect();
        }
        let mut ids: Vec<_> = (0..self.papers.len())
            .filter(|&id| {
                let p = &self.papers[id];
                let include = match self.filter {
                    0 => true,
                    1 => p.star,
                    3 => self.list_status(id) == "unread",
                    4 => self.list_status(id) == "read",
                    5 => !matches!(self.list_status(id), "read" | "unread"),
                    i => self.in_branch(id, i - 6),
                };
                include && matches(id)
            })
            .collect();
        self.order_ids(&mut ids);
        ids
    }
    fn library(&mut self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let left = if self.tools.prefs.hide_left {
            0.
        } else {
            self.sidebar.min((width - 360.).max(160.))
        };
        let room = width - left - 415.;
        let show = !self.trash_view && !self.details_hidden && room >= 260.;
        let right = self.details_width.min(room).max(260.);
        let mut nav = col()
            .w(px(left))
            .h_full()
            .flex_shrink_0()
            .bg(theme::sidebar_bg())
            .px_3()
            .py_4()
            .gap_1()
            .child(
                div()
                    .px_2()
                    .mb_1()
                    .text_size(theme::font(-2.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::color(SUB))
                    .child("我的文献库"),
            );
        let query = self.query.read(cx).content.trim().to_lowercase();
        let ids = self.library_ids(&query);
        let current = self
            .selected
            .filter(|i| ids.contains(i))
            .or_else(|| ids.first().copied());
        let total_n = self.papers.len();
        let star_n = self.papers.iter().filter(|p| p.star).count();
        let recent_n = self.recent.len();
        let mut unread_n = 0usize;
        let mut read_n = 0usize;
        let mut reading_n = 0usize;
        for i in 0..self.papers.len() {
            match self.list_status(i) {
                "unread" => unread_n += 1,
                "read" => read_n += 1,
                _ => reading_n += 1,
            }
        }
        let labels = ["全部文献", "我的星标", "最近阅读", "待读", "已读", "阅读中"];
        let icons = [
            "\u{E82D}",
            "\u{E734}",
            "\u{E81C}",
            "\u{EA3A}",
            "\u{E73E}",
            "\u{E736}",
        ];
        let counts = [total_n, star_n, recent_n, unread_n, read_n, reading_n];
        for (i, label) in labels.iter().enumerate() {
            nav = nav.child(nav_item(
                cx,
                ("filter", i),
                icons[i],
                *label,
                counts[i],
                !self.trash_view && self.filter == i,
                move |s, _| {
                    s.trash_view = false;
                    s.trash_confirm = None;
                    s.filter_by(i);
                },
            ));
        }
        nav = self.branch_nav(nav, cx);
        nav = self.smart_nav(nav, cx);
        nav = self.keyword_nav(nav, cx);
        nav = nav.child(
            div()
                .mt_3()
                .pt_2()
                .border_t_1()
                .border_color(theme::color(LINE))
                .child(nav_item(
                    cx,
                    "nav-trash",
                    "\u{E74D}",
                    "回收站",
                    self.trash_items.len(),
                    self.trash_view,
                    |s, _| {
                        s.trash_view = true;
                        s.trash_confirm = None;
                        s.trash_items = import_trash::list_trash(&library::root());
                    },
                )),
        );
        let nav = nav.id("left-nav").overflow_y_scroll();
        let base_title = if self.filter < 6 {
            labels[self.filter].to_owned()
        } else {
            self.topics
                .get(self.filter - 6)
                .cloned()
                .unwrap_or_else(|| "全部文献".to_owned())
        };
        let title = if let Some(rule) = self.active_smart_rule() {
            if self.filter == 0 {
                rule.name
            } else {
                format!("{base_title} · {}", rule.name)
            }
        } else {
            base_title
        };
        let mut body = col()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .h_full()
            .bg(theme::canvas_bg())
            .px_5()
            .pt_4()
            .pb_3()
            .child(
                row()
                    .justify_between()
                    .items_start()
                    .gap_2()
                    .mb_2p5()
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_size(theme::font(8.))
                                    .font_weight(FontWeight::BOLD)
                                    .truncate()
                                    .child(title.to_owned()),
                            )
                            .child(
                                row()
                                    .gap_2()
                                    .child(muted(format!(
                                        "{} 篇文献 · 按{}排序",
                                        ids.len(),
                                        self.list.order.label()
                                    )))
                                    .when(self.filter == 2 && !self.recent.is_empty(), |d| {
                                        d.child(tool_button(
                                            cx,
                                            "clear-recent",
                                            "清除记录",
                                            false,
                                            |s, _| s.clear_recent(),
                                        ))
                                    }),
                            ),
                    )
                    .when(room >= 260., |d| {
                        d.child(
                            row()
                                .id("details-toggle")
                                .h(px(30.))
                                .px_3()
                                .gap_1()
                                .rounded_full()
                                .bg(theme::surface())
                                .border_1()
                                .border_color(theme::color(LINE))
                                .text_size(theme::font(-1.))
                                .text_color(theme::color(SUB))
                                .cursor_pointer()
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .shadow_xs()
                                .hover(|h| {
                                    h.bg(theme::tool_bg()).text_color(theme::color(INK))
                                })
                                .child(if show { "收起详情 ›" } else { "‹ 展开详情" })
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.details_hidden = !s.details_hidden;
                                    cx.notify()
                                })),
                        )
                    }),
            )
            .child({
                let mut quick = row().flex_wrap().gap_1p5().mb_2p5();
                let (act_bg, act_fg, act_bd) = theme::filter_chip_active();
                for (fi, lbl, cnt) in [
                    (0usize, "全部", total_n),
                    (3usize, "待读", unread_n),
                    (5usize, "阅读中", reading_n),
                    (4usize, "已读", read_n),
                    (1usize, "星标", star_n),
                ] {
                    let active = !self.trash_view && self.filter == fi;
                    quick = quick.child(
                        row()
                            .id(("quick-chip", fi))
                            .h(px(28.))
                            .px_3()
                            .rounded_full()
                            .border_1()
                            .cursor_pointer()
                            .text_size(theme::font(-1.))
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .when(active, |d| {
                                d.bg(act_bg)
                                    .text_color(act_fg)
                                    .border_color(act_bd)
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .when(!active, |d| {
                                d.bg(theme::surface())
                                    .text_color(theme::color(SUB))
                                    .border_color(theme::color(LINE))
                                    .hover(|h| {
                                        h.bg(theme::tool_bg()).text_color(theme::color(INK))
                                    })
                            })
                            .child(format!("{lbl} ({cnt})"))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.filter_by(fi);
                                cx.notify()
                            })),
                    );
                }
                quick
            })
            .child(
                row()
                    .flex_wrap()
                    .gap_1p5()
                    .mb_2p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(140.))
                            .max_w(px(340.))
                            .bg(theme::pill_active())
                            .border_1()
                            .border_color(theme::color(LINE))
                            .rounded_lg()
                            .shadow_xs()
                            .overflow_hidden()
                            .child(self.query.clone()),
                    )
                    .child(self.filter_trigger(cx))
                    .child(
                        row()
                            .id("btn-global-search")
                            .h(px(32.))
                            .px(px(10.))
                            .rounded_lg()
                            .bg(theme::tool_bg())
                            .text_color(theme::color(INK))
                            .cursor_pointer()
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .hover(|d| d.bg(theme::tool_hover_bg()).text_color(theme::color(ACC)))
                            .child("全局检索")
                            .on_click(cx.listener(|s, _, w, cx| s.open_global_search(w, cx))),
                    )
                    .child(tool_button(cx, "btn-import-files", "导入文件", false, |s, cx| {
                        s.prompt_import(false, cx)
                    }))
                    .child(tool_button(cx, "btn-import-dir", "导入目录", false, |s, cx| {
                        s.prompt_import(true, cx)
                    }))
                    .child(tool_button(cx, "btn-meta-rank", "元数据与分级", false, |s, _| {
                        s.meta.modal_open = true;
                    }))
                    .child(tool_button(cx, "btn-open-graph", "关系图", false, |s, _| {
                        s.open_graph_modal();
                    }))
                    .child(primary_button(cx, "btn-translate-pdf", "论文翻译", |s, cx| {
                        s.open_translate_workbench_modal(s.selected, cx);
                    })),
            );
        let card_width = (width - left - if show { right } else { 0. } - 96.).max(220.);
        let font_px = f32::from(theme::font(2.));
        body = body
            .child(self.filter_strip(cx))
            .child(self.batch_failure_banner(cx))
            .child(self.list_bar(cx));
        let mut card_stream = col().flex_1().min_h_0().w_full();
        if ids.is_empty() {
            card_stream = card_stream.child(
                div()
                    .p_6()
                    .bg(theme::surface())
                    .rounded_xl()
                    .border_1()
                    .border_color(theme::color(LINE))
                    .child(muted("当前没有匹配的论文")),
            );
        } else {
            let len = ids.len();
            card_stream = card_stream.child(
                uniform_list(
                    "papers",
                    len,
                    cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                        range
                            .map(|ix| {
                                let id = ids[ix];
                                let p = &s.papers[id];
                                let meta = s.meta.cache.get(&p.uid);
                                let rank_txt = s
                                    .paper_ranking_hits(&p.uid)
                                    .iter()
                                    .find(|h| h.match_kind != metadata::MatchKind::FuzzyCandidate)
                                    .map(|h| h.rank.clone())
                                    .unwrap_or_default();
                                let cites = meta.and_then(|m| m.citations).unwrap_or(0);
                                let mut sub_parts: Vec<String> = Vec::new();
                                if let Some(m) = meta {
                                    if !m.authors.is_empty() {
                                        let joined = if m.authors.len() > 3 {
                                            format!("{} 等", m.authors[..3].join(", "))
                                        } else {
                                            m.authors.join(", ")
                                        };
                                        sub_parts.push(joined);
                                    }
                                    if let Some(y) = m.year {
                                        sub_parts.push(y.to_string());
                                    }
                                    if !m.venue.trim().is_empty() {
                                        sub_parts.push(m.venue.trim().to_owned());
                                    }
                                }
                                if sub_parts.is_empty() {
                                    if !p.topics.is_empty() {
                                        sub_parts.push(p.topics.join(" / "));
                                    }
                                    sub_parts.push(format!("入库 {}", p.date));
                                } else if !p.date.is_empty() && sub_parts.len() < 3 {
                                    sub_parts.push(p.date.clone());
                                }
                                let bib_line = sub_parts.join("  ·  ");
                                let selected = s.list.chosen.contains(&id)
                                    || (current == Some(id) && s.list.chosen.is_empty());
                                let sub_color = if selected {
                                    rgb(0xc8d9ec)
                                } else {
                                    theme::color(SUB)
                                };
                                let full_title = p.title.clone();
                                let show_tip = list::title_may_clip(
                                    &full_title,
                                    card_width,
                                    font_px,
                                    1,
                                );
                                let has_dual = p.path(1).is_some();
                                let mut pills = row()
                                    .gap_1p5()
                                    .overflow_hidden()
                                    .when(!rank_txt.is_empty(), |d| {
                                        d.child(rank_pill_el(&rank_txt, selected))
                                    })
                                    .child(
                                        div()
                                            .id(("status", id))
                                            .cursor_pointer()
                                            .flex_shrink_0()
                                            .child(status_pill_el(
                                                p.status.as_str(),
                                                selected,
                                                true,
                                            ))
                                            .on_click(cx.listener(
                                                move |s, e: &ClickEvent, w, cx| {
                                                    cx.stop_propagation();
                                                    s.keyboard.focus(w);
                                                    s.open_status(id, e.position());
                                                    cx.notify()
                                                },
                                            )),
                                    )
                                    .child(meta_pill_el(
                                        format!("PDF · {} 页", p.pages),
                                        selected,
                                    ));
                                if has_dual {
                                    pills = pills.child(meta_pill_el("双语", selected));
                                }
                                if cites > 0 {
                                    pills = pills
                                        .child(meta_pill_el(format!("引用 {cites}"), selected));
                                }
                                for tp in p.topics.iter().take(2) {
                                    pills = pills.child(meta_pill_el(short(tp, 16), selected));
                                }
                                div()
                                    .w_full()
                                    .pb_2()
                                    .h(theme::list_height(s.tools.prefs.density))
                                    .child(
                                        col()
                                            .id(("paper", id))
                                            .w_full()
                                            .h_full()
                                            .justify_between()
                                            .px_4()
                                            .py_2p5()
                                            .rounded_xl()
                                            .border_1()
                                            .on_drag(
                                                branch::PaperDrag(id, short(&p.title, 28)),
                                                |d, _, _, cx| cx.new(|_| d.clone()),
                                            )
                                            .cursor_pointer()
                                            .when(selected, |d| {
                                                d.bg(theme::navy())
                                                    .border_color(theme::navy())
                                                    .text_color(white())
                                                    .shadow_md()
                                            })
                                            .when(!selected, |d| {
                                                d.bg(theme::surface())
                                                    .border_color(theme::color(LINE))
                                                    .shadow_xs()
                                                    .hover(|h| {
                                                        h.bg(theme::row_hover_bg())
                                                            .border_color(theme::color(ACC))
                                                    })
                                            })
                                            .child(
                                                row()
                                                    .w_full()
                                                    .gap_2()
                                                    .justify_between()
                                                    .child(
                                                        div()
                                                            .id(("paper-title", id))
                                                            .flex_1()
                                                            .min_w_0()
                                                            .overflow_hidden()
                                                            .when(show_tip, move |d| {
                                                                let tip = full_title.clone();
                                                                d.tooltip(move |_, cx| {
                                                                    cx.new(|_| {
                                                                        list::TitleTooltip(
                                                                            tip.clone(),
                                                                        )
                                                                    })
                                                                    .into()
                                                                })
                                                            })
                                                            .child(
                                                                div()
                                                                    .w_full()
                                                                    .truncate()
                                                                    .text_size(theme::font(2.))
                                                                    .font_weight(
                                                                        FontWeight::SEMIBOLD,
                                                                    )
                                                                    .when(selected, |d| {
                                                                        d.text_color(white())
                                                                    })
                                                                    .child(p.title.clone()),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .id(("favorite", id))
                                                            .cursor_pointer()
                                                            .flex_shrink_0()
                                                            .px_1()
                                                            .hover(|d| {
                                                                d.text_color(theme::star_gold())
                                                            })
                                                            .text_size(theme::font(3.))
                                                            .text_color(if p.star {
                                                                theme::star_gold()
                                                            } else {
                                                                sub_color
                                                            })
                                                            .child(if p.star {
                                                                "★"
                                                            } else {
                                                                "☆"
                                                            })
                                                            .on_click(cx.listener(
                                                                move |s, e: &ClickEvent, _, cx| {
                                                                    cx.stop_propagation();
                                                                    if e.click_count() == 1 {
                                                                        s.toggle_favorite(id);
                                                                        cx.notify();
                                                                    }
                                                                },
                                                            )),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .w_full()
                                                    .truncate()
                                                    .text_size(theme::font(-1.))
                                                    .text_color(sub_color)
                                                    .child(bib_line),
                                            )
                                            .child(pills)
                                            .on_mouse_down(
                                                MouseButton::Middle,
                                                cx.listener(move |s, _, _, cx| {
                                                    cx.stop_propagation();
                                                    s.open_background(id);
                                                    cx.notify()
                                                }),
                                            )
                                            .on_mouse_down(
                                                MouseButton::Right,
                                                cx.listener(
                                                    move |s, e: &MouseDownEvent, w, cx| {
                                                        cx.stop_propagation();
                                                        s.open_row_menu(id, e.position, w);
                                                        cx.notify()
                                                    },
                                                ),
                                            )
                                            .on_click(cx.listener(
                                                move |s, e: &ClickEvent, w, cx| {
                                                    let m = e.modifiers();
                                                    let open = !m.control
                                                        && !m.shift
                                                        && e.click_count() == 2
                                                        && s.selected == Some(id);
                                                    s.keyboard.focus(w);
                                                    s.select_row(id, m.control, m.shift, cx);
                                                    if open {
                                                        s.tab(id);
                                                    }
                                                    cx.notify()
                                                },
                                            )),
                                    )
                            })
                            .collect()
                    }),
                )
                .track_scroll(self.list.scroll.clone())
                .size_full()
                .flex_1(),
            );
        }
        body = body.child(card_stream);
        row()
            .flex_1()
            .min_h_0()
            .bg(theme::canvas_bg())
            .when(!self.tools.prefs.hide_left, |d| {
                d.child(nav).child(
                    div()
                        .w(px(5.))
                        .h_full()
                        .bg(theme::sidebar_bg())
                        .cursor(CursorStyle::ResizeLeftRight)
                        .hover(|d| d.bg(theme::color(ACC)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, _, _, _| s.drag_left = true),
                        ),
                )
            })
            .child(if self.trash_view { self.trash_body(cx) } else { body })
            .when(show, |d| {
                let mut panel = col()
                    .id("details")
                    .overflow_y_scroll()
                    .h_full()
                    .w_full()
                    .gap_3();
                if let Some(id) = current {
                    let note = self.note_info(id);
                    let p = &self.papers[id];
                    let eyebrow = self
                        .meta
                        .cache
                        .get(&p.uid)
                        .map(|m| {
                            let mut parts = Vec::new();
                            if let Some(first) = m.authors.first() {
                                let who = if m.authors.len() > 1 {
                                    format!("{first} et al.")
                                } else {
                                    first.clone()
                                };
                                if let Some(y) = m.year {
                                    parts.push(format!("{who} ({y})"));
                                } else {
                                    parts.push(who);
                                }
                            } else if let Some(y) = m.year {
                                parts.push(y.to_string());
                            }
                            if !m.venue.trim().is_empty() {
                                parts.push(m.venue.trim().to_owned());
                            }
                            parts.join(" — ")
                        })
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| format!("文献详情 · {} 页", p.pages));
                    let modes = *self
                        .modes
                        .entry(id)
                        .or_insert_with(|| [p.path(0).is_some(), p.path(1).is_some(), p.path(2).is_some()]);
                    let title_text = p.title.clone();
                    let added_text = format!(
                        "入库时间　{}　 ·　{} 页",
                        p.added.replace('T', " "),
                        p.pages
                    );
                    let status_code = p.status.clone();
                    let topics_list = p.topics.clone();
                    let keywords_list = p.keywords.clone();
                    let summary_text = p.summary.clone();
                    let header_card = div()
                        .flex()
                        .w_full()
                        .bg(theme::surface())
                        .rounded_xl()
                        .border_1()
                        .border_color(theme::color(LINE))
                        .shadow_xs()
                        .overflow_hidden()
                        .child(div().w(px(4.)).flex_shrink_0().bg(theme::navy()))
                        .child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .p_4()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_size(theme::font(-1.))
                                        .text_color(theme::color(SUB))
                                        .truncate()
                                        .child(eyebrow),
                                )
                                .child(
                                    div()
                                        .text_size(theme::font(3.5))
                                        .font_weight(FontWeight::BOLD)
                                        .line_height(theme::font(8.))
                                        .child(title_text),
                                ),
                        );
                    let action_strip = div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(primary_button(
                            cx,
                            "open-original",
                            "打开原文",
                            move |s, _| s.open(id, 0),
                        ))
                        .when(!modes[0], |d| {
                            d.child(primary_button(
                                cx,
                                "reconnect-original",
                                "重连原文 PDF",
                                move |s, cx| s.prompt_reconnect_pdf(id, cx),
                            ))
                        })
                        .when(modes[1], |d| {
                            d.child(tool_button(
                                cx,
                                "open-dual",
                                "双语版",
                                false,
                                move |s, _| s.open(id, 1),
                            ))
                        })
                        .when(modes[2], |d| {
                            d.child(tool_button(
                                cx,
                                "open-mono",
                                "纯译文",
                                false,
                                move |s, _| s.open(id, 2),
                            ))
                        })
                        .when(modes[0], |d| {
                            d.child(tool_button(
                                cx,
                                "detail-translate-pdf",
                                "论文翻译",
                                false,
                                move |s, cx| {
                                    s.open_translate_workbench_modal(Some(id), cx);
                                },
                            ))
                        })
                        .child(tool_button(
                            cx,
                            "detail-open-graph",
                            "关系图",
                            false,
                            move |s, _| {
                                s.selected = Some(id);
                                s.open_graph_modal();
                            },
                        ))
                        .when(note.path.is_some(), |d| {
                            d.child(tool_button(
                                cx,
                                "open-obsidian",
                                "Obsidian",
                                false,
                                move |s, _| s.open_in_obsidian(id),
                            ))
                        });
                    let mut meta_card = col()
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
                                .gap_2()
                                .flex_wrap()
                                .child(status_pill_el(&status_code, false, false))
                                .child(muted(added_text)),
                        )
                        .child(self.detail_metadata_section(id, cx))
                        .child(
                            div()
                                .border_t_1()
                                .border_color(theme::color(LINE))
                                .pt_3()
                                .text_size(theme::font(-1.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::color(SUB))
                                .child("所属分支"),
                        );
                    for topic in &topics_list {
                        if let Some(i) = self.topics.iter().position(|t| t == topic) {
                            let topic_rm = topic.clone();
                            meta_card = meta_card.child(
                                row()
                                    .gap_1()
                                    .child(
                                        button(
                                            cx,
                                            ("detail-topic", i),
                                            topic.clone(),
                                            false,
                                            move |s, _| {
                                                s.filter_by(i + 6);
                                                s.branches_closed = false;
                                            },
                                        )
                                        .flex_1()
                                        .min_w_0(),
                                    )
                                    .child(
                                        div()
                                            .id(("detail-topic-rm", i))
                                            .cursor_pointer()
                                            .px_2()
                                            .h(px(28.))
                                            .flex()
                                            .items_center()
                                            .rounded_md()
                                            .text_size(theme::font(-1.))
                                            .text_color(theme::color(SUB))
                                            .hover(|d| {
                                                d.bg(theme::color(SOFT))
                                                    .text_color(theme::color(ACC))
                                            })
                                            .child("×")
                                            .on_click(cx.listener(move |s, _, _, cx| {
                                                s.remove_from_branch(
                                                    vec![id],
                                                    topic_rm.clone(),
                                                    cx,
                                                );
                                                cx.notify()
                                            })),
                                    ),
                            );
                        }
                    }
                    if topics_list.is_empty() {
                        meta_card = meta_card.child(muted("未分配专题"));
                    }
                    if !keywords_list.is_empty() {
                        meta_card = meta_card.child(muted("关键词").mt_1()).child(
                            div()
                                .line_height(theme::font(10.))
                                .child(keywords_list.join("  ·  ")),
                        );
                    }
                    if !summary_text.trim().is_empty() {
                        meta_card = meta_card
                            .child(muted("一句话总结").mt_1())
                            .child(div().line_height(theme::font(11.)).child(summary_text));
                    }
                    let mut note_card = col()
                        .w_full()
                        .bg(theme::surface())
                        .rounded_xl()
                        .border_1()
                        .border_color(theme::color(LINE))
                        .shadow_xs()
                        .p_4()
                        .gap_2p5()
                        .child(
                            div()
                                .text_size(theme::font(-1.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::color(SUB))
                                .child("笔记预览"),
                        );
                    if note.path.is_none() {
                        note_card = note_card.child(muted("未找到本地笔记文件"));
                    } else if note.preview.is_empty() {
                        note_card = note_card.child(muted("暂无笔记正文"));
                    } else {
                        note_card = note_card.child(
                            div()
                                .p_3()
                                .bg(theme::canvas_bg())
                                .rounded_lg()
                                .border_1()
                                .border_color(theme::color(LINE))
                                .text_size(theme::font(-1.))
                                .line_height(theme::font(7.))
                                .child(note.preview.clone()),
                        );
                    }
                    note_card = note_card.child(
                        div()
                            .border_t_1()
                            .border_color(theme::color(LINE))
                            .pt_3()
                            .text_size(theme::font(-1.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::color(SUB))
                            .child("双链关联"),
                    );
                    if note.links.is_empty() {
                        note_card = note_card.child(muted("暂无双链关联"));
                    } else {
                        for (i, link) in note.links.iter().enumerate() {
                            let target = link.target.clone();
                            let prefix = match target {
                                detail::LinkTarget::Paper(_) => "↗ ",
                                detail::LinkTarget::Note(_) => "📝 ",
                                detail::LinkTarget::Unresolved(_) => "· ",
                            };
                            note_card = note_card.child(
                                button(
                                    cx,
                                    ("detail-link", i),
                                    format!("{prefix}{}", short(&link.label, 38)),
                                    false,
                                    move |s, cx| s.open_note_link(&target, cx),
                                )
                                .w_full(),
                            );
                        }
                    }
                    panel = panel
                        .child(header_card)
                        .child(action_strip)
                        .child(meta_card)
                        .child(note_card);
                } else {
                    panel = panel.child(
                        div()
                            .p_5()
                            .bg(theme::surface())
                            .rounded_xl()
                            .border_1()
                            .border_color(theme::color(LINE))
                            .child(muted("请选择一篇论文查看详情")),
                    );
                }
                d.child(
                    div()
                        .w(px(6.))
                        .h_full()
                        .cursor(CursorStyle::ResizeLeftRight)
                        .hover(|d| d.bg(theme::color(SOFT)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, _, _, _| s.drag_details = true),
                        ),
                )
                .child(
                    div()
                        .w(px(right))
                        .h_full()
                        .flex_shrink_0()
                        .pt_4()
                        .pb_3()
                        .pr_4()
                        .child(panel),
                )
            })
            .into_any_element()
    }
}
impl Shelf {
    fn set_focus_mode(&mut self, on: bool, w: &mut Window) {
        self.focus_mode = on;
        self.focus_peek = false;
        self.zoom_menu = None;
        self.mode_menu = None;
        self.find_menu = None;
        if w.is_fullscreen() != on {
            w.toggle_fullscreen();
        }
    }
    fn reader_top(&self) -> f32 {
        if self.focus_mode {
            0.
        } else if self.annot_bar {
            PAPER_TOP + ANNOT_BAR_HEIGHT
        } else {
            PAPER_TOP
        }
    }
    fn reader(&mut self, width: f32, height: f32, dpi: f32, cx: &mut Context<Self>) -> AnyElement {
        let id = self.focus;
        let v = &self.views[&id];
        let count = self.sizes.get(&v.path).map_or(0, Vec::len);
        let current = v.page;
        let mode = v.mode;
        let zoom_pct = format!("{:.0}%", 100. * v.relative_zoom());
        let a = self.active.unwrap();
        let pair_active = self.right.is_none()
            && self.pair_view.as_ref().is_some_and(|(pid, _)| *pid == a);
        let focus_mode = self.focus_mode;
        let top_offset = self.reader_top();
        let nav_w = if self.reader_nav && !focus_mode { 224. } else { 0. };
        let panel_width = if focus_mode { 0. } else { self.notes_width(width) };
        let w = (width - panel_width - nav_w).max(40.);
        let h = if focus_mode {
            height.max(100.)
        } else {
            (height - top_offset - 30.).max(100.)
        };
        let stacked = self.stacked && self.right.is_some();
        let (fw, fh) = if self.right.is_none() && !pair_active {
            (w, h)
        } else if stacked {
            (w, (h - 6.) * self.split)
        } else {
            ((w - 6.) * self.split, h)
        };
        let mut group = if stacked { col() } else { row() };
        group = group.w(px(w)).h(px(h)).flex_shrink_0().child(self.pane(
            a,
            nav_w,
            top_offset,
            panel_width + nav_w,
            fw,
            fh,
            dpi,
            cx,
        ));
        if let Some(b) = self.right {
            let divider = if stacked {
                div().h(px(6.)).w_full().cursor(CursorStyle::ResizeUpDown)
            } else {
                div()
                    .w(px(6.))
                    .h_full()
                    .cursor(CursorStyle::ResizeLeftRight)
            };
            let (x, y) = if stacked {
                (0., fh + 6.)
            } else {
                (fw + 6., 0.)
            };
            group = group
                .child(
                    divider
                        .flex_shrink_0()
                        .bg(theme::color(LINE))
                        .hover(|d| d.bg(theme::color(ACC)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, e: &MouseDownEvent, _, cx| {
                                s.dragging = e.click_count != 2;
                                if !s.dragging {
                                    s.split = 0.5;
                                    cx.notify()
                                }
                            }),
                        ),
                )
                .child(self.pane(
                    b,
                    nav_w + x,
                    top_offset + y,
                    panel_width + nav_w,
                    w - x,
                    h - y,
                    dpi,
                    cx,
                ));
        } else if pair_active {
            let divider = div()
                .w(px(6.))
                .h_full()
                .flex_shrink_0()
                .bg(theme::color(LINE))
                .cursor(CursorStyle::ResizeLeftRight)
                .hover(|d| d.bg(theme::color(ACC)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, e: &MouseDownEvent, _, cx| {
                        s.dragging = e.click_count != 2;
                        if !s.dragging {
                            s.split = 0.5;
                            cx.notify()
                        }
                    }),
                );
            let px_left = nav_w + fw + 6.;
            let pair_w = (w - fw - 6.).max(40.);
            group = group
                .child(divider)
                .child(self.pair_pane(px_left, top_offset, pair_w, h, dpi, cx));
        }
        let layer = self.dock_layer(group, w, h, cx);
        let mut panes = row().w_full().overflow_hidden().h(px(h));
        if self.reader_nav && !focus_mode {
            panes = panes.child(self.reader_nav_panel(h, cx));
        }
        panes = panes.child(layer);
        if self.notes && !focus_mode {
            let notes = self.annot_sidebar(panel_width - 6., cx);
            panes = panes
                .child(
                    div()
                        .w(px(6.))
                        .h_full()
                        .flex_shrink_0()
                        .border_r_1()
                        .border_color(theme::color(LINE))
                        .cursor(CursorStyle::ResizeLeftRight)
                        .hover(|d| d.bg(theme::color(SOFT)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, e: &MouseDownEvent, _, cx| {
                                s.tools.drag_notes = e.click_count != 2;
                                if !s.tools.drag_notes {
                                    s.tools.prefs.notes_width = None;
                                    cx.notify()
                                }
                            }),
                        ),
                )
                .child(notes)
        }
        if focus_mode {
            let mut root = div().relative().w_full().h(px(h)).child(panes);
            if self.focus_peek {
                root = root.child(
                    row()
                        .absolute()
                        .top(px(8.))
                        .left(px((width / 2. - 120.).max(16.)))
                        .px_3()
                        .py_1()
                        .gap_2()
                        .rounded_md()
                        .bg(theme::surface())
                        .border_1()
                        .border_color(theme::color(LINE))
                        .shadow_md()
                        .child(muted(short(&self.papers[id].title, 20)))
                        .child(
                            div()
                                .id("exit-focus")
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .cursor_pointer()
                                .bg(theme::color(SOFT))
                                .text_color(theme::color(ACC))
                                .child("退出专注 (F11 / Esc)")
                                .on_click(cx.listener(|s, _, w, cx| {
                                    s.set_focus_mode(false, w);
                                    cx.notify();
                                })),
                        ),
                );
            }
            return root.into_any_element();
        }
        let v = &self.views[&id];
        let tools = row()
            .id("reader-tools")
            .w_full()
            .overflow_x_scroll()
            .h(px(TOOL_HEIGHT))
            .flex_shrink_0()
            .bg(theme::surface())
            .gap_1()
            .px_3()
            .border_b_1()
            .border_color(theme::color(LINE))
            .child(button(cx, "toggle-rnav", "目录", self.reader_nav, |s, _| {
                s.reader_nav = !s.reader_nav;
            }))
            .child(button(cx, "hist-back", "←", false, move |s, _| {
                if let Some(v) = s.views.get_mut(&id) {
                    v.go_back();
                }
                s.maybe_sync_pair(false);
            }))
            .child(button(cx, "hist-fwd", "→", false, move |s, _| {
                if let Some(v) = s.views.get_mut(&id) {
                    v.go_forward();
                }
                s.maybe_sync_pair(false);
            }))
            .child(button(cx, "prev", "‹", false, move |s, _| {
                if let Some(v) = s.views.get_mut(&id) {
                    let target = v.page.saturating_sub(1);
                    v.jump_to_page(target);
                }
                s.maybe_sync_pair(false);
            }))
            .child(
                div()
                    .w(px(46.))
                    .flex_shrink_0()
                    .border_1()
                    .border_color(theme::color(LINE))
                    .rounded_md()
                    .overflow_hidden()
                    .child(self.page_input.clone()),
            )
            .child(muted(format!("{}/{}", current + 1, count)).flex_shrink_0())
            .child(button(cx, "next", "›", false, move |s, _| {
                if let Some(v) = s.views.get_mut(&id) {
                    let target = v.page + 1;
                    v.jump_to_page(target);
                }
                s.maybe_sync_pair(false);
            }))
            .child(button(cx, "zoom-out", "−", false, move |s, _| {
                if let Some(v) = s.views.get_mut(&id) {
                    v.scale(1. / 1.12, v.width / 2., v.height / 2.);
                }
                s.maybe_sync_pair(false);
            }))
            .child(
                div()
                    .id("zoom-preset-trigger")
                    .flex_shrink_0()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .when(self.zoom_menu.is_some(), |d| {
                        d.bg(theme::color(SOFT)).text_color(theme::color(ACC))
                    })
                    .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                    .child(format!("{zoom_pct} ⌄"))
                    .on_click(cx.listener(|s, e: &ClickEvent, w, cx| {
                        cx.stop_propagation();
                        s.keyboard.focus(w);
                        s.mode_menu = None;
                        s.find_menu = None;
                        s.zoom_menu = if s.zoom_menu.is_some() {
                            None
                        } else {
                            Some(e.position())
                        };
                        cx.notify();
                    })),
            )
            .child(button(cx, "zoom-in", "＋", false, move |s, _| {
                if let Some(v) = s.views.get_mut(&id) {
                    v.scale(1.12, v.width / 2., v.height / 2.);
                }
                s.maybe_sync_pair(false);
            }))
            .child(button(cx, "hand", "抓手", self.hand, |s, _| {
                s.hand = !s.hand;
                if s.hand {
                    s.box_mode = false;
                    s.box_drag = None;
                }
                s.pan = None;
                s.selecting = false
            }))
            .child(
                div()
                    .id("mode-menu-trigger")
                    .flex_shrink_0()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .when(self.mode_menu.is_some() || pair_active, |d| {
                        d.bg(theme::color(SOFT)).text_color(theme::color(ACC))
                    })
                    .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                    .child(if pair_active {
                        if self.sync_scroll {
                            "原译对照 ⌄".to_owned()
                        } else {
                            "对照·解绑 ⌄".to_owned()
                        }
                    } else {
                        format!("{} ⌄", MODES[mode])
                    })
                    .on_click(cx.listener(|s, e: &ClickEvent, w, cx| {
                        cx.stop_propagation();
                        s.keyboard.focus(w);
                        s.zoom_menu = None;
                        s.find_menu = None;
                        s.mode_menu = if s.mode_menu.is_some() {
                            None
                        } else {
                            Some(e.position())
                        };
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("reader-status")
                    .flex_shrink_0()
                    .cursor_pointer()
                    .child(status_pill_el(self.papers[id].status.as_str(), false, true))
                    .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                        cx.stop_propagation();
                        s.keyboard.focus(w);
                        s.open_status(id, e.position());
                        cx.notify()
                    })),
            )
            .child(div().flex_1())
            .child(
                div()
                    .w(px(116.))
                    .flex_shrink_0()
                    .border_1()
                    .border_color(theme::color(LINE))
                    .rounded_md()
                    .overflow_hidden()
                    .child(self.find.clone()),
            )
            .when(!v.hit.is_empty(), |d| {
                d.child(
                    muted(if v.scanning {
                        "查找中…".to_owned()
                    } else if v.hits.is_empty() {
                        "0 / 0".to_owned()
                    } else {
                        format!("{} / {}", v.cursor + 1, v.hits.len())
                    })
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .px_1(),
                )
            })
            .child(button(cx, "search-prev", "‹", false, |s, cx| {
                s.search_prev(cx)
            }))
            .child(
                button(
                    cx,
                    "search",
                    if v.hits.is_empty() { "查找" } else { "›" },
                    false,
                    |s, cx| s.search(cx),
                )
                .on_click(cx.listener(|s, _, w, cx| s.find.focus_handle(cx).focus(w))),
            )
            .child(
                div()
                    .id("find-opt-trigger")
                    .flex_shrink_0()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .when(
                        self.find_menu.is_some()
                            || self.find_opts.case_sensitive
                            || self.find_opts.whole_word,
                        |d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)),
                    )
                    .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                    .child("Aa ⌄")
                    .on_click(cx.listener(|s, e: &ClickEvent, w, cx| {
                        cx.stop_propagation();
                        s.keyboard.focus(w);
                        s.zoom_menu = None;
                        s.mode_menu = None;
                        s.find_menu = if s.find_menu.is_some() {
                            None
                        } else {
                            Some(e.position())
                        };
                        cx.notify();
                    })),
            )
            .child(button(
                cx,
                "annot-bar-toggle",
                "批注",
                self.notes && (self.notes_tab == 0 || (self.notes_split && self.notes_bottom_tab == 0)),
                |s, _| {
                    s.annot_bar = false;
                    if s.notes && s.notes_tab == 0 && !s.notes_split {
                        s.notes = false;
                        s.box_mode = false;
                        s.box_drag = None;
                    } else {
                        s.notes = true;
                        s.notes_tab = 0;
                    }
                },
            ))
            .child(button(cx, "notes", "侧栏", self.notes, |s, _| {
                s.notes = !s.notes
            }))
            .child(
                div()
                    .id("focus-btn")
                    .flex_shrink_0()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                    .child("专注")
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.set_focus_mode(true, w);
                        cx.notify();
                    })),
            );
        col()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .child(tools)
            .when(self.annot_bar, |d| d.child(self.annot_toolbar(cx)))
            .child(panes)
            .into_any_element()
    }
    fn invalidate(&mut self, window: &mut Window) {
        let mut keep = HashSet::new();
        if let Some(prev) = &self.preview {
            keep.extend(prev.visible.iter().cloned());
        }
        if let Some((_, pv)) = &self.pair_view {
            keep.extend(pv.visible.iter().cloned());
        }
        for (id, v) in &mut self.views {
            if self.active == Some(*id) || self.right == Some(*id) {
                keep.extend(v.visible.iter().cloned())
            } else if !v.visible.is_empty() {
                v.cancel();
                v.clear_find();
                v.visible.clear()
            }
        }
        self.pending.retain(|k| keep.contains(k));
        let old: Vec<_> = self
            .tiles
            .keys()
            .filter(|k| {
                !keep.contains(k)
                    && !keep.iter().any(|n| {
                        k.clip.is_none()
                            && n.clip.is_none()
                            && n.path == k.path
                            && n.index == k.index
                            && !self.tiles.contains_key(n)
                    })
            })
            .cloned()
            .collect();
        for k in old {
            if let Some(t) = self.tiles.remove(&k) {
                let _ = window.drop_image(t.image);
            }
        }
    }
}
impl Render for Shelf {
    fn render(&mut self, win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        theme::set_palette(self.tools.prefs.palette);
        theme::select(
            self.tools.prefs.theme,
            win.appearance(),
            self.tools.prefs.font_size,
        );
        let size = win.viewport_size();
        let w = f32::from(size.width);
        let w = if w > 0. && w < 65536. { w } else { 1250. };
        let h = f32::from(size.height);
        let h = if h > 0. && h < 65536. { h } else { 800. };
        let top = self
            .tab_strip(w, cx)
            .when(!self.tools.settings && self.active.is_some(), |d| {
                d.child(button(
                    cx,
                    "split-x",
                    "左右",
                    self.right.is_some() && !self.stacked,
                    |s, _| s.split_view(false),
                ))
                .child(button(
                    cx,
                    "split-y",
                    "上下",
                    self.right.is_some() && self.stacked,
                    |s, _| s.split_view(true),
                ))
                .when(self.right.is_some(), |d| {
                    d.child(button(cx, "swap", "交换", false, |s, _| {
                        std::mem::swap(&mut s.active, &mut s.right)
                    }))
                    .child(button(cx, "merge", "合并", false, |s, _| s.merge()))
                })
            });
        #[cfg(windows)]
        let top = top.child(tabs::window_buttons(win.is_maximized()));
        let mut visible_docs: Vec<_> = [self.active, self.right]
            .into_iter()
            .flatten()
            .filter_map(|id| self.views.get(&id).map(|v| v.path.clone()))
            .collect();
        if let Some((_, pv)) = &self.pair_view {
            if !visible_docs.contains(&pv.path) {
                visible_docs.push(pv.path.clone());
            }
        }
        if let Some(prev) = &self.preview {
            if !visible_docs.contains(&prev.path) {
                visible_docs.push(prev.path.clone());
            }
        }
        for path in &visible_docs {
            if !self.sizes.contains_key(path)
                && !self.failed.contains(path)
                && self.loading.insert(path.clone())
            {
                let _ = self.tx.try_send(Job::Open(path.clone()));
            }
        }
        if visible_docs != self.visible_docs {
            let _ = self.tx.try_send(Job::Retain(visible_docs.clone()));
            self.visible_docs = visible_docs;
        }
        let body = if self.tools.settings {
            self.settings_page(cx)
        } else if self.active.is_none() {
            self.library(w, cx)
        } else {
            self.reader(w, h, win.scale_factor(), cx)
        };
        let preview_overlay = self
            .preview
            .is_some()
            .then(|| self.preview_modal(w, h, win.scale_factor(), cx));
        self.invalidate(win);
        let status = if self.tools.settings {
            self.tools.message.clone()
        } else if !self.error.is_empty() {
            self.error.clone()
        } else if self.active.is_some() {
            let v = &self.views[&self.focus];
            format!(
                "{}   ·   {}   ·   适宽比例 {:.0}%   ·   Shift + 滚轮横移   ·   中键拖动",
                short(&self.papers[self.focus].title, 42),
                MODES[v.mode],
                100. * v.relative_zoom()
            )
        } else {
            format!(
                "{} 篇文献    /    双击阅读    ·    Ctrl 多选    ·    Shift 连选    ·    点 ☆ 收藏    ·    Ctrl+Z 撤销状态或归类",
                self.papers.len()
            )
        };
        col()
            .size_full()
            .text_size(theme::font(0.))
            .text_color(theme::color(INK))
            .track_focus(&self.keyboard)
            .drag_over::<ExternalPaths>(|style, _, _, _| {
                style.border_2().border_color(theme::color(ACC))
            })
            .on_drop(cx.listener(|s, dropped: &ExternalPaths, _, cx| {
                let paths = dropped.paths().to_vec();
                if !paths.is_empty() {
                    if s.accept_dropped_external_pdf(&paths) {
                        cx.notify();
                        return;
                    }
                    if s.accept_dropped_ai_files(&paths) {
                        cx.notify();
                        return;
                    }
                    let has_dir = paths.iter().any(|p| p.is_dir());
                    s.import_paths(paths, has_dir, cx);
                }
            }))
            .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                if s.global_search.is_some() {
                    if s.global_search_key(&e.keystroke.key, w, cx) {
                        cx.stop_propagation();
                        cx.notify();
                    }
                    return;
                }
                if s.graph_modal_open {
                    if e.keystroke.key == "escape" {
                        s.graph_modal_open = false;
                        s.keyboard.focus(w);
                        cx.stop_propagation();
                        cx.notify();
                    }
                    return;
                }
                if s.import_dialog.is_some() {
                    if e.keystroke.key == "escape"
                        && s.import_dialog.as_ref().is_none_or(|d| !d.running)
                    {
                        s.import_dialog = None;
                        s.keyboard.focus(w);
                        cx.stop_propagation();
                        cx.notify();
                    }
                    return;
                }
                if s.meta.modal_open {
                    if e.keystroke.key == "escape" {
                        s.meta.modal_open = false;
                        s.keyboard.focus(w);
                        cx.stop_propagation();
                        cx.notify();
                    }
                    return;
                }
                if s.translate.api_modal_open {
                    if e.keystroke.key == "escape" {
                        s.translate.api_modal_open = false;
                        s.translate.api_modal_models_open = false;
                        s.keyboard.focus(w);
                        cx.stop_propagation();
                        cx.notify();
                    }
                    return;
                }
                if s.translate.progress_modal_open {
                    if e.keystroke.key == "escape" {
                        if s.translate.wb_open_dropdown.is_some() {
                            s.translate.wb_open_dropdown = None;
                        } else {
                            s.translate.progress_modal_open = false;
                            s.keyboard.focus(w);
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }
                    return;
                }
                if s.backup.modal_open {
                    if e.keystroke.key == "escape" {
                        s.backup.modal_open = false;
                        s.keyboard.focus(w);
                        cx.stop_propagation();
                        cx.notify();
                    }
                    return;
                }
                if s.filter_menu.is_some() && e.keystroke.key == "escape" {
                    s.filter_menu = None;
                    s.keyboard.focus(w);
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if s.branch_dialog.is_some() {
                    match e.keystroke.key.as_str() {
                        "enter" => {
                            s.submit_branch_dialog(w, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }
                        "escape" => {
                            s.branch_dialog = None;
                            s.keyboard.focus(w);
                            cx.stop_propagation();
                            cx.notify();
                        }
                        _ => {}
                    }
                    return;
                }
                if s.branch_menu.is_some() {
                    if e.keystroke.key == "escape" {
                        s.branch_menu = None;
                        s.keyboard.focus(w);
                        cx.stop_propagation();
                        cx.notify();
                    }
                    return;
                }
                if s.preview.is_some() {
                    if s.preview_key(&e.keystroke.key, w) {
                        cx.stop_propagation();
                        cx.notify();
                    }
                    return;
                }
                let mods = e.keystroke.modifiers;
                let no_modal = !s.tools.settings
                    && s.menu.is_none()
                    && s.picker.is_none()
                    && s.branch_dialog.is_none()
                    && s.branch_menu.is_none();
                if no_modal
                    && mods.control
                    && !mods.shift
                    && !mods.alt
                    && !mods.platform
                    && e.keystroke.key.eq_ignore_ascii_case("z")
                {
                    if s.active.is_some() && s.undo_note_edit(cx) {
                        s.status_popup = None;
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    if s.keyboard.is_focused(w) && !s.list.undo.is_empty() {
                        s.status_popup = None;
                        s.undo_edit(cx);
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                }
                if no_modal
                    && mods.control
                    && !mods.alt
                    && !mods.platform
                    && ((e.keystroke.key.eq_ignore_ascii_case("y") && !mods.shift)
                        || (e.keystroke.key.eq_ignore_ascii_case("z") && mods.shift))
                    && s.active.is_some()
                    && s.redo_note_edit(cx)
                {
                    s.status_popup = None;
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if s.status_popup.is_some() {
                    s.status_key(&e.keystroke.key);
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                let m = e.keystroke.modifiers;
                if s.active.is_none()
                    && !s.tools.settings
                    && s.menu.is_none()
                    && s.picker.is_none()
                    && s.branch_dialog.is_none()
                    && s.branch_menu.is_none()
                    && s.keyboard.is_focused(w)
                    && s.library_key(e, w, cx)
                {
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if !s.tools.settings
                    && s.active.is_some()
                    && s.keyboard.is_focused(w)
                    && s.menu.is_none()
                    && s.picker.is_none()
                    && !m.alt
                    && !m.control
                    && !m.platform
                    && !cx.has_active_drag()
                    && s.views
                        .get_mut(&s.focus)
                        .is_some_and(|v| v.nudge(&e.keystroke.key, m.shift))
                {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                let key = e.keystroke.key.as_str();
                if s.menu.is_some() {
                    s.menu_key(key, w, cx);
                    return;
                }
                if s.picker.is_some() {
                    s.picker_key(key, w, cx);
                    return;
                }
                if s.note_line_input.focus_handle(cx).is_focused(w)
                    && s.note_handle_shortcut(e, w, cx)
                {
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if s.topic_line_input.focus_handle(cx).is_focused(w)
                    && s.topic_handle_key(e, w, cx)
                {
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if s.shortcut(e, w, cx) {
                    cx.stop_propagation();
                    return;
                }
                if s.tools.settings
                    && !(e.keystroke.modifiers.control
                        && matches!(
                            key,
                            "tab" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"
                        ))
                {
                    if key == "escape" {
                        s.exit_settings();
                        s.keyboard.focus(w);
                        cx.notify()
                    }
                    return;
                }
                if e.keystroke.modifiers.control {
                    match key {
                        "s" if s.active.is_some() => {
                            let _ = s.sync_note_editing_line_from_input(cx);
                            s.flush_note_save_sync(false);
                            s.flush_topic_note_sync(cx);
                        }
                        "c" if s.keyboard.is_focused(w) => s.copy_selection(cx),
                        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" => {
                            let index = if key == "9" {
                                s.tabs.len().saturating_sub(1)
                            } else {
                                key.as_bytes()[0] as usize - 49
                            };
                            if let Some(&id) = s.tabs.get(index) {
                                s.switch_tab(id)
                            }
                        }
                        "tab" if !s.tabs.is_empty() => {
                            let n = s.tabs.len() + usize::from(s.tools.tab_open);
                            let i = if s.tools.settings {
                                Some(s.tabs.len())
                            } else {
                                s.active
                                    .and_then(|_| s.tabs.iter().position(|&i| i == s.focus))
                            };
                            let next = i.map_or(0, |i| {
                                (i + if e.keystroke.modifiers.shift {
                                    n - 1
                                } else {
                                    1
                                }) % n
                            });
                            if next == s.tabs.len() {
                                s.show_settings(w, cx)
                            } else {
                                s.switch_tab(s.tabs[next]);
                                s.keyboard.focus(w)
                            }
                        }
                        _ => return,
                    }
                } else if key == "f11" && s.active.is_some() && !s.tools.settings {
                    let next = !s.focus_mode;
                    s.set_focus_mode(next, w);
                } else if e.keystroke.modifiers.alt
                    && !e.keystroke.modifiers.control
                    && s.active.is_some()
                    && !s.tools.settings
                {
                    match key {
                        "left" => {
                            if let Some(v) = s.views.get_mut(&s.focus) {
                                v.go_back();
                            }
                            s.maybe_sync_pair(false);
                        }
                        "right" => {
                            if let Some(v) = s.views.get_mut(&s.focus) {
                                v.go_forward();
                            }
                            s.maybe_sync_pair(false);
                        }
                        "s" => {
                            s.snip_mode = !s.snip_mode;
                            if s.snip_mode {
                                s.box_mode = false;
                                s.hand = false;
                                s.pan = None;
                                s.selecting = false;
                                s.selection = None;
                                s.error = "截屏模式：在 PDF 上拖选区域松开后自动插入笔记（带页码链接，Esc 取消）".into();
                            } else {
                                s.box_drag = None;
                                s.error.clear();
                            }
                        }
                        _ => return,
                    }
                } else if key == "enter"
                    && s.page_input.focus_handle(cx).is_focused(w)
                    && s.active.is_some()
                {
                    s.apply_page_input(w, cx)
                } else if key == "enter"
                    && s.zoom_input.focus_handle(cx).is_focused(w)
                    && s.active.is_some()
                {
                    s.apply_zoom_input(w, cx)
                } else if key == "enter"
                    && s.note_line_input.focus_handle(cx).is_focused(w)
                    && s.note_editor.is_some()
                {
                    s.note_insert_newline(w, cx)
                } else if key == "enter"
                    && s.annot_edit_input.focus_handle(cx).is_focused(w)
                    && s.editing_annot.is_some()
                {
                    s.submit_edit_annot(w, cx)
                } else if key == "enter" && s.ai_input.focus_handle(cx).is_focused(w) {
                    s.send_ai_prompt(None, cx)
                } else if key == "enter"
                    && s.find.focus_handle(cx).is_focused(w)
                    && s.active.is_some()
                {
                    if e.keystroke.modifiers.shift {
                        s.search_prev(cx)
                    } else {
                        s.search(cx)
                    }
                } else if key == "escape" {
                    if s.note_line_input.focus_handle(cx).is_focused(w) {
                        if s.sync_note_editing_line_from_input(cx) {
                            s.mark_note_dirty_and_schedule(cx);
                        }
                        if let Some(ed) = &mut s.note_editor {
                            ed.editing_line = None;
                        }
                        s.keyboard.focus(w);
                        cx.notify();
                        return;
                    }
                    if s.topic_line_input.focus_handle(cx).is_focused(w) {
                        s.flush_topic_note_sync(cx);
                        s.topic_note.editing_line = None;
                        s.keyboard.focus(w);
                        cx.notify();
                        return;
                    }
                    if s.zoom_menu.take().is_some()
                        || s.mode_menu.take().is_some()
                        || s.find_menu.take().is_some()
                        || s.filter_menu.take().is_some()
                        || s.ai.open_menu.take().is_some()
                        || std::mem::take(&mut s.ai.show_history)
                        || std::mem::take(&mut s.ai.show_skills)
                    {
                        s.keyboard.focus(w);
                        cx.notify();
                        return;
                    }
                    if s.focus_mode {
                        s.set_focus_mode(false, w);
                    }
                    cx.stop_active_drag(w);
                    s.ghost = None;
                    s.pan = None;
                    s.hand = false;
                    s.annot_tool = None;
                    s.box_mode = false;
                    s.snip_mode = false;
                    s.box_drag = None;
                    s.editing_annot = None;
                    s.flash_rect = None;
                    s.keyboard.focus(w);
                    s.selection = None;
                    s.translate.word_card = None;
                    s.translate.exit_guard_open = false;
                    s.error.clear()
                } else {
                    return;
                }
                cx.notify()
            }))
            .font_family("Microsoft YaHei UI")
            .bg(theme::canvas_bg())
            .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                if s.focus_mode && s.active.is_some() {
                    let peek = f32::from(e.position.y) < 42.;
                    if s.focus_peek != peek {
                        s.focus_peek = peek;
                        cx.notify();
                    }
                }
                if s.move_pan(e) {
                    cx.notify();
                    return;
                }
                if e.pressed_button != Some(MouseButton::Left) {
                    s.dragging = false;
                    s.tools.drag_notes = false;
                    s.drag_details = false;
                    s.drag_left = false;
                    if s.selecting {
                        s.selecting = false;
                        s.refresh_word_card();
                        s.maybe_auto_translate_offline_selection(cx);
                        cx.notify();
                    }
                    return;
                }
                let x = f32::from(e.position.x);
                if s.dragging {
                    let nav_w = if s.reader_nav && !s.focus_mode { 224. } else { 0. };
                    let notes_w = if s.focus_mode { 0. } else { s.notes_width(w) };
                    let f = if s.stacked {
                        let top_off = s.reader_top();
                        let bot_off = if s.focus_mode { 6. } else { 36. };
                        (f32::from(e.position.y) - top_off - 3.) / (h - top_off - bot_off).max(1.)
                    } else {
                        (x - nav_w - 3.) / (w - nav_w - notes_w - 6.).max(1.)
                    };
                    s.split = f.clamp(0.24, 0.76);
                    cx.notify()
                }
                if s.tools.drag_notes {
                    s.tools.prefs.notes_width =
                        Some((w - x + 3.).clamp(220., (w - 610.).clamp(220., 620.)));
                    cx.notify()
                }
                if s.drag_details {
                    s.details_width = (w - x).clamp(260., (w - s.sidebar - 415.).clamp(260., 620.));
                    cx.notify();
                }
                if s.drag_left {
                    s.sidebar = x.clamp(178., 390.);
                    cx.notify()
                }
            }))
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|s, _, _, cx| {
                    s.pan = None;
                    cx.notify()
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    if s.pan.take().is_some() {
                        cx.notify()
                    }
                    s.dragging = false;
                    if s.ghost.take().is_some() {
                        cx.notify()
                    }
                    if s.selecting {
                        s.selecting = false;
                        if let Some(kind) = s.annot_tool {
                            if s.selection_info().is_some() {
                                let rgba = annot::COLORS[s.annot_color.min(annot::COLORS.len() - 1)].1;
                                let open_edit = matches!(kind, pdf::AnnotKind::Text);
                                s.create_text_annot(kind, rgba, String::new(), open_edit, w, cx);
                            }
                        } else {
                            s.refresh_word_card();
                            s.maybe_auto_translate_offline_selection(cx);
                        }
                        cx.notify();
                    }
                    if s.box_drag.take().is_some() {
                        cx.notify()
                    }
                    s.tools.drag_notes = false;
                    s.drag_details = false;
                    s.drag_left = false
                }),
            )
            .when(!(self.focus_mode && self.active.is_some() && !self.tools.settings), |d| {
                d.child(top)
            })
            .child(body)
            .when(!(self.focus_mode && self.active.is_some() && !self.tools.settings), |d| {
                d.child(
                    row()
                        .h(px(30.))
                        .flex_shrink_0()
                        .bg(theme::sidebar_bg())
                        .px_4()
                        .border_t_1()
                        .border_color(theme::color(LINE))
                        .child(self.backup_status_badge(cx))
                        .when_some(self.translate_statusbar_badge(cx), |d, pill| d.child(pill))
                        .child(muted(status).truncate().flex_1().min_w_0())
                        .child(
                            row()
                                .id("commands")
                                .cursor_pointer()
                                .px_3()
                                .h_full()
                                .hover(|d| d.bg(theme::color(SOFT)))
                                .child(muted(format!("命令   {}", self.shortcut_hint("palette"))))
                                .on_click(cx.listener(|s, _, w, cx| s.show_commands(w, cx))),
                        )
                        .child(
                            row()
                                .id("prefs")
                                .cursor_pointer()
                                .px_3()
                                .h_full()
                                .hover(|d| d.bg(theme::color(SOFT)))
                                .child(muted("设置"))
                                .on_click(cx.listener(|s, _, w, cx| s.show_settings(w, cx))),
                        ),
                )
            })
            .relative()
            .when_some(preview_overlay, |d, modal| d.child(modal))
            .when(self.picker.is_some(), |d| d.child(self.picker_view(cx)))
            .when(self.global_search.is_some(), |d| {
                d.child(self.global_search_modal(cx))
            })
            .when(self.import_dialog.is_some(), |d| {
                d.child(self.import_dialog_view(cx))
            })
            .when(self.meta.modal_open, |d| {
                d.child(self.metadata_ranking_modal(cx))
            })
            .when_some(self.backup_hover_popover(), |d, pop| d.child(pop))
            .when(self.backup.modal_open, |d| d.child(self.backup_modal(cx)))
            .when(self.branch_dialog.is_some(), |d| {
                d.child(self.branch_dialog_view(cx))
            })
            .when_some(self.zoom_menu, |d, pos| {
                d.child(self.zoom_menu_view(pos, w, h, cx))
            })
            .when_some(self.mode_menu, |d, pos| {
                d.child(self.mode_menu_view(pos, w, h, cx))
            })
            .when_some(self.find_menu, |d, pos| {
                d.child(self.find_menu_view(pos, w, h, cx))
            })
            .when_some(self.filter_menu, |d, pos| {
                d.child(self.filter_menu_view(pos, w, h, cx))
            })
            .when_some(self.status_popup, |d, m| {
                d.child(self.status_menu(m, w, h, cx))
            })
            .when_some(self.branch_menu, |d, m| {
                d.child(self.branch_menu_view(m, w, h, cx))
            })
            .when_some(self.menu, |d, m| d.child(self.context_menu(m, w, h, cx)))
            .when_some(self.translate_progress_modal(cx), |d, m| d.child(m))
            .when_some(self.translate_api_config_modal(cx), |d, m| d.child(m))
            .when_some(self.translate_exit_guard_modal(cx), |d, m| d.child(m))
            .when_some(self.graph_modal(cx), |d, m| d.child(m))
            .when_some(self.connector_toast.clone(), |d, (pid, title, topic)| {
                d.child(
                    div()
                        .id("connector-import-toast")
                        .absolute()
                        .right(px(18.))
                        .bottom(px(42.))
                        .w(px(340.))
                        .p_3()
                        .rounded_lg()
                        .bg(theme::surface())
                        .border_1()
                        .border_color(theme::color(LINE))
                        .border_l_4()
                        .border_color(theme::color(ACC))
                        .shadow_lg()
                        .occlude()
                        .child(
                            col()
                                .gap_1p5()
                                .child(
                                    row()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_size(theme::font(-2.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(theme::color(ACC))
                                                .child(match &topic {
                                                    Some(t) => format!("浏览器已入库 · {t}"),
                                                    None => "浏览器已入库新论文".to_owned(),
                                                }),
                                        )
                                        .child(
                                            div()
                                                .id("connector-toast-close")
                                                .px_1()
                                                .cursor_pointer()
                                                .text_size(theme::font(-1.5))
                                                .text_color(theme::color(SUB))
                                                .hover(|d| d.text_color(theme::color(INK)))
                                                .child("×")
                                                .on_click(cx.listener(|s, _, _, cx| {
                                                    cx.stop_propagation();
                                                    s.connector_toast = None;
                                                    cx.notify();
                                                })),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(theme::font(-1.))
                                        .text_color(theme::color(INK))
                                        .child(short(&title, 64)),
                                )
                                .child(
                                    row()
                                        .justify_end()
                                        .gap_2()
                                        .child(
                                            div()
                                                .id("connector-toast-open")
                                                .px_2p5()
                                                .py_1()
                                                .rounded_md()
                                                .bg(theme::color(ACC))
                                                .text_color(rgb(0xffffff))
                                                .text_size(theme::font(-1.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .cursor_pointer()
                                                .hover(|d| d.opacity(0.9))
                                                .child("立即阅读")
                                                .on_click(cx.listener(move |s, _, _, cx| {
                                                    cx.stop_propagation();
                                                    s.connector_toast = None;
                                                    s.open(pid, 0);
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        ),
                )
            })
    }
}
fn main() {
    #[cfg(windows)]
    if std::env::args().len() == 1 {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn FreeConsole() -> i32;
        }
        unsafe {
            FreeConsole();
        }
    }
    if std::env::args().any(|a| a == "--verify") {
        let papers = library::read().unwrap();
        let mut pdf = pdf::Engine::new().unwrap();
        println!(
            "{} records, {} local PDFs",
            papers.len(),
            papers.iter().filter(|p| p.path(0).is_some()).count()
        );
        let p = papers
            .iter()
            .find(|p| p.path(1).is_some())
            .or_else(|| papers.first())
            .expect("No sample PDF");
        for mode in 0..3 {
            if let Some(path) = p.path(mode) {
                let sizes = pdf.sizes(&path).unwrap();
                println!("mode {}: {} pages", mode, sizes.len());
                for width in [1050, 1400, 1700, 1950] {
                    let start = std::time::Instant::now();
                    let r = pdf.page(&path, 0, width).unwrap();
                    assert_eq!(r.boxes.len(), r.text.chars().count());
                    assert!(r.boxes.iter().any(|b| b[2] > b[0]));
                    assert!(r.data.chunks_exact(4).any(|p| p[0] < 100));
                    println!(
                        "{}x{} {} chars, {} annotations, {}ms",
                        r.width,
                        r.height,
                        r.boxes.len(),
                        r.notes.len(),
                        start.elapsed().as_millis()
                    )
                }
            }
        }
        return;
    }
    Application::new().run(|cx| {
        input::bind(cx);
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1250.), px(800.)), cx);
        let smoke = std::env::args().any(|a| a == "--smoke");
        let shell = cx
            .open_window(
                WindowOptions {
                    show: !smoke,
                    focus: !smoke,
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(1020.), px(600.))),
                    titlebar: Some(TitlebarOptions {
                        appears_transparent:cfg!(windows),
                        title: Some("PaperShelf Native  ·  技术预览".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                |w, cx| {
                    #[cfg(windows)]
                    frame::install(w);
                    let s = cx.new(Shelf::new);
                    w.observe_window_appearance(|win,_|win.refresh()).detach();
                    if !smoke {
                        s.update(cx, |s, cx| s.enable_session(cx));
                        let weak = s.downgrade();
                        w.on_window_should_close(cx, move |_, cx| {
                            weak.update(cx, |s, cx| {
                                if s.translate.has_active_full_jobs()
                                    && !s.translate.allow_close_with_jobs
                                {
                                    s.translate.exit_guard_open = true;
                                    cx.notify();
                                    return false;
                                }
                                s.flush_note_save_sync(false);
                                if let Err(e) = s.persist() {
                                    eprintln!("{e}")
                                }
                                true
                            })
                            .unwrap_or(true)
                        });
                    }
                    s.read(cx).keyboard.focus(w);
                    s
                },
            )
            .unwrap();
        if smoke {
            shell
                .update(cx, |_, w, _| w.resize(size(px(1250.), px(800.))))
                .unwrap();
            cx.spawn(async move |cx| {
                let mut step = 0;
                let mut prev = 0.;let mut before_drag=0.;
                let mut term = String::new();
                let mut paper = 0;
                let mut other = 1;
                for _ in 0..100 {
                    gpui::Timer::after(std::time::Duration::from_millis(150)).await;
                    AnyWindowHandle::from(shell)
                        .update(cx, |_, w, cx| w.draw(cx).clear())
                        .unwrap();
                    if step==6 {
                        AnyWindowHandle::from(shell).update(cx,|_,w,cx|{
                            w.dispatch_keystroke(Keystroke::parse("right").unwrap(),cx);
                            w.dispatch_keystroke(Keystroke::parse("shift-left").unwrap(),cx);
                        }).unwrap();
                    }
                    if let Some(key)=match step{28=>Some("ctrl-p"),29=>Some("enter"),30=>Some("ctrl-,"),31=>Some("ctrl-t"),32=>Some("ctrl-j"),33=>Some("ctrl-,"),34|35=>Some("ctrl-j"),36|40=>Some("ctrl-w"),38=>Some("ctrl-j"),39=>Some("ctrl-f"),41=>Some("ctrl-a"),_=>None}{
                        AnyWindowHandle::from(shell).update(cx,|_,w,cx|{w.dispatch_keystroke(Keystroke::parse(key).unwrap(),cx);}).unwrap();
                    }
                    #[cfg(windows)]
                    if (7..=9).contains(&step) || (14..=20).contains(&step) || matches!(step,22|24|25|26|27|37) {
                        AnyWindowHandle::from(shell)
                            .update(cx, |_, w, _| smoke_drag(w, step))
                            .unwrap();
                        gpui::Timer::after(std::time::Duration::from_millis(110)).await;
                    }
                    shell
                        .update(cx, |s, w, cx| {
                            if !s.error.is_empty() && s.error != "正在查找…" {
                                panic!("{}", s.error)
                            }
                            let ready =
                                !s.tiles.is_empty() && s.pending.is_empty() && s.loading.is_empty();
                            match step {
                                0 => {
                                    println!("Library {}", s.papers.len());
                                    paper = s
                                        .papers
                                        .iter()
                                        .position(|p| p.path(1).is_some())
                                        .expect("missing bilingual fixture");
                                    other = usize::from(paper == 0);
                                    s.query.update(cx, |q, cx| {
                                        q.replace_and_mark_text_in_range(None, "nao", None, w, cx);
                                        q.replace_text_in_range(None, "脑电", w, cx);
                                        assert_eq!(q.content.as_ref(), "脑电");
                                    });
                                    println!("Chinese composition OK");
                                }
                                1 => s.tab(paper),
                                2 if ready => {
                                    println!("Original ready");
                                    term = s
                                        .tiles
                                        .iter()
                                        .find(|(k, _)| k.index == 0 && k.clip.is_none())
                                        .unwrap()
                                        .1
                                        .search_sample();
                                    s.find.update(cx, |f, cx| {
                                        f.replace_text_in_range(None, &term, w, cx)
                                    });
                                    s.search(cx)
                                }
                                3 if s.views[&paper].hit == term && !s.views[&paper].scanning => {
                                    let total=s.views[&paper].hits.len();
                                    assert!(total>0);
                                    let first=s.views[&paper].cursor;
                                    s.search(cx);
                                    assert_eq!(s.views[&paper].cursor,(first+1)%total);
                                    s.views.get_mut(&paper).unwrap().cursor=total-1;
                                    s.search(cx);
                                    assert_eq!(s.views[&paper].cursor,0);
                                    println!("Find navigation OK {total}");
                                    println!("Search OK");
                                    s.open(paper, 1)
                                }
                                4 if ready => {
                                    println!("Bilingual ready");
                                    s.views.get_mut(&paper).unwrap().scale(4., 200., 220.)
                                }
                                5 if ready => {
                                    let view = &s.views[&paper];
                                    println!(
                                        "width={} z={} visible={:?}",
                                        view.width,
                                        view.zoom,
                                        view.visible
                                            .iter()
                                            .map(|k| (k.width, k.clip.is_some()))
                                            .collect::<Vec<_>>()
                                    );
                                    let n = s.tiles.keys().filter(|k| k.clip.is_some()).count();
                                    if n == 0 {
                                        cx.notify();
                                        return;
                                    }
                                    println!("400% zoom ready, {n} detail tiles");
                                    s.keyboard.focus(w);
                                    prev = s.views[&paper].x;
                                }
                                6 => {
                                    assert_eq!(s.views[&paper].x,prev+8.);
                                    prev+=8.;
                                    println!("Reader arrow and fine step OK");
                                    s.views.get_mut(&paper).unwrap().wheel(-108., 0., true);
                                    assert_eq!(s.views[&paper].x, prev + 108.);
                                    prev += 108.;
                                }
                                7..=9 => {
                                    let x = s.views[&paper].x;
                                    println!("Input {step} from {prev} to {x}");
                                    match step {
                                        7 | 8 => assert!((x - prev + 45.).abs() < 2.),
                                        _ => assert!((x - prev - 177.).abs() < 5.),
                                    }
                                    prev = x;
                                    s.hand = step == 7;
                                }
                                10 if ready => {
                                    s.tab(other);
                                    s.right = Some(paper)
                                }
                                11 if ready && s.tiles.len() >= 2 => {
                                    println!("Split ready");
                                    s.drop_paper(paper,other,0.02,0.5);
                                    assert_eq!(s.active,Some(paper));
                                    assert!(!s.stacked);
                                    s.drop_paper(paper,other,0.98,0.5);
                                    assert_eq!(s.right,Some(paper));
                                    s.drop_paper(paper,other,0.5,0.02);
                                    assert!(s.stacked && s.active==Some(paper));
                                    s.drop_paper(paper,other,0.5,0.98);
                                    assert!(s.stacked && s.right==Some(paper));
                                    s.switch_tab(other);
                                    assert_eq!(s.right,Some(paper));
                                    s.split = 0.43;
                                    let v = s.views.get_mut(&paper).unwrap();
                                    v.page = 3;
                                    v.jump = true;
                                    s.focus = paper;
                                }
                                12 if ready && s.views[&paper].page == 3 => {
                                    let file = std::env::temp_dir().join(format!(
                                        "ps-session-{}-{}.json",
                                        std::process::id(),
                                        std::time::SystemTime::now()
                                            .duration_since(std::time::UNIX_EPOCH)
                                            .unwrap()
                                            .as_nanos()
                                    ));
                                    s.branches_closed = true;
                                    s.details_width = 318.;
                                    s.pins.insert(paper);s.locks.insert(other);s.state_file = Some(file.clone());
                                    s.persist().unwrap();
                                    s.persist().unwrap();
                                    s.locks.clear();let expected = s.views[&paper].position();
                                    s.close(paper);
                                    s.close(other);
                                    s.history = Default::default();
                                    s.split = 0.5;s.stacked=false;
                                    s.sizes.clear();
                                    s.modes.clear();
                                    s.recent.clear();
                                    s.branches_closed = false;
                                    s.details_width = 350.;
                                    s.restore(file.clone());
                                    assert!(s.pins.remove(&paper));assert!(s.locks.remove(&other));
                                    println!("Saved pin and lock OK");
                                    assert!(s.branches_closed);
                                    assert_eq!(s.details_width, 318.);
                                    s.filter = 2;
                                    assert_eq!(s.library_ids(""), vec![other, paper]);
                                    if let Some(t) = s.topics.first() {
                                        s.filter = 6;
                                        let ids = s.library_ids("");
                                        assert!(!ids.is_empty());
                                        assert!(
                                            ids.iter().all(|&i| s.papers[i].topics.contains(t))
                                        );
                                        s.branches_closed = false;
                                        assert_eq!(s.library_ids(""), ids);
                                    }
                                    s.filter = 0;
                                    println!("Recent order, branch filter and details width OK");
                                    std::fs::remove_file(file).unwrap();
                                    s.state_file = None;
                                    assert_eq!(s.active, Some(other));
                                    assert_eq!(s.right, Some(paper));
                                    assert_eq!(s.focus, paper);
                                    assert_eq!(s.tabs, vec![paper, other]);
                                    assert_eq!(s.split, 0.43);assert!(s.stacked);
                                    let p = s.views[&paper].position();
                                    assert_eq!(p.mode, 1);
                                    assert_eq!(p.page, 3);
                                    assert_eq!(p.zoom, 4.);
                                    assert!((p.horizontal - expected.horizontal).abs() < 0.001);
                                    assert!((p.vertical - expected.vertical).abs() < 0.001);
                                }
                                13 if ready && s.tiles.len() >= 2 => {
                                    assert_eq!(s.views[&paper].page, 3);
                                    assert_eq!(s.views[&paper].width,s.views[&other].width);
                                    assert!(s.views[&paper].height>s.views[&other].height);
                                    s.merge();
                                    assert_eq!(s.active,Some(paper));
                                    assert!(s.right.is_none());
                                    s.drop_paper(other,paper,0.5,0.5);
                                    assert_eq!(s.active,Some(other));
                                    assert!(s.right.is_none());
                                    println!("Four edges, center, focus, merge and restored vertical split OK");
                                }
                                14..=19 if cfg!(windows) => {
                                    let expected=["上方分屏","左侧分屏","右侧分屏","替换当前论文","","下方分屏"][(step-14) as usize];
                                    println!("Pointer step {step} {:?}",s.ghost);
                                    assert_eq!(s.ghost.map(|g|g.label).unwrap_or(""),expected);
                                }
                                14..=19=>{}
                                20=>{
                                    if cfg!(windows){
                                        assert!(s.ghost.is_none());
                                        assert!(s.stacked && s.right==Some(paper));
                                        println!("Native tab drag preview and drop OK");
                                    }
                                    s.close(paper);s.close(other)
                                }
                                21 if s.tiles.is_empty() && s.visible_docs.is_empty() => { s.tab(paper); }
                                22=>{
                                    if !cfg!(windows){s.show_picker(w,cx)}
                                    assert!(s.picker.is_some(),"plus click missed");
                                    let text=s.papers[other].title.clone();
                                    s.picker.as_ref().unwrap().update(cx,|q,cx|q.replace_text_in_range(None,&text,w,cx));
                                }
                                23=>{
                                    s.picker_key("enter",w,cx);
                                    assert_eq!(s.active,Some(other));
                                    assert_eq!(s.tabs.len(),2);
                                    assert_eq!(s.query.read(cx).content.as_ref(),"脑电");
                                    println!("Plus, search, enter and independent filter OK");
                                }
                                24=>{
                                    if !cfg!(windows){s.show_picker(w,cx)}
                                    assert!(s.picker.is_some());
                                }
                                25=>{
                                    if !cfg!(windows){s.picker_key("escape",w,cx)}
                                    assert!(s.picker.is_none(),"outside click");
                                    assert_eq!(s.active,Some(other));
                                    s.show_picker(w,cx);
                                    s.picker_key("escape",w,cx);
                                    assert!(s.picker.is_none());
                                    println!("Outside and Escape dismiss OK");
                                    }
                                26=>{
                                    if !cfg!(windows){s.open_tab_menu(other,point(px(510.),px(27.)),w);}
                                    assert_eq!(s.menu.unwrap().id,other);
                                }
                                27=>{
                                    if !cfg!(windows){s.menu_key("enter",w,cx)}
                                    assert!(s.menu.is_none());
                                    assert!(s.pins.contains(&other));
                                    assert_eq!(s.tabs[0],other);
                                    s.check_tab_actions(other,paper,w,cx);
                                    s.keyboard.focus(w);
                                }
                                28=>{
                                    assert!(s.tools.palette);
                                    assert_eq!(s.commands("sxfp"),s.commands("上下分屏"));
                                    s.picker.as_ref().unwrap().update(cx,|q,cx|q.replace_text_in_range(None,"sxfp",w,cx));
                                }
                                29=>{assert!(s.stacked && s.right.is_some() && !s.tools.palette);println!("Command search and execution OK");}
                                30=>{assert!(s.tools.settings);s.tools.recording=Some(0);}
                                31=>{assert!(s.tools.recording.is_some());assert!(s.tools.message.contains("打开论文"));}
                                32=>{
                                    assert!(s.tools.recording.is_none());assert_eq!(s.shortcut_hint("settings"),"Ctrl+J");
                                    s.tools.name.as_ref().unwrap().update(cx,|q,cx|q.replace_text_in_range(None,"研究",w,cx));
                                    s.tools.prefs.font_size=Some(13);s.tools.prefs.theme=theme::Mode::Dark;s.tools.prefs.notes_width=Some(345.);s.split=0.37;s.save_layout(cx);s.split=0.5;s.apply_layout(0);
                                    assert_eq!(s.split,0.37);
                                }
                                33=>{assert!(!s.tools.settings);}
                                34=>{
                                    assert!(s.tools.settings);
                                    let file=std::env::temp_dir().join(format!("ps-preferences-{}-{}.json",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
                                    s.state_file=Some(file.clone());s.persist().unwrap();
                                    s.tools.prefs=Default::default();s.restore(file.clone());s.state_file=None;std::fs::remove_file(file).unwrap();
                                    assert_eq!(s.shortcut_hint("settings"),"Ctrl+J");s.split=0.5;s.apply_layout(0);assert_eq!(s.split,0.37);
                                    println!("Settings, conflict, rebind, layout and persisted preferences OK");
                                    assert_eq!(s.tools.prefs.theme,theme::Mode::Dark);assert_eq!(s.tools.prefs.font_size,Some(13));
                                    assert_eq!(s.tools.prefs.notes_width,Some(345.));
                                    assert!(s.tools.tab_open&&!s.tools.settings);
                                    assert!(s.right.is_some());s.notes=true;
                                }
                                35=>{
                                    assert!(s.tools.tab_open&&s.tools.settings);
                                    assert_eq!(theme::surface(),gpui::rgb(0x202630));
                                    s.tools.prefs.theme=theme::Mode::System;
                                }
                                36=>{
                                    assert!(!s.tools.tab_open&&!s.tools.settings);
                                    assert!(s.right.is_some());
                                    assert_eq!(s.split,0.37);
                                    assert_eq!(s.notes_width(1250.),345.);
                                    let v=s.views.get_mut(&s.focus).unwrap();
                                    v.scale(0.,0.,0.);v.scale(0.78,0.,0.);
                                    before_drag=v.page_width();
                                    println!("Settings tab, theme and panel width OK");
                                }
                                37=>{
                                    #[cfg(windows)]
                                    assert!((s.notes_width(1250.)-405.).abs()<2.);
                                    assert!(!s.tools.drag_notes);
                                    println!("Notes splitter drag OK");
                                }
                                38=>{
                                    assert!(s.tools.settings);
                                    assert_eq!(before_drag,s.views[&s.focus].page_width());
                                    println!("Notes drag preserved page width at {before_drag}");
                                    s.tools.search.as_ref().unwrap().update(cx,|q,cx|q.replace_text_in_range(None,"分屏",w,cx));
                                }
                                39=>{
                                    let search=s.tools.search.as_ref().unwrap();
                                    assert!(search.focus_handle(cx).is_focused(w));
                                    assert_eq!(search.read(cx).content.as_ref(),"分屏");
                                    assert!(!s.commands("分屏").is_empty());
                                }
                                40=>{
                                    assert!(!s.tools.tab_open);
                                    assert_eq!(s.split,0.37);
                                    println!("Preferences search focus OK");
                                    s.check_transfer();println!("Export, import, undo, invalid config rejection OK");
                                    assert_eq!(translate::clean_selection_text("electro-\nencephalography\nand self-supervised"), "electroencephalography and self-supervised");
                                    assert_eq!(translate::word_count("self-supervised learning"), 2);
                                    let wc_hit = translate::lookup_word_card("cortical", &s.translate.glossary, &translate::ecdict_path()).expect("local ecdict should resolve cortical");
                                    assert!(wc_hit.translation.contains("皮层"));
                                    let prev_tab = s.notes_tab;
                                    s.notes_tab = 3;
                                    s.notes_tab = 4;
                                    s.notes_tab = prev_tab;
                                    assert_eq!(ai::extract_page_refs("见 [第 4 页] 与 #page=9"), vec![4, 9]);
                                    assert_eq!(ai::context_budget_status(28_000, 32_000).2, true);
                                    let loc_m = metadata::extract_local_from_text("DOI: 10.1109/TNSRE.2024.1234567 ISSN 1534-4320 2024", "Demo");
                                    assert_eq!(loc_m.doi, "10.1109/TNSRE.2024.1234567");
                                    assert_eq!(loc_m.issn, "1534-4320");
                                    println!("Translate v0.9.5 + AI v0.9.6 + Meta v0.9.7 smoke OK ({})", wc_hit.word);
                                    s.active=None;
                                    s.right=None;
                                    s.filter_by(0);
                                    s.query.update(cx,|q,cx|q.replace_text_in_range(Some(0..2),"",w,cx));
                                    s.keyboard.focus(w);
                                }
                                41=>{
                                    s.check_list(cx);
                                    s.check_row_menu(w,cx);
                                    s.active = None;
                                    s.right = None;
                                    let bg_id = (0..s.papers.len()).find(|&i| !s.tabs.contains(&i) && s.papers[i].path(0).is_some()).unwrap();
                                    let tabs_before = s.tabs.len();
                                    s.open_background(bg_id);
                                    assert_eq!(s.active, None);
                                    assert_eq!(s.tabs.len(), tabs_before + 1);
                                    let prev_id = (0..s.papers.len()).find(|&i| !s.tabs.contains(&i) && s.papers[i].path(0).is_some()).unwrap();
                                    let recent_before = s.recent.clone();
                                    let tabs_before_prev = s.tabs.clone();
                                    s.toggle_preview(prev_id, w);
                                    assert!(s.preview.is_some());
                                    assert_eq!(s.recent, recent_before);
                                    assert_eq!(s.tabs, tabs_before_prev);
                                    assert_eq!(s.active, None);
                                }
                                42 if s.preview.as_ref().is_some_and(|p| s.tiles.keys().any(|k| k.path == p.path)) => {
                                    let prev_path = s.preview.as_ref().unwrap().path.clone();
                                    let total_papers = s.papers.len();
                                    s.close_preview(Some(w));
                                    assert!(s.preview.is_none());
                                    assert!(!s.sizes.contains_key(&prev_path));
                                    assert!(!s.tiles.keys().any(|k| k.path == prev_path));
                                    s.clear_recent();
                                    assert!(s.recent.is_empty());
                                    assert_eq!(s.papers.len(), total_papers);
                                    let note_id = (0..s.papers.len()).find(|&i| s.papers[i].note_path().is_some()).unwrap();
                                    let info = s.note_info(note_id);
                                    assert!(info.path.is_some());
                                    assert!(!s.keywords.is_empty());
                                    let all_n = s.library_ids("").len();
                                    s.active_smart = Some(filter::ActiveSmart::Builtin(3));
                                    let long_n = s.library_ids("").len();
                                    assert!(long_n <= all_n);
                                    s.active_smart = None;
                                    s.combo.has_translation = true;
                                    let trans_n = s.library_ids("").len();
                                    assert!(trans_n <= all_n);
                                    s.combo.clear();
                                    let topics_before = s.topics.len();
                                    s.topics.push("__smoke_empty_branch".into());
                                    s.history.custom_branches.push("__smoke_empty_branch".into());
                                    let idx = s.topics.len() - 1;
                                    s.delete_empty_branch(idx);
                                    assert_eq!(s.topics.len(), topics_before);
                                    assert_eq!(s.shortcut_hint("search"), "Ctrl+F");
                                    assert_eq!(s.shortcut_hint("global_search"), "Ctrl+K");
                                    s.open_global_search(w, cx);
                                    assert!(s.global_search.is_some());
                                    let sample_word = s.papers[0].title.split_whitespace().next().unwrap_or("EEG").to_owned();
                                    let g_hits = search::search_hits(&s.papers, &s.global_index, &sample_word, search::SearchScopes::default());
                                    assert!(g_hits.iter().any(|h| h.group == search::SearchGroup::Metadata));
                                    s.close_global_search(w);
                                    assert!(s.global_search.is_none());
                                    s.tab(paper);
                                    s.views.get_mut(&paper).unwrap().set_zoom(0.1, 100., 100.);
                                    assert!((s.views[&paper].zoom - 0.25).abs() < 0.01);
                                    s.views.get_mut(&paper).unwrap().set_zoom(9.9, 100., 100.);
                                    assert!((s.views[&paper].zoom - 8.0).abs() < 0.01);
                                    s.fit_page_focused();
                                    s.actual_size_focused();
                                    let uid_p = s.papers[paper].uid.clone();
                                    s.toggle_current_bookmark();
                                    assert!(!s.history.bookmarks.get(&uid_p).map_or(true, Vec::is_empty));
                                    s.toggle_current_bookmark();
                                    assert!(s.history.bookmarks.get(&uid_p).map_or(true, Vec::is_empty));
                                    s.focus_mode = true;
                                    assert!(s.focus_mode);
                                    s.focus_mode = false;
                                    s.find_opts.whole_word = true;
                                    s.find_opts.case_sensitive = true;
                                    s.find_opts.cross_line = true;
                                    s.toggle_pair_compare();
                                    assert!(s.pair_view.is_some() && s.sync_scroll);
                                    s.sync_scroll = false;
                                    assert!(!s.sync_scroll);
                                    s.toggle_pair_compare();
                                    assert!(s.pair_view.is_none());
                                    let v_h = s.views.get_mut(&paper).unwrap();
                                    let p0 = v_h.page;
                                    v_h.jump_to_page(p0 + 2);
                                    assert_eq!(v_h.page, p0 + 2);
                                    assert!(v_h.go_back());
                                    assert_eq!(v_h.page, p0);
                                    assert!(v_h.go_forward());
                                    assert_eq!(v_h.page, p0 + 2);
                                    assert_eq!(annot::COLORS.len(), 5);
                                    s.box_mode = true;
                                    assert!(s.box_mode);
                                    s.box_mode = false;
                                    s.notes_tab = 5;
                                    assert_eq!(s.notes_tab, 5);
                                    s.notes_split = true;
                                    assert!(s.notes_split);
                                    s.notes_split = false;
                                    s.notes_tab = 0;
                                    if let Some(non_orig) = (1..=2).find(|&m| s.papers[paper].path(m).is_some()) {
                                        s.open(paper, non_orig);
                                        s.create_box_annot(0, [0.1, 0.1, 0.2, 0.2]);
                                        assert!(s.error.contains("仅原文"), "expected original-only guard, got: {}", s.error);
                                        s.open(paper, 0);
                                    }
                                    s.notes_tab = 2;
                                    s.ensure_note_loaded(paper);
                                    assert!(s.note_editor.is_some());
                                    if let Some(ed) = &mut s.note_editor {
                                        ed.set_source_mode(true);
                                        assert!(ed.source_mode);
                                        ed.set_source_mode(false);
                                        assert!(!ed.source_mode);
                                        assert!(!ed.dirty);
                                    }
                                    s.notes_tab = 0;
                                    s.error.clear();
                                    println!("Background open, preview render+release, clear recent, note detail, v0.9.1-C/D, v0.9.2 reader, v0.9.3 annot guards and v0.9.4 markdown OK");
                                    println!("Smoke OK");
                                    cx.quit();
                                }
                                _ => {
                                    cx.notify();
                                    return;
                                }
                            }
                            step += 1;
                            cx.notify()
                        })
                        .unwrap();
                    if step > 42 {
                        return;
                    }
                }
                panic!("timeout step {step}")
            })
            .detach()
        } else {
            cx.activate(true)
        }
    })
}

// Send only to this process's hidden smoke window, never to the active desktop.
#[cfg(windows)]
fn smoke_drag(window: &Window, step: i32) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    #[link(name = "user32")]
    unsafe extern "system" {
        fn PostMessageW(hwnd: isize, msg: u32, wp: usize, lp: isize) -> i32;
    }
    let RawWindowHandle::Win32(h) = HasWindowHandle::window_handle(window).unwrap().as_raw() else {
        return;
    };
    let d = window.scale_factor();
    if step >= 14 {
        let send = |msg, mask, x: f32, y: f32| unsafe {
            let lp = ((x * d).round() as isize) | (((y * d).round() as isize) << 16);
            PostMessageW(h.hwnd.get(), msg, mask, lp);
        };
        if step == 37 {
            let x = f32::from(window.viewport_size().width) - 342.;
            send(0x200, 0, x, 300.);
            send(0x201, 1, x, 300.);
            send(0x200, 1, x - 60., 300.);
            send(0x202, 0, x - 60., 300.);
            return;
        }
        if step == 26 {
            send(0x200, 0, 510., 27.);
            send(0x204, 2, 510., 27.);
            send(0x205, 0, 510., 27.);
            return;
        }
        if step >= 22 {
            let (x, y) = match step {
                22 => (458., 27.),
                27 => (560., 50.),
                24 => (706., 27.),
                _ => (50., 260.),
            };
            send(0x200, 0, x, y);
            send(0x201, 1, x, y);
            send(0x202, 0, x, y);
            return;
        }
        if step == 14 {
            send(0x200, 0, 260., 27.);
            send(0x201, 1, 260., 27.);
            send(0x200, 1, 270., 40.);
        }
        let (x, y) = [
            (605., 155.),
            (60., 400.),
            (1180., 400.),
            (610., 410.),
            (630., 80.),
            (610., 710.),
            (610., 710.),
        ][(step - 14) as usize];
        if step == 20 {
            send(0x202, 0, x, y)
        } else {
            send(0x200, 1, x, y)
        }
        return;
    }
    let (x, y) = if step == 9 {
        (310., f32::from(window.viewport_size().height) - 39.)
    } else {
        (360., 320.)
    };
    let point = |x: f32| ((x * d).round() as isize) | (((y * d).round() as isize) << 16);
    let (down, mask) = if step == 7 { (0x207, 16) } else { (0x201, 1) };
    for (msg, wp, lp) in [
        (down, mask, point(x)),
        (0x200, mask, point(x + 20.)),
        (0x200, mask, point(x + 45.)),
        (down + 1, 0, point(x + 45.)),
    ] {
        unsafe { assert_ne!(PostMessageW(h.hwnd.get(), msg, wp, lp), 0) }
    }
}
