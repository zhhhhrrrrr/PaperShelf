use super::*;
use gpui::StyledImage;

impl Shelf {
    pub(super) fn reader_nav_panel(&self, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let id = self.focus;
        let v = &self.views[&id];
        let uid = self.papers[id].uid.clone();
        let tab = self.reader_nav_tab;

        let mut panel = col()
            .id("reader-nav")
            .w(px(224.))
            .h(px(height))
            .flex_shrink_0()
            .bg(theme::color(BG))
            .border_r_1()
            .border_color(theme::color(LINE))
            .p_3()
            .gap_2();

        panel = panel.child(
            row()
                .gap_1()
                .child(button(cx, "rnav-toc", "目录", tab == 0, |s, _| {
                    s.reader_nav_tab = 0
                }))
                .child(button(cx, "rnav-bm", "书签", tab == 1, |s, _| {
                    s.reader_nav_tab = 1
                }))
                .child(button(cx, "rnav-hist", "历史", tab == 2, |s, _| {
                    s.reader_nav_tab = 2
                })),
        );

        let mut list = col()
            .id("reader-nav-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_1();

        match tab {
            0 => {
                panel = panel.child(
                    row()
                        .justify_between()
                        .child(muted("文档目录"))
                        .child(button(cx, "rnav-add-toc", "+ 当前页", false, |s, _| {
                            s.add_custom_outline_item()
                        })),
                );
                let mut items = self.outlines.get(&v.path).cloned().unwrap_or_default();
                if let Some(custom) = self.history.custom_outline.get(&uid) {
                    items.extend(custom.iter().cloned());
                }
                if items.is_empty() {
                    if self.outline_loading.contains(&v.path) {
                        list = list.child(muted("正在解析目录…"));
                    } else {
                        list = list.child(muted("该 PDF 未内置目录，可点右上角「+ 本页」手动标记"));
                    }
                } else {
                    for (ix, item) in items.into_iter().enumerate() {
                        let page = item.page;
                        let active = v.page == page;
                        let indent = (item.level.min(3) as f32) * 12.;
                        list = list.child(
                            row()
                                .id(("toc-item", ix))
                                .pl(px(8. + indent))
                                .pr_2()
                                .py_1()
                                .rounded_md()
                                .cursor_pointer()
                                .when(active, |d| {
                                    d.bg(theme::color(SOFT)).text_color(theme::color(ACC))
                                })
                                .when(!active, |d| d.hover(|d| d.bg(theme::color(0xf1f6ff))))
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(theme::font(-1.))
                                        .child(item.title),
                                )
                                .child(muted(format!("{}", page + 1)).flex_shrink_0())
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    if let Some(view) = s.views.get_mut(&id) {
                                        view.jump_to_page(page);
                                    }
                                    s.maybe_sync_pair(false);
                                    cx.notify();
                                })),
                        );
                    }
                }
            }
            1 => {
                let bms = self.history.bookmarks.get(&uid).cloned().unwrap_or_default();
                let is_marked = bms.iter().any(|b| b.page == v.page);
                panel = panel.child(
                    row()
                        .justify_between()
                        .child(muted(format!("书签 ({})", bms.len())))
                        .child(button(
                            cx,
                            "rnav-toggle-bm",
                            if is_marked { "取消当前页" } else { "+ 收藏此页" },
                            is_marked,
                            |s, _| s.toggle_current_bookmark(),
                        )),
                );
                if bms.is_empty() {
                    list = list.child(muted("暂无书签"));
                } else {
                    for (ix, bm) in bms.into_iter().enumerate() {
                        let page = bm.page;
                        let uid_rm = uid.clone();
                        let active = v.page == page;
                        list = list.child(
                            row()
                                .id(("bm-item", ix))
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .cursor_pointer()
                                .when(active, |d| {
                                    d.bg(theme::color(SOFT)).text_color(theme::color(ACC))
                                })
                                .when(!active, |d| d.hover(|d| d.bg(theme::color(0xf1f6ff))))
                                .justify_between()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(theme::font(-1.))
                                        .child(format!("★ {}", bm.label)),
                                )
                                .child(
                                    div()
                                        .id(("bm-del", ix))
                                        .px_1()
                                        .text_color(theme::color(SUB))
                                        .hover(|d| d.text_color(theme::color(ACC)))
                                        .child("×")
                                        .on_click(cx.listener(move |s, _, _, cx| {
                                            cx.stop_propagation();
                                            if let Some(v) = s.history.bookmarks.get_mut(&uid_rm) {
                                                v.retain(|b| b.page != page);
                                            }
                                            cx.notify();
                                        })),
                                )
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    if let Some(view) = s.views.get_mut(&id) {
                                        view.jump_to_page(page);
                                    }
                                    s.maybe_sync_pair(false);
                                    cx.notify();
                                })),
                        );
                    }
                }
            }
            _ => {
                panel = panel.child(
                    row()
                        .justify_between()
                        .child(muted("独立阅读历史"))
                        .child(
                            row()
                                .gap_1()
                                .child(button(cx, "rnav-back", "←", false, move |s, _| {
                                    if let Some(view) = s.views.get_mut(&id) {
                                        view.go_back();
                                    }
                                    s.maybe_sync_pair(false);
                                }))
                                .child(button(cx, "rnav-fwd", "→", false, move |s, _| {
                                    if let Some(view) = s.views.get_mut(&id) {
                                        view.go_forward();
                                    }
                                    s.maybe_sync_pair(false);
                                })),
                        ),
                );
                let mut entries: Vec<(String, usize, bool)> = Vec::new();
                for (p, _) in v.nav_back.iter().rev().take(20) {
                    entries.push((format!("← 第 {} 页", p + 1), *p, false));
                }
                entries.push((format!("● 当前第 {} 页", v.page + 1), v.page, true));
                for (p, _) in v.nav_forward.iter().rev().take(20) {
                    entries.push((format!("→ 第 {} 页", p + 1), *p, false));
                }
                for (ix, (label, page, is_cur)) in entries.into_iter().enumerate() {
                    list = list.child(
                        row()
                            .id(("hist-item", ix))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .when(is_cur, |d| {
                                d.bg(theme::color(SOFT)).text_color(theme::color(ACC))
                            })
                            .when(!is_cur, |d| d.hover(|d| d.bg(theme::color(0xf1f6ff))))
                            .child(div().text_size(theme::font(-1.)).child(label))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                if !is_cur {
                                    if let Some(view) = s.views.get_mut(&id) {
                                        view.jump_to_page(page);
                                    }
                                    s.maybe_sync_pair(false);
                                    cx.notify();
                                }
                            })),
                    );
                }
            }
        }

        panel.child(list).into_any_element()
    }

    pub(super) fn pair_pane(
        &mut self,
        left: f32,
        panel_top: f32,
        width: f32,
        height: f32,
        dpi: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut panel = div()
            .id("pair-panel")
            .relative()
            .w(px(width))
            .h(px(height))
            .overflow_hidden()
            .bg(theme::desk_bg())
            .on_scroll_wheel(cx.listener(move |s, e: &ScrollWheelEvent, _, cx| {
                s.pair_focused = true;
                let d = e.delta.pixel_delta(px(36.));
                if let Some((_, pv)) = &mut s.pair_view {
                    if e.modifiers.control {
                        let f = if d.y > px(0.) { 1.1 } else { 1. / 1.1 };
                        pv.scale(
                            f,
                            f32::from(e.position.x) - left,
                            f32::from(e.position.y) - panel_top,
                        );
                    } else {
                        pv.wheel(f32::from(d.x), f32::from(d.y), e.modifiers.shift);
                    }
                }
                s.maybe_sync_pair(true);
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    s.keyboard.focus(w);
                    s.pair_focused = true;
                    if e.click_count == 2 {
                        if let Some((_, pv)) = &mut s.pair_view {
                            pv.scale(0., pv.width / 2., pv.height / 2.);
                        }
                        s.maybe_sync_pair(true);
                    }
                    cx.notify();
                }),
            );

        let Some((_, pv)) = &mut self.pair_view else {
            return panel.into_any_element();
        };
        pv.width = width;
        pv.height = height;
        let w = pv.page_width();
        let edge = if w > width {
            (w - width) / 2. + 12.
        } else {
            0.
        };
        let Some(sizes) = self.sizes.get(&pv.path) else {
            return panel.child(muted("正在读取对照译文…")).into_any_element();
        };
        pv.page = pv.page.min(sizes.len() - 1);
        let h = |i: usize| w * sizes[i].1 / sizes[i].0;
        let y_at = |idx: usize| (0..idx).map(|i| h(i) + 12.).sum::<f32>();
        if let Some((x, y)) = pv.anchor.take() {
            pv.x = x * w;
            pv.y = y_at(pv.page) + y * h(pv.page);
        }
        if pv.jump {
            pv.y = y_at(pv.page);
            pv.jump = false;
        }
        pv.y = pv.y.clamp(0., (y_at(sizes.len()) + 12. - height).max(0.));
        pv.x = pv.x.clamp(-edge, edge);
        let x = (width - w) / 2. - pv.x;
        let mut y = 12. - pv.y;
        let mut now = vec![];
        let mut pages = vec![];
        for i in 0..sizes.len() {
            let ph = h(i);
            if y <= height * 0.32 {
                pv.page = i;
            }
            if y + ph > 0. && y < height {
                let full_w = (w * dpi).round().max(1.) as u32;
                let preview = pdf::preview_width(full_w, sizes[i].1 / sizes[i].0);
                let k = Key {
                    path: pv.path.clone(),
                    index: i,
                    width: preview,
                    clip: None,
                };
                now.push(k.clone());
                pages.push((k, y, ph));
            }
            y += ph + 12.;
            if y >= height {
                break;
            }
        }
        pv.fraction = (pv.y - y_at(pv.page)) / h(pv.page);
        if now != pv.visible {
            pv.rev.fetch_add(1, Ordering::Relaxed);
            for k in &pv.visible {
                self.pending.remove(k);
            }
            pv.visible = now;
        }
        for k in &pv.visible {
            if !self.tiles.contains_key(k)
                && !self.failed.contains(&pv.path)
                && self.pending.insert(k.clone())
            {
                let _ = self.tx.try_send(Job::Paint(
                    k.clone(),
                    pv.rev.clone(),
                    pv.rev.load(Ordering::Relaxed),
                ));
            }
        }
        for (k, top, ph) in pages {
            let mut page = div()
                .absolute()
                .top(px(top))
                .left(px(x))
                .w(px(w))
                .h(px(ph))
                .bg(white())
                .rounded(px(2.))
                .border_1()
                .border_color(rgba(0x00000018))
                .shadow_lg()
                .overflow_hidden();
            if let Some((_, t)) = self.tiles.get_key_value(&k).or_else(|| {
                self.tiles.iter().find(|(other, _)| {
                    other.clip.is_none() && other.path == k.path && other.index == k.index
                })
            }) {
                page = page.child(img(t.image.clone()).size_full().object_fit(ObjectFit::Fill));
            } else {
                page = page.child(muted(format!("  第 {} 页", k.index + 1)));
            }
            panel = panel.child(page);
        }
        panel.into_any_element()
    }

    pub(super) fn zoom_menu_view(
        &self,
        pos: Point<Pixels>,
        w: f32,
        h: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut card = col()
            .absolute()
            .left(px((f32::from(pos.x) - 18.).min(w - 172.).max(4.)))
            .top(px((f32::from(pos.y) + 8.).min(h - 176.).max(4.)))
            .w(px(164.))
            .p_1()
            .gap_1()
            .bg(theme::surface())
            .rounded_lg()
            .border_1()
            .border_color(theme::color(LINE))
            .shadow_lg()
            .occlude();
        card = card.child(
            row()
                .px_1()
                .py_1()
                .gap_1()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .border_1()
                        .border_color(theme::color(LINE))
                        .rounded_md()
                        .overflow_hidden()
                        .child(self.zoom_input.clone()),
                )
                .child(
                    div()
                        .id("zoom-apply-btn")
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .bg(theme::color(SOFT))
                        .text_color(theme::color(ACC))
                        .text_size(theme::font(-1.))
                        .child("应用")
                        .on_click(cx.listener(|s, _, w, cx| {
                            s.apply_zoom_input(w, cx);
                            s.zoom_menu = None;
                            cx.notify();
                        })),
                ),
        );
        let items: [(&str, &str); 3] = [
            ("适宽", "Ctrl+0"),
            ("适页", ""),
            ("实际大小", ""),
        ];
        for (i, (label, hint)) in items.into_iter().enumerate() {
            card = card.child(
                row()
                    .id(("zoom-preset-item", i))
                    .px_3()
                    .h(px(32.))
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                    .child(label)
                    .child(div().flex_1())
                    .when(!hint.is_empty(), |d| d.child(muted(hint)))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.zoom_menu = None;
                        match i {
                            0 => {
                                if let Some(v) = s.views.get_mut(&s.focus) {
                                    v.scale(0., v.width / 2., v.height / 2.);
                                }
                                s.maybe_sync_pair(false);
                            }
                            1 => s.fit_page_focused(),
                            _ => s.actual_size_focused(),
                        }
                        s.keyboard.focus(w);
                        cx.notify();
                    })),
            );
        }
        let mut outside = div().absolute().inset_0();
        for button in [MouseButton::Left, MouseButton::Right] {
            outside = outside.on_mouse_down(
                button,
                cx.listener(|s, _, w, cx| {
                    s.zoom_menu = None;
                    s.keyboard.focus(w);
                    cx.notify();
                }),
            );
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .child(outside)
            .child(card)
    }

    pub(super) fn mode_menu_view(
        &self,
        pos: Point<Pixels>,
        w: f32,
        h: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = self.focus;
        let cur_mode = self.views.get(&id).map_or(0, |v| v.mode);
        let a = self.active.unwrap_or(id);
        let has_pair = self.paper_has_translation(a);
        let pair_active = self.right.is_none()
            && self.pair_view.as_ref().is_some_and(|(pid, _)| *pid == a);
        let avail = self.modes.get(&id).copied().unwrap_or([true, false, false]);

        let mut card = col()
            .absolute()
            .left(px((f32::from(pos.x) - 18.).min(w - 180.).max(4.)))
            .top(px((f32::from(pos.y) + 8.).min(h - 200.).max(4.)))
            .w(px(172.))
            .p_1()
            .bg(theme::surface())
            .rounded_lg()
            .border_1()
            .border_color(theme::color(LINE))
            .shadow_lg()
            .occlude();

        for (m, name) in MODES.iter().enumerate() {
            if avail[m] {
                let active = m == cur_mode && !pair_active;
                card = card.child(
                    row()
                        .id(("mode-menu-item", m))
                        .px_3()
                        .h(px(32.))
                        .rounded_md()
                        .cursor_pointer()
                        .when(active, |d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                        .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                        .child(*name)
                        .child(div().flex_1())
                        .when(active, |d| d.child("✓"))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.mode_menu = None;
                            s.pair_view = None;
                            s.open(id, m);
                            s.keyboard.focus(w);
                            cx.notify();
                        })),
                );
            }
        }
        if has_pair {
            card = card.child(div().my_1().h(px(1.)).bg(theme::color(LINE)));
            card = card.child(
                row()
                    .id("mode-menu-pair")
                    .px_3()
                    .h(px(32.))
                    .rounded_md()
                    .cursor_pointer()
                    .when(pair_active, |d| {
                        d.bg(theme::color(SOFT)).text_color(theme::color(ACC))
                    })
                    .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                    .child("同篇原译对照")
                    .child(div().flex_1())
                    .when(pair_active, |d| d.child("✓"))
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.mode_menu = None;
                        s.toggle_pair_compare();
                        s.keyboard.focus(w);
                        cx.notify();
                    })),
            );
            if pair_active {
                card = card.child(
                    row()
                        .id("mode-menu-sync")
                        .px_3()
                        .h(px(32.))
                        .rounded_md()
                        .cursor_pointer()
                        .when(self.sync_scroll, |d| {
                            d.bg(theme::color(SOFT)).text_color(theme::color(ACC))
                        })
                        .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                        .child("同步滚动缩放")
                        .child(div().flex_1())
                        .when(self.sync_scroll, |d| d.child("✓"))
                        .on_click(cx.listener(|s, _, w, cx| {
                            s.mode_menu = None;
                            s.sync_scroll = !s.sync_scroll;
                            if s.sync_scroll {
                                s.maybe_sync_pair(false);
                            }
                            s.keyboard.focus(w);
                            cx.notify();
                        })),
                );
            }
        }

        let mut outside = div().absolute().inset_0();
        for button in [MouseButton::Left, MouseButton::Right] {
            outside = outside.on_mouse_down(
                button,
                cx.listener(|s, _, w, cx| {
                    s.mode_menu = None;
                    s.keyboard.focus(w);
                    cx.notify();
                }),
            );
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .child(outside)
            .child(card)
    }

    pub(super) fn find_menu_view(
        &self,
        pos: Point<Pixels>,
        w: f32,
        h: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut card = col()
            .absolute()
            .left(px((f32::from(pos.x) - 100.).min(w - 172.).max(4.)))
            .top(px((f32::from(pos.y) + 8.).min(h - 140.).max(4.)))
            .w(px(164.))
            .p_1()
            .bg(theme::surface())
            .rounded_lg()
            .border_1()
            .border_color(theme::color(LINE))
            .shadow_lg()
            .occlude();

        let opts = [
            ("区分大小写 (Aa)", self.find_opts.case_sensitive),
            ("整词匹配 (W)", self.find_opts.whole_word),
            ("跨行/连字符 (↵)", self.find_opts.cross_line),
        ];
        for (i, (label, active)) in opts.into_iter().enumerate() {
            card = card.child(
                row()
                    .id(("find-opt-item", i))
                    .px_3()
                    .h(px(32.))
                    .rounded_md()
                    .cursor_pointer()
                    .when(active, |d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                    .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                    .child(label)
                    .child(div().flex_1())
                    .when(active, |d| d.child("✓"))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        match i {
                            0 => s.find_opts.case_sensitive = !s.find_opts.case_sensitive,
                            1 => s.find_opts.whole_word = !s.find_opts.whole_word,
                            _ => s.find_opts.cross_line = !s.find_opts.cross_line,
                        }
                        if let Some(v) = s.views.get_mut(&s.focus) {
                            v.clear_find();
                        }
                        s.search(cx);
                        s.find_menu = None;
                        s.keyboard.focus(w);
                        cx.notify();
                    })),
            );
        }

        let mut outside = div().absolute().inset_0();
        for button in [MouseButton::Left, MouseButton::Right] {
            outside = outside.on_mouse_down(
                button,
                cx.listener(|s, _, w, cx| {
                    s.find_menu = None;
                    s.keyboard.focus(w);
                    cx.notify();
                }),
            );
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .child(outside)
            .child(card)
    }

    pub(super) fn annot_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let id = self.focus;
        let is_orig = self.views.get(&id).is_some_and(|v| v.mode == 0);
        let mut bar = row()
            .id("annot-subbar")
            .h(px(ANNOT_BAR_HEIGHT))
            .flex_shrink_0()
            .px_3()
            .gap_2()
            .bg(theme::color(BG))
            .border_b_1()
            .border_color(theme::color(LINE));

        if !is_orig {
            bar = bar
                .child(muted("当前为译文/双语版本，仅原文支持写入标准 PDF 批注"))
                .child(button(cx, "annot-switch-orig", "切换原文", true, move |s, _| {
                    s.pair_view = None;
                    s.open(id, 0);
                }))
                .child(button(cx, "annot-sub-copy", "复制选区", false, |s, cx| {
                    s.copy_selection(cx);
                }));
            return bar.into_any_element();
        }

        for (ci, &(name, rgba, hex)) in annot::COLORS.iter().enumerate() {
            let active = self.annot_color == ci;
            bar = bar.child(
                div()
                    .id(("annot-bar-color", ci))
                    .flex_shrink_0()
                    .px_1()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .when(active, |d| d.bg(theme::color(SOFT)))
                    .hover(|d| d.bg(theme::color(SOFT)))
                    .child(
                        row()
                            .gap_1()
                            .child(
                                div()
                                    .w(px(14.))
                                    .h(px(14.))
                                    .rounded_full()
                                    .bg(rgb(hex))
                                    .border_1()
                                    .border_color(if active {
                                        theme::color(ACC)
                                    } else {
                                        theme::color(LINE)
                                    }),
                            )
                            .child(div().text_size(theme::font(-2.)).child(name)),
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

        let bar_btn = |cx: &mut Context<Self>,
                       bid: &'static str,
                       label: &'static str,
                       kind: pdf::AnnotKind,
                       open_edit: bool,
                       hint: &'static str| {
            div()
                .id(bid)
                .flex_shrink_0()
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                .child(label)
                .on_click(cx.listener(move |s, _, w, cx| {
                    if s.selection_info().is_some() {
                        let rgba = annot::COLORS[s.annot_color.min(annot::COLORS.len() - 1)].1;
                        s.create_text_annot(kind, rgba, String::new(), open_edit, w, cx);
                    } else {
                        s.error = hint.into();
                    }
                    cx.notify();
                }))
        };

        bar = bar
            .child(div().w(px(1.)).h(px(18.)).bg(theme::color(LINE)))
            .child(bar_btn(
                cx,
                "annot-bar-hl",
                "高亮",
                pdf::AnnotKind::Highlight,
                false,
                "请先在原文拖选文字后再高亮",
            ))
            .child(bar_btn(
                cx,
                "annot-bar-ul",
                "下划线",
                pdf::AnnotKind::Underline,
                false,
                "请先在原文拖选文字后再画下划线",
            ))
            .child(bar_btn(
                cx,
                "annot-bar-st",
                "删除线",
                pdf::AnnotKind::Strikeout,
                false,
                "请先在原文拖选文字后再画删除线",
            ))
            .child(button(cx, "annot-bar-box", "框选", self.box_mode, |s, _| {
                s.box_mode = !s.box_mode;
                if s.box_mode {
                    s.snip_mode = false;
                    s.hand = false;
                    s.pan = None;
                    s.selecting = false;
                    s.selection = None;
                } else {
                    s.box_drag = None;
                }
            }))
            .child(button(cx, "annot-bar-snip", "截屏 (Alt+S)", self.snip_mode, |s, _| {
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
            }))
            .child(bar_btn(
                cx,
                "annot-bar-note",
                "文字批注",
                pdf::AnnotKind::Highlight,
                true,
                "请先在原文拖选文字后再添加文字批注",
            ))
            .child(button(cx, "annot-bar-exc", "摘录", false, |s, cx| {
                if s.selection_info().is_some() {
                    s.create_excerpt_from_selection(cx);
                } else {
                    s.error = "请先在原文拖选文字后再摘录".into();
                }
            }))
            .child(button(cx, "annot-bar-copy", "复制", false, |s, cx| {
                s.copy_selection(cx);
            }));

        bar.into_any_element()
    }
}
