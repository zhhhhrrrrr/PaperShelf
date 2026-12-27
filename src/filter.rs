use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ComboFilter {
    pub status: Option<String>,
    pub star_only: bool,
    pub has_translation: bool,
    pub keyword: Option<String>,
    pub rank_filter: Option<String>,
}

impl ComboFilter {
    pub fn active_count(&self) -> usize {
        usize::from(self.status.is_some())
            + usize::from(self.star_only)
            + usize::from(self.has_translation)
            + usize::from(self.keyword.is_some())
            + usize::from(self.rank_filter.is_some())
    }
    pub fn is_active(&self) -> bool {
        self.active_count() > 0
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmartCollection {
    pub name: String,
    pub query: String,
    pub branch: Option<String>,
    pub status: Option<String>,
    pub star_only: bool,
    pub has_translation: bool,
    pub uncategorized: bool,
    pub min_pages: Option<i32>,
    pub keyword: Option<String>,
}

impl Default for SmartCollection {
    fn default() -> Self {
        Self {
            name: String::new(),
            query: String::new(),
            branch: None,
            status: None,
            star_only: false,
            has_translation: false,
            uncategorized: false,
            min_pages: None,
            keyword: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveSmart {
    Builtin(usize),
    Custom(usize),
}

pub fn builtin_smarts() -> Vec<SmartCollection> {
    vec![
        SmartCollection {
            name: "待读星标".into(),
            status: Some("unread".into()),
            star_only: true,
            ..Default::default()
        },
        SmartCollection {
            name: "未归类".into(),
            uncategorized: true,
            ..Default::default()
        },
        SmartCollection {
            name: "有译文".into(),
            has_translation: true,
            ..Default::default()
        },
        SmartCollection {
            name: "长文 (≥20页)".into(),
            min_pages: Some(20),
            ..Default::default()
        },
    ]
}

pub fn collect_keywords(papers: &[Paper]) -> Vec<(String, usize)> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for p in papers {
        let mut seen = HashSet::new();
        for kw in &p.keywords {
            let trimmed = kw.trim();
            if !trimmed.is_empty() && seen.insert(trimmed.to_lowercase()) {
                *counts.entry(trimmed.to_owned()).or_insert(0) += 1;
            }
        }
    }
    let mut list: Vec<_> = counts.into_iter().collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    list
}

fn paper_has_keyword(p: &Paper, kw: &str) -> bool {
    let target = kw.trim().to_lowercase();
    p.keywords.iter().any(|k| k.trim().to_lowercase() == target)
}

pub fn matches_combo(
    p: &Paper,
    status: &str,
    has_trans: bool,
    combo: &ComboFilter,
) -> bool {
    if combo.star_only && !p.star {
        return false;
    }
    if combo.has_translation && !has_trans {
        return false;
    }
    if let Some(st) = &combo.status {
        let ok = match st.as_str() {
            "unread" => status == "unread",
            "read" => status == "read",
            _ => !matches!(status, "unread" | "read"),
        };
        if !ok {
            return false;
        }
    }
    if let Some(kw) = &combo.keyword {
        if !paper_has_keyword(p, kw) {
            return false;
        }
    }
    true
}

pub fn matches_smart(
    p: &Paper,
    status: &str,
    has_trans: bool,
    rule: &SmartCollection,
    in_branch_fn: impl Fn(&str) -> bool,
) -> bool {
    if rule.star_only && !p.star {
        return false;
    }
    if rule.has_translation && !has_trans {
        return false;
    }
    if rule.uncategorized && !p.topics.is_empty() {
        return false;
    }
    if let Some(min_p) = rule.min_pages {
        if p.pages < min_p {
            return false;
        }
    }
    if let Some(st) = &rule.status {
        let ok = match st.as_str() {
            "unread" => status == "unread",
            "read" => status == "read",
            _ => !matches!(status, "unread" | "read"),
        };
        if !ok {
            return false;
        }
    }
    if let Some(kw) = &rule.keyword {
        if !paper_has_keyword(p, kw) {
            return false;
        }
    }
    if let Some(branch) = &rule.branch {
        if !in_branch_fn(branch) {
            return false;
        }
    }
    if !rule.query.trim().is_empty() {
        let q = rule.query.trim().to_lowercase();
        if !q.split_whitespace().all(|w| p.terms.contains(w)) {
            return false;
        }
    }
    true
}

impl Shelf {
    pub(super) fn paper_has_translation(&self, id: usize) -> bool {
        if let Some(m) = self.modes.get(&id) {
            return m[1] || m[2];
        }
        self.translated_ids.contains(&id)
    }
    pub(super) fn active_smart_rule(&self) -> Option<SmartCollection> {
        match self.active_smart? {
            ActiveSmart::Builtin(i) => builtin_smarts().get(i).cloned(),
            ActiveSmart::Custom(i) => self.history.smart_collections.get(i).cloned(),
        }
    }
    pub(super) fn save_current_as_smart(&mut self, cx: &App) {
        let query = self.query.read(cx).content.trim().to_owned();
        let branch = (self.filter >= 6)
            .then(|| self.topics.get(self.filter - 6).cloned())
            .flatten();
        if !self.combo.is_active() && query.is_empty() && branch.is_none() {
            self.error = "请先设置筛选条件或搜索词，再保存为智能集合".into();
            return;
        }
        let mut parts = Vec::new();
        if let Some(b) = &branch {
            parts.push(short(b, 8));
        }
        if let Some(kw) = &self.combo.keyword {
            parts.push(format!("#{kw}"));
        }
        if self.combo.star_only {
            parts.push("星标".into());
        }
        if let Some(st) = &self.combo.status {
            parts.push(match st.as_str() {
                "unread" => "待读".into(),
                "read" => "已读".into(),
                _ => "阅读中".into(),
            });
        }
        if self.combo.has_translation {
            parts.push("有译文".into());
        }
        if !query.is_empty() {
            parts.push(short(&query, 10));
        }
        let base_name = if parts.is_empty() {
            "自定义集合".to_owned()
        } else {
            parts.join(" · ")
        };
        let mut name = base_name.clone();
        let mut n = 2;
        while self
            .history
            .smart_collections
            .iter()
            .any(|s| s.name == name)
        {
            name = format!("{base_name} ({n})");
            n += 1;
        }
        let rule = SmartCollection {
            name: name.clone(),
            query,
            branch,
            status: self.combo.status.clone(),
            star_only: self.combo.star_only,
            has_translation: self.combo.has_translation,
            uncategorized: false,
            min_pages: None,
            keyword: self.combo.keyword.clone(),
        };
        let idx = self.history.smart_collections.len();
        self.history.smart_collections.push(rule);
        self.active_smart = Some(ActiveSmart::Custom(idx));
        self.smart_closed = false;
        self.error = format!("已保存智能集合「{name}」");
    }
    pub(super) fn delete_custom_smart(&mut self, idx: usize) {
        if idx >= self.history.smart_collections.len() {
            return;
        }
        let removed = self.history.smart_collections.remove(idx);
        if self.active_smart == Some(ActiveSmart::Custom(idx)) {
            self.active_smart = None;
        } else if let Some(ActiveSmart::Custom(cur)) = self.active_smart {
            if cur > idx {
                self.active_smart = Some(ActiveSmart::Custom(cur - 1));
            }
        }
        self.error = format!("已移除智能集合「{}」", removed.name);
    }
    pub(super) fn smart_nav(&self, nav: Div, cx: &mut Context<Self>) -> Div {
        let builtins = builtin_smarts();
        let mut section = nav.child(
            row().mt_2().child(
                button(
                    cx,
                    "smart-toggle",
                    if self.smart_closed {
                        "›   智能集合"
                    } else {
                        "⌄   智能集合"
                    },
                    false,
                    |s, _| s.smart_closed = !s.smart_closed,
                ),
            ),
        );
        if !self.smart_closed {
            let mut items = col().gap_1().pl_2();
            for (i, rule) in builtins.iter().enumerate() {
                let active = self.active_smart == Some(ActiveSmart::Builtin(i));
                items = items.child(button(
                    cx,
                    ("smart-builtin", i),
                    rule.name.clone(),
                    active,
                    move |s, _| {
                        s.active_smart = if active {
                            None
                        } else {
                            Some(ActiveSmart::Builtin(i))
                        };
                        s.list.reset();
                        s.selected = None;
                        s.error.clear();
                    },
                ));
            }
            for (i, rule) in self.history.smart_collections.iter().enumerate() {
                let active = self.active_smart == Some(ActiveSmart::Custom(i));
                items = items.child(
                    row()
                        .gap_1()
                        .child(
                            button(
                                cx,
                                ("smart-custom", i),
                                short(&rule.name, 16),
                                active,
                                move |s, _| {
                                    s.active_smart = if active {
                                        None
                                    } else {
                                        Some(ActiveSmart::Custom(i))
                                    };
                                    s.list.reset();
                                    s.selected = None;
                                    s.error.clear();
                                },
                            )
                            .flex_1()
                            .min_w_0(),
                        )
                        .child(
                            div()
                                .id(("smart-del", i))
                                .cursor_pointer()
                                .px_1()
                                .rounded_sm()
                                .text_size(theme::font(-2.))
                                .text_color(theme::color(SUB))
                                .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                                .child("×")
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.delete_custom_smart(i);
                                    cx.notify()
                                })),
                        ),
                );
            }
            section = section.child(items);
        }
        section
    }
    pub(super) fn keyword_nav(&self, nav: Div, cx: &mut Context<Self>) -> Div {
        if self.keywords.is_empty() {
            return nav;
        }
        let mut section = nav.child(
            row().mt_2().child(button(
                cx,
                "kw-toggle",
                if self.keywords_closed {
                    format!("›   关键词 ({})", self.keywords.len())
                } else {
                    format!("⌄   关键词 ({})", self.keywords.len())
                },
                false,
                |s, _| s.keywords_closed = !s.keywords_closed,
            )),
        );
        if !self.keywords_closed {
            let mut list = col()
                .id("keywords-list")
                .overflow_y_scroll()
                .max_h(px(160.))
                .gap_1()
                .pl_2();
            for (i, (kw, count)) in self.keywords.iter().enumerate() {
                let kw_clone = kw.clone();
                let active = self.combo.keyword.as_deref() == Some(kw.as_str());
                list = list.child(button(
                    cx,
                    ("kw", i),
                    format!("{} ({count})", short(kw, 14)),
                    active,
                    move |s, _| {
                        s.combo.keyword = if active { None } else { Some(kw_clone.clone()) };
                        s.list.reset();
                        s.selected = None;
                        s.error.clear();
                    },
                ));
            }
            section = section.child(list);
        }
        section
    }
    pub(super) fn filter_trigger(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let n = self.combo.active_count() + usize::from(self.active_smart.is_some());
        let active = n > 0 || self.filter_menu.is_some();
        let label = if n > 0 {
            format!("筛选 ({n}) ▾")
        } else {
            "筛选 ▾".to_string()
        };
        row()
            .id("filter-menu-btn")
            .h(px(32.))
            .px(px(10.))
            .rounded_lg()
            .cursor_pointer()
            .whitespace_nowrap()
            .flex_shrink_0()
            .when(active, |d| {
                d.bg(theme::color(SOFT))
                    .text_color(theme::color(ACC))
                    .font_weight(FontWeight::MEDIUM)
            })
            .when(!active, |d| {
                d.bg(theme::tool_bg()).text_color(theme::color(INK))
            })
            .hover(|d| d.bg(theme::tool_hover_bg()).text_color(theme::color(ACC)))
            .child(label)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, _, cx| {
                    s.filter_menu = if s.filter_menu.is_some() {
                        None
                    } else {
                        Some(e.position)
                    };
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }

    pub(super) fn filter_menu_view(
        &self,
        pos: Point<Pixels>,
        w: f32,
        h: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let has_ranks = !self.meta.store.tables.is_empty();
        let query_nonempty = !self.query.read(cx).content.trim().is_empty();
        let can_save = self.combo.is_active() || query_nonempty || self.filter >= 6;
        let est_h = if has_ranks { 344. } else { 274. };
        let mut card = col()
            .id("filter-menu-card")
            .absolute()
            .left(px((f32::from(pos.x) - 16.).min(w - 284.).max(8.)))
            .top(px((f32::from(pos.y) + 12.).min(h - est_h).max(8.)))
            .w(px(272.))
            .p_3()
            .gap_2()
            .bg(theme::surface())
            .rounded_lg()
            .border_1()
            .border_color(theme::color(LINE))
            .shadow_lg()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());

        card = card
            .child(muted("属性"))
            .child(
                row()
                    .flex_wrap()
                    .gap_1()
                    .child(button(
                        cx,
                        "combo-star",
                        if self.combo.star_only {
                            "✓ ★ 仅星标"
                        } else {
                            "☆ 星标"
                        },
                        self.combo.star_only,
                        |s, _| {
                            s.combo.star_only = !s.combo.star_only;
                            s.list.reset();
                        },
                    ))
                    .child(button(
                        cx,
                        "combo-trans",
                        if self.combo.has_translation {
                            "✓ 有译文"
                        } else {
                            "有译文"
                        },
                        self.combo.has_translation,
                        |s, _| {
                            s.combo.has_translation = !s.combo.has_translation;
                            s.list.reset();
                        },
                    )),
            )
            .child(muted("阅读状态"));

        let mut st_row = row().flex_wrap().gap_1();
        for (idx, (code, label)) in [("unread", "待读"), ("reading", "阅读中"), ("read", "已读")]
            .into_iter()
            .enumerate()
        {
            let active = self.combo.status.as_deref() == Some(code);
            st_row = st_row.child(button(
                cx,
                ("combo-st", idx),
                if active { format!("✓ {label}") } else { label.into() },
                active,
                move |s, _| {
                    s.combo.status = if active { None } else { Some(code.into()) };
                    s.list.reset();
                },
            ));
        }
        card = card.child(st_row);

        if has_ranks {
            card = card.child(muted("刊会分级"));
            let mut rk_row = row().flex_wrap().gap_1();
            for (ri, (code, label)) in [("__any__", "有分级"), ("A", "A/1区/Q1"), ("B", "B/2区/Q2")]
                .into_iter()
                .enumerate()
            {
                let active = self.combo.rank_filter.as_deref() == Some(code);
                rk_row = rk_row.child(button(
                    cx,
                    ("combo-rank", ri),
                    if active { format!("✓ {label}") } else { label.into() },
                    active,
                    move |s, _| {
                        s.combo.rank_filter = if active { None } else { Some(code.into()) };
                        s.list.reset();
                    },
                ));
            }
            card = card.child(rk_row);
        }

        let cy = self.tools.prefs.col_year;
        let cr = self.tools.prefs.col_rank;
        let cc = self.tools.prefs.col_citations;
        card = card.child(muted("可选扩展列")).child(
            row()
                .flex_wrap()
                .gap_1()
                .child(button(
                    cx,
                    "col-tog-year",
                    if cy { "✓ 年份" } else { "年份" },
                    cy,
                    |s, _| {
                        s.tools.prefs.col_year = !s.tools.prefs.col_year;
                        let _ = s.persist();
                    },
                ))
                .child(button(
                    cx,
                    "col-tog-rank",
                    if cr { "✓ 分级" } else { "分级" },
                    cr,
                    |s, _| {
                        s.tools.prefs.col_rank = !s.tools.prefs.col_rank;
                        let _ = s.persist();
                    },
                ))
                .child(button(
                    cx,
                    "col-tog-cite",
                    if cc { "✓ 引用数" } else { "引用数" },
                    cc,
                    |s, _| {
                        s.tools.prefs.col_citations = !s.tools.prefs.col_citations;
                        let _ = s.persist();
                    },
                )),
        );

        let mut footer = row()
            .pt_2()
            .mt_1()
            .border_t_1()
            .border_color(theme::color(LINE))
            .justify_between()
            .items_center()
            .gap_1();
        let mut left_actions = row().gap_1();
        if self.combo.is_active() || self.active_smart.is_some() {
            left_actions = left_actions.child(button(cx, "combo-reset", "重置", false, |s, _| {
                s.combo.clear();
                s.active_smart = None;
                s.list.reset();
                s.error.clear();
            }));
        }
        if can_save {
            left_actions = left_actions.child(button(cx, "save-smart", "存为集合", false, |s, cx| {
                s.save_current_as_smart(cx);
                s.filter_menu = None;
            }));
        }
        footer = footer
            .child(left_actions)
            .child(button(cx, "filter-menu-done", "完成", false, |s, _| {
                s.filter_menu = None;
            }));
        card.child(footer)
    }

    pub(super) fn filter_strip(&self, cx: &mut Context<Self>) -> Div {
        if !self.combo.is_active() && self.active_smart.is_none() {
            return div();
        }
        let mut bar = row().flex_wrap().gap_1().mb_2().items_center();
        if self.combo.star_only {
            bar = bar.child(button(cx, "chip-star", "★ 仅星标 ×", true, |s, _| {
                s.combo.star_only = false;
                s.list.reset();
            }));
        }
        if self.combo.has_translation {
            bar = bar.child(button(cx, "chip-trans", "有译文 ×", true, |s, _| {
                s.combo.has_translation = false;
                s.list.reset();
            }));
        }
        if let Some(st) = &self.combo.status {
            let label = match st.as_str() {
                "unread" => "待读 ×",
                "read" => "已读 ×",
                _ => "阅读中 ×",
            };
            bar = bar.child(button(cx, "chip-st", label, true, |s, _| {
                s.combo.status = None;
                s.list.reset();
            }));
        }
        if let Some(rk) = &self.combo.rank_filter {
            let label: String = match rk.as_str() {
                "__any__" => "有分级 ×".into(),
                "A" => "A/1区/Q1 ×".into(),
                "B" => "B/2区/Q2 ×".into(),
                other => format!("{other} ×"),
            };
            bar = bar.child(button(cx, "chip-rank", label, true, |s, _| {
                s.combo.rank_filter = None;
                s.list.reset();
            }));
        }
        if let Some(kw) = &self.combo.keyword {
            let label = format!("关键词: {} ×", short(kw, 14));
            bar = bar.child(button(cx, "combo-kw-clear", label, true, |s, _| {
                s.combo.keyword = None;
                s.list.reset();
            }));
        }
        if let Some(rule) = self.active_smart_rule() {
            bar = bar.child(button(
                cx,
                "combo-smart-clear",
                format!("集合: {} ×", short(&rule.name, 14)),
                true,
                |s, _| {
                    s.active_smart = None;
                    s.list.reset();
                },
            ));
        }
        bar.child(button(cx, "combo-reset-bar", "清空筛选", false, |s, _| {
            s.combo.clear();
            s.active_smart = None;
            s.list.reset();
            s.error.clear();
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ComboFilter, Paper, SmartCollection, collect_keywords, matches_combo, matches_smart,
    };
    use std::path::PathBuf;

    fn mk(title: &str, star: bool, status: &str, pages: i32, topics: &[&str], kws: &[&str]) -> Paper {
        Paper {
            uid: title.into(),
            title_key: title.to_lowercase(),
            title: title.into(),
            keywords: kws.iter().map(|s| s.to_string()).collect(),
            summary: String::new(),
            added: "2026-12-17".into(),
            topics: topics.iter().map(|s| s.to_string()).collect(),
            date: "2026-12-17".into(),
            pages,
            star,
            status: status.into(),
            folder: PathBuf::from("."),
            file: "原文.pdf".into(),
            note_file: String::new(),
            terms: title.to_lowercase(),
            base_len: title.len(),
        }
    }

    #[test]
    fn combo_and_smart_filters_combine_cleanly() {
        let p1 = mk("EEG Alpha", true, "unread", 24, &["脑电"], &["EEG", "Visual"]);
        let p2 = mk("EEG Beta", false, "read", 12, &[], &["EEG"]);
        let kws = collect_keywords(&[
            mk("EEG Alpha", true, "unread", 24, &["脑电"], &["EEG", "Visual"]),
            mk("EEG Beta", false, "read", 12, &[], &["EEG"]),
        ]);
        assert_eq!(kws[0], ("EEG".into(), 2));

        let combo = ComboFilter {
            status: Some("unread".into()),
            star_only: true,
            has_translation: true,
            keyword: Some("visual".into()),
            rank_filter: None,
        };
        assert!(matches_combo(&p1, "unread", true, &combo));
        assert!(!matches_combo(&p1, "unread", false, &combo));
        assert!(!matches_combo(&p2, "read", true, &combo));

        let smart = SmartCollection {
            name: "未归类".into(),
            uncategorized: true,
            ..Default::default()
        };
        assert!(!matches_smart(&p1, "unread", true, &smart, |_| false));
        assert!(matches_smart(&p2, "read", false, &smart, |_| false));
    }
}
