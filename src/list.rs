use super::*;
use serde::{Deserialize, Serialize};
#[derive(Default, Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
pub enum Sort {
    #[default]
    Added,
    Title,
    Pages,
    Status,
    Year,
    Rank,
    Citations,
}
impl Sort {
    pub fn label(self) -> &'static str {
        match self {
            Self::Added => "入库时间",
            Self::Title => "标题",
            Self::Pages => "页数",
            Self::Status => "阅读状态",
            Self::Year => "发表年份",
            Self::Rank => "期刊分级",
            Self::Citations => "引用次数",
        }
    }
}
#[derive(Default)]
pub struct ListState {
    pub original_status: HashMap<usize, String>,
    pub undo: Vec<branch::Undo>,
    pub order: Sort,
    pub reverse: bool,
    pub chosen: HashSet<usize>,
    pub anchor: Option<usize>,
    pub scroll: UniformListScrollHandle,
    pub query: String,
}
impl ListState {
    pub fn reset(&mut self) {
        self.original_status.clear();
        self.chosen.clear();
        self.anchor = None;
        self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
    }
    fn mark(&mut self, ids: &[usize], id: usize, ctrl: bool, shift: bool) {
        let Some(end) = ids.iter().position(|&i| i == id) else {
            return;
        };
        if !ctrl {
            self.chosen.clear()
        }
        if shift {
            let start = self
                .anchor
                .and_then(|a| ids.iter().position(|&i| i == a))
                .unwrap_or(end);
            self.chosen.extend(&ids[start.min(end)..=start.max(end)]);
            self.anchor = Some(ids[start]);
        } else {
            if !self.chosen.insert(id) {
                self.chosen.remove(&id);
            }
            self.anchor = Some(id);
        }
    }
}
impl Shelf {
    pub(super) fn list_status(&self, id: usize) -> &str {
        self.list
            .original_status
            .get(&id)
            .unwrap_or(&self.papers[id].status)
    }
    pub(super) fn order_ids(&self, ids: &mut [usize]) {
        let list = &self.list;
        match list.order {
            Sort::Added => {} // SQL supplies the full timestamp and a stable id tie-breaker.
            Sort::Title => {
                ids.sort_by(|&a, &b| self.papers[a].title_key.cmp(&self.papers[b].title_key))
            }
            Sort::Status => ids.sort_by_key(|&i| match self.list_status(i) {
                "unread" => 0,
                "read" => 2,
                _ => 1,
            }),
            Sort::Pages => ids.sort_by_key(|&i| std::cmp::Reverse(self.papers[i].pages)),
            Sort::Year => ids.sort_by_key(|&i| {
                std::cmp::Reverse(
                    self.meta
                        .cache
                        .get(&self.papers[i].uid)
                        .and_then(|m| m.year)
                        .unwrap_or(0),
                )
            }),
            Sort::Rank => ids.sort_by_key(|&i| {
                metadata::rank_sort_weight(self.paper_ranking_hits(&self.papers[i].uid))
            }),
            Sort::Citations => ids.sort_by_key(|&i| {
                std::cmp::Reverse(
                    self.meta
                        .cache
                        .get(&self.papers[i].uid)
                        .and_then(|m| m.citations)
                        .unwrap_or(0),
                )
            }),
        }
        if list.reverse {
            ids.reverse()
        }
    }
    pub(super) fn filter_by(&mut self, i: usize) {
        self.trash_view = false;
        self.trash_confirm = None;
        self.filter = i;
        self.selected = None;
        self.list.reset();
        self.error.clear()
    }
    fn visible(&self, cx: &App) -> Vec<usize> {
        self.library_ids(&self.query.read(cx).content.trim().to_lowercase())
    }
    pub(super) fn selected_ids(&self, cx: &App) -> Vec<usize> {
        self.visible(cx)
            .into_iter()
            .filter(|id| self.list.chosen.contains(id))
            .collect()
    }
    pub(super) fn select_row(&mut self, id: usize, ctrl: bool, shift: bool, cx: &App) {
        let ids = self.visible(cx);
        if shift && self.list.anchor.is_none() {
            self.list.anchor = self
                .selected
                .filter(|i| ids.contains(i))
                .or_else(|| ids.first().copied());
        }
        self.list.mark(&ids, id, ctrl, shift);
        self.selected = if self.list.chosen.contains(&id) {
            Some(id)
        } else {
            ids.iter().copied().find(|i| self.list.chosen.contains(i))
        };
        self.error.clear()
    }
    pub(super) fn chosen_titles(&self, cx: &App) -> String {
        self.selected_ids(cx)
            .into_iter()
            .map(|id| self.papers[id].title.as_str())
            .collect::<Vec<_>>()
            .join("\r\n")
    }
    pub(super) fn copy_titles(&mut self, cx: &mut Context<Self>) {
        let text = self.chosen_titles(cx);
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.error = format!("已复制 {} 篇论文标题", self.list.chosen.len())
        }
    }
    pub(super) fn check_list(&mut self, cx: &App) {
        assert_eq!(self.selected_ids(cx).len(), self.papers.len());
        self.filter_by(1);
        assert!(self.chosen_titles(cx).is_empty());
        self.filter_by(0);
        self.list.order = Sort::Title;
        self.list.reverse = false;
        let mut ids = self.visible(cx);
        assert!(
            ids.windows(2)
                .all(|w| self.papers[w[0]].title_key <= self.papers[w[1]].title_key)
        );
        self.list.reverse = true;
        ids.reverse();
        assert_eq!(self.visible(cx), ids);
        self.select_row(ids[2], false, false, cx);
        self.select_row(ids[0], false, true, cx);
        assert_eq!(self.selected_ids(cx), ids[..3]);
        self.list.order = Sort::Pages;
        self.list.reverse = false;
        let ids = self.visible(cx);
        assert!(
            ids.windows(2)
                .all(|w| self.papers[w[0]].pages >= self.papers[w[1]].pages)
        );
        let mut available = ids
            .into_iter()
            .filter(|&i| self.papers[i].path(0).is_some());
        let (a, b) = (available.next().unwrap(), available.next().unwrap());
        self.select_row(b, false, false, cx);
        self.select_row(a, true, false, cx);
        assert_eq!(
            self.chosen_titles(cx),
            format!("{}\r\n{}", self.papers[a].title, self.papers[b].title)
        );
        self.compare_chosen(cx);
        assert_eq!(
            (self.active, self.right, self.stacked),
            (Some(a), Some(b), false)
        );
        println!("List selection, sort, title ordering and split OK");
    }
    pub(super) fn compare_chosen(&mut self, cx: &App) {
        let ids = self.selected_ids(cx);
        if let [a, b] = ids.as_slice() {
            if ids.iter().any(|&i| self.papers[i].path(0).is_none()) {
                self.error = "原文文件缺失，无法对照".into();
                return;
            }
            self.tab(*a);
            self.tab(*b);
            if self.views.contains_key(a) && self.views.contains_key(b) {
                self.active = Some(*a);
                self.right = Some(*b);
                self.focus = *a;
                self.stacked = false;
                self.split = 0.5;
                self.selected = Some(*a);
            }
        }
    }
    pub(super) fn library_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let k = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        if m.alt || m.platform {
            return false;
        }
        if m.control && k == "a" {
            let ids = self.visible(cx);
            self.selected = ids.first().copied();
            self.list.anchor = self.selected;
            self.list.chosen = ids.into_iter().collect();
        } else if m.control && k == "c" && !self.list.chosen.is_empty() {
            self.copy_titles(cx)
        } else if m.control {
            return false;
        } else if k == "escape" && !self.list.chosen.is_empty() {
            self.list.chosen.clear();
            self.list.anchor = None;
            self.error.clear()
        } else if matches!(k, "up" | "down" | "enter" | "space") {
            let ids = self.visible(cx);
            if ids.is_empty() {
                return true;
            }
            let index = self
                .selected
                .and_then(|id| ids.iter().position(|&i| i == id))
                .unwrap_or(0);
            if k == "enter" {
                self.tab(ids[index]);
                self.keyboard.focus(w)
            } else if k == "space" && !m.shift {
                self.toggle_preview(ids[index], w);
            } else if matches!(k, "up" | "down") {
                let next = if k == "up" {
                    index.saturating_sub(1)
                } else {
                    (index + 1).min(ids.len() - 1)
                };
                self.select_row(ids[next], false, m.shift, cx);
                self.list
                    .scroll
                    .scroll_to_item(next, ScrollStrategy::Center)
            } else {
                return false;
            }
        } else if k.eq_ignore_ascii_case("t") {
            let ids = self.visible(cx);
            if ids.is_empty() {
                return false;
            }
            let target_id = self
                .selected
                .filter(|i| ids.contains(i))
                .unwrap_or(ids[0]);
            if m.shift {
                if self.papers[target_id].path(1).is_some() {
                    self.open(target_id, 1);
                    self.keyboard.focus(w);
                } else if self.papers[target_id].path(2).is_some() {
                    self.open(target_id, 2);
                    self.keyboard.focus(w);
                } else {
                    self.open_translate_workbench_modal(Some(target_id), cx);
                }
            } else if self.list.chosen.len() > 1 {
                let sel = self.selected_ids(cx);
                self.enqueue_full_translate(&sel, true, cx);
            } else {
                self.open_translate_workbench_modal(Some(target_id), cx);
            }
        } else {
            return false;
        }
        true
    }
    pub(super) fn list_bar(&self, cx: &mut Context<Self>) -> Div {
        let n = self.list.chosen.len();
        let bar = row().flex_shrink_0().h(px(38.)).gap_1p5().mb_2();
        if n > 1 {
            return bar
                .child(muted(format!("已选 {n} 篇")))
                .child(div().flex_1())
                .when(n == 2, |d| {
                    d.child(primary_button(
                        cx,
                        "compare-chosen",
                        "左右对照",
                        |s, cx| s.compare_chosen(cx),
                    ))
                })
                .child(if n != 2 {
                    primary_button(cx, "batch-translate-chosen", "批量翻译", |s, cx| {
                        let ids = s.selected_ids(cx);
                        s.enqueue_full_translate(&ids, true, cx);
                    })
                } else {
                    tool_button(cx, "batch-translate-chosen", "批量翻译", false, |s, cx| {
                        let ids = s.selected_ids(cx);
                        s.enqueue_full_translate(&ids, true, cx);
                    })
                })
                .child(tool_button(
                    cx,
                    "copy-titles",
                    "复制标题",
                    false,
                    Self::copy_titles,
                ))
                .child(tool_button(cx, "clear-choices", "取消", false, |s, _| {
                    s.list.chosen.clear();
                    s.list.anchor = None;
                    s.error.clear()
                }));
        }
        if self.filter != 2 {
            let mut track = seg_track();
            for (si, (ord, lbl)) in [
                (Sort::Added, "入库"),
                (Sort::Title, "标题"),
                (Sort::Year, "年份"),
                (Sort::Rank, "分级"),
                (Sort::Citations, "引用"),
                (Sort::Status, "状态"),
                (Sort::Pages, "页数"),
            ]
            .into_iter()
            .enumerate()
            {
                let active = self.list.order == ord;
                let arrow = if !active {
                    ""
                } else if matches!(ord, Sort::Title | Sort::Status) != self.list.reverse {
                    " ↑"
                } else {
                    " ↓"
                };
                track = track.child(seg_item(
                    cx,
                    ("meta-sort", si),
                    format!("{lbl}{arrow}"),
                    active,
                    move |s, _| {
                        if s.list.order == ord {
                            s.list.reverse = !s.list.reverse;
                        } else {
                            s.list.order = ord;
                            s.list.reverse = false;
                        }
                        if !s.list.original_status.is_empty() {
                            s.list.reset();
                        }
                        s.list.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
                    },
                ));
            }
            return row()
                .flex_shrink_0()
                .gap_2()
                .mb_2()
                .items_center()
                .child(muted("排序"))
                .child(track);
        }
        div().h_0()
    }
}
pub(super) struct TitleTooltip(pub String);
impl Render for TitleTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(520.))
            .px_3()
            .py_2()
            .bg(theme::surface())
            .text_color(theme::color(INK))
            .text_size(theme::font(0.))
            .line_height(theme::font(6.))
            .rounded_md()
            .border_1()
            .border_color(theme::color(LINE))
            .shadow_md()
            .child(self.0.clone())
    }
}
pub(super) fn title_may_clip(title: &str, col_width: f32, font_px: f32, lines: usize) -> bool {
    if title.is_empty() || lines == 0 {
        return false;
    }
    let units: f32 = title
        .chars()
        .map(|c| {
            if c.is_ascii() {
                if c.is_ascii_uppercase() || matches!(c, 'm' | 'w' | 'M' | 'W') {
                    1.15
                } else {
                    1.0
                }
            } else {
                1.85
            }
        })
        .sum();
    let per_line = (col_width.max(80.) / (font_px.max(11.) * 0.56)).max(8.);
    units > per_line * lines as f32 * 0.76
}
#[cfg(test)]
mod tests {
    use super::{ListState, title_may_clip};
    #[test]
    fn multi_selection_follows_visible_order() {
        let mut state = ListState::default();
        let ids = [42, 11, 33, 7, 5];
        state.mark(&ids, 7, false, false);
        state.mark(&ids, 11, false, true);
        assert_eq!(state.chosen, [11, 33, 7].into_iter().collect());
        state.mark(&ids, 33, true, false);
        state.mark(&ids, 42, true, false);
        assert_eq!(state.chosen, [42, 11, 7].into_iter().collect());
        state.mark(&ids, 5, true, true);
        assert_eq!(state.chosen.len(), 5);
        state.mark(&ids, 7, false, false);
        assert_eq!(state.chosen.len(), 1);
    }
    #[test]
    fn long_title_tooltip_threshold_adapts_to_width_and_density() {
        let short = "EEG Decoding";
        let long = "Multidomain Photostimulation EEG Biomarkers: Neural Entrainment Signatures for Differential Dementia Phenotyping";
        assert!(!title_may_clip(short, 420., 14., 2));
        assert!(title_may_clip(long, 420., 14., 2));
        assert!(title_may_clip(long, 600., 14., 1));
        assert!(title_may_clip(
            "Dynamic Mode Decomposition for EEG Detection",
            180.,
            18.,
            2
        ));
    }
}
