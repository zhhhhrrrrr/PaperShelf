use super::*;
const PAGE: usize = 8;
impl Shelf {
    pub(super) fn tab_strip(&self, w: f32, cx: &mut Context<Self>) -> Div {
        let available = (w
            - 325.
            - (self
                .tools
                .prefs
                .font_size
                .unwrap_or(theme::DEFAULT_FONT)
                .saturating_sub(14) as f32)
                * 18.
            - if cfg!(windows) { 144. } else { 0. }
            - if self.tools.tab_open { 105. } else { 0. }
            - if self.active.is_none() || self.tools.settings {
                0.
            } else if self.right.is_some() {
                248.
            } else {
                124.
            })
        .max(160.);
        let width = (available / self.tabs.len().max(1) as f32).clamp(130., 244.);
        let count = (available / width + 0.0001).floor().max(1.) as usize;
        let keep = self.pins.len().min(count.saturating_sub(1));
        let start = self
            .tabs
            .iter()
            .position(|&i| i == self.focus)
            .unwrap_or(0)
            .saturating_sub(count - 1);
        let mut bar = row()
            .h(px(TAB_HEIGHT))
            .flex_shrink_0()
            .bg(theme::sidebar_bg())
            .pl_3()
            .gap_1()
            .child(
                div()
                    .when(cfg!(windows), |d| {
                        d.window_control_area(WindowControlArea::Drag)
                    })
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .text_size(theme::font(2.))
                    .font_weight(FontWeight::MEDIUM)
                    .mr_3()
                    .child("PaperShelf"),
            )
            .child(
                button(cx, "library", "文献库", false, |s, _| {
                    s.exit_settings();
                    s.active = None;
                    s.right = None;
                    s.error.clear()
                })
                .when(self.active.is_none() && !self.tools.settings, |b| {
                    b.bg(theme::surface()).shadow_sm()
                }),
            );
        for &id in self
            .tabs
            .iter()
            .take(keep)
            .chain(self.tabs.iter().skip(keep + start).take(count - keep))
        {
            let selected = !self.tools.settings && self.active.is_some() && self.focus == id;
            let title = self.papers[id].title.clone();
            let locked = self.locks.contains(&id);
            let tab = row()
                .id(("tab-wrap", id))
                .w(px(width))
                .h(px(34.))
                .flex_shrink_0()
                .rounded_lg()
                .pr_1()
                .cursor_pointer()
                .when(selected, |d| d.bg(theme::surface()).shadow_sm())
                .when(!selected, |d| {
                    d.text_color(theme::color(0x485c75))
                        .hover(|d| d.bg(theme::color(0xe6ecf5)))
                })
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        s.open_tab_menu(id, e.position, w);
                        cx.notify()
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |s, _, _, cx| {
                        s.close(id);
                        cx.notify()
                    }),
                )
                .child(
                    row()
                        .id(("tab", id))
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .pl_3()
                        .pr_1()
                        .when(self.pins.contains(&id), |d| {
                            d.child(
                                div()
                                    .font_family("Segoe MDL2 Assets")
                                    .flex_shrink_0()
                                    .text_size(theme::font(0.))
                                    .text_color(theme::color(ACC))
                                    .mr_1()
                                    .child("\u{E840}"),
                            )
                        })
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .text_size(theme::font(0.))
                                .truncate()
                                .child(title.clone()),
                        )
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.switch_tab(id);
                            cx.notify()
                        }))
                        .on_drag(DragTab(id, short(&title, 24)), |d, _, _, cx| {
                            cx.new(|_| d.clone())
                        }),
                )
                .when(locked, |d| d.child(muted("锁").mr_1()))
                .when(!locked, |d| {
                    d.child(
                        row()
                            .id(("close", id))
                            .flex_shrink_0()
                            .size(px(25.))
                            .justify_center()
                            .rounded_md()
                            .text_color(theme::color(SUB))
                            .text_size(px(17.))
                            .hover(|d| d.bg(theme::color(0xdde5f0)).text_color(theme::color(INK)))
                            .child("×")
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.close(id);
                                cx.notify()
                            })),
                    )
                })
                .drag_over::<DragTab>(|d, _, _, _| d.bg(theme::color(0xdce9ff)))
                .on_drop(cx.listener(move |s, d: &DragTab, _, cx| {
                    s.ghost = None;
                    if s.pins.contains(&id) != s.pins.contains(&d.0) {
                        return;
                    }
                    if let (Some(from), Some(to)) = (
                        s.tabs.iter().position(|i| *i == d.0),
                        s.tabs.iter().position(|i| *i == id),
                    ) {
                        s.tabs.remove(from);
                        s.tabs.insert(to, d.0);
                        cx.notify()
                    }
                }));
            bar = bar.child(tab);
        }
        if self.tools.tab_open {
            bar = bar.child(
                row()
                    .id("settings-tab")
                    .flex_shrink_0()
                    .h(px(34.))
                    .rounded_lg()
                    .pr_1()
                    .when(self.tools.settings, |d| d.bg(theme::surface()).shadow_sm())
                    .hover(|d| d.bg(theme::color(SOFT)))
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(|s, _, w, cx| {
                            s.close_settings(w);
                            cx.notify()
                        }),
                    )
                    .child(
                        row()
                            .id("settings-activate")
                            .cursor_pointer()
                            .px_3()
                            .h_full()
                            .child("设置")
                            .on_click(cx.listener(|s, _, w, cx| s.show_settings(w, cx))),
                    )
                    .child(
                        row()
                            .id("settings-close")
                            .size(px(25.))
                            .justify_center()
                            .cursor_pointer()
                            .rounded_md()
                            .hover(|d| d.bg(theme::color(LINE)))
                            .child("×")
                            .on_click(cx.listener(|s, _, w, cx| {
                                s.close_settings(w);
                                cx.notify()
                            })),
                    ),
            );
        }
        bar.child(
            row()
                .id("add-paper")
                .size(px(34.))
                .flex_shrink_0()
                .rounded_lg()
                .justify_center()
                .cursor_pointer()
                .text_size(px(22.))
                .hover(|d| d.bg(theme::color(0xdfe7f2)))
                .child("+")
                .on_click(cx.listener(|s, _, w, cx| s.show_picker(w, cx))),
        )
        .when(self.tabs.len() > count, |d| {
            d.child(
                row()
                    .id("open-tabs")
                    .cursor_pointer()
                    .rounded_md()
                    .px_1()
                    .h(px(30.))
                    .hover(|d| d.bg(theme::color(SOFT)))
                    .child(muted(format!("{} ▾", self.tabs.len())))
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.show_picker(w, cx);
                        s.pick_tabs = true
                    })),
            )
        })
        .child(div().flex_1().h(px(34.)).when(cfg!(windows), |d| {
            d.window_control_area(WindowControlArea::Drag)
        }))
    }
    pub(super) fn show_picker(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.begin_picker(false, w, cx)
    }
    pub(super) fn begin_picker(&mut self, commands: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.tools.recording = None;
        self.tools.palette = commands;
        self.pick_tabs = false;
        let q = input::new(
            cx,
            if commands {
                "搜索命令、英文或拼音首字母"
            } else {
                "搜索标题、专题或关键词"
            },
        );
        cx.observe(&q, |s, _, cx| {
            s.pick_index = 0;
            cx.notify()
        })
        .detach();
        q.focus_handle(cx).focus(w);
        self.picker = Some(q);
        self.pick_index = 0;
        cx.notify()
    }
    fn choices(&self, cx: &App) -> Vec<usize> {
        let q = self
            .picker
            .as_ref()
            .unwrap()
            .read(cx)
            .content
            .to_lowercase();
        if self.tools.palette {
            return self.commands(&q);
        }
        let terms: Vec<_> = q.split_whitespace().collect();
        if self.pick_tabs {
            return self
                .tabs
                .iter()
                .copied()
                .filter(|&id| terms.iter().all(|t| self.papers[id].terms.contains(*t)))
                .collect();
        }
        let mut ids: Vec<_> = (0..self.papers.len())
            .filter(|&id| terms.iter().all(|t| self.papers[id].terms.contains(*t)))
            .collect();
        ids.sort_by_key(|i| self.tabs.contains(i));
        ids
    }
    fn finish_pick(&mut self, id: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        let commands = std::mem::take(&mut self.tools.palette);
        self.picker = None;
        self.keyboard.focus(w);
        if let Some(id) = id {
            if commands {
                self.run_command(id, w, cx)
            } else {
                self.switch_tab(id)
            }
        }
        cx.notify()
    }
    pub(super) fn picker_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        if key == "escape" {
            self.finish_pick(None, w, cx);
            return;
        }
        if !matches!(key, "enter" | "up" | "down" | "pageup" | "pagedown") {
            return;
        }
        let ids = self.choices(cx);
        if key == "enter" {
            if let Some(&id) = ids.get(self.pick_index) {
                self.finish_pick(Some(id), w, cx)
            }
            return;
        }
        let delta = match key {
            "up" => -1,
            "down" => 1,
            "pageup" => -(PAGE as isize),
            _ => PAGE as isize,
        };
        self.pick_index = self
            .pick_index
            .saturating_add_signed(delta)
            .min(ids.len().saturating_sub(1));
        cx.notify()
    }
    pub(super) fn picker_view(&self, cx: &mut Context<Self>) -> Div {
        let ids = self.choices(cx);
        let start = self.pick_index / PAGE * PAGE;
        let mut card = col()
            .w(px(680.))
            .bg(theme::surface())
            .rounded_xl()
            .shadow_lg()
            .p_3()
            .gap_1()
            .child(
                row()
                    .justify_between()
                    .px_2()
                    .child(if self.tools.palette {
                        "命令面板"
                    } else if self.pick_tabs {
                        "切换标签"
                    } else {
                        "打开论文"
                    })
                    .child(muted("Esc 关闭")),
            )
            .child(
                div()
                    .border_1()
                    .border_color(theme::color(0x98baf2))
                    .rounded_md()
                    .my_2()
                    .child(self.picker.as_ref().unwrap().clone()),
            );
        if ids.is_empty() {
            card = card.child(
                muted(if self.tools.palette {
                    "没有匹配的可用命令"
                } else {
                    "没有匹配的论文"
                })
                .p_3(),
            )
        }
        for (k, &id) in ids.iter().enumerate().skip(start).take(PAGE) {
            card = card.child(
                row()
                    .id(("pick", id))
                    .h(px(42.))
                    .gap_3()
                    .px_2()
                    .rounded_md()
                    .cursor_pointer()
                    .when(k == self.pick_index, |d| d.bg(theme::color(SOFT)))
                    .hover(|d| d.bg(theme::color(BG)))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .child(if self.tools.palette {
                                self.command_label(id)
                            } else {
                                self.papers[id].title.clone()
                            }),
                    )
                    .child(
                        muted(if self.tools.palette {
                            self.binding(id)
                        } else if self.tabs.contains(&id) {
                            "已打开".to_string()
                        } else {
                            self.papers[id].date.clone()
                        })
                        .flex_shrink_0(),
                    )
                    .on_click(cx.listener(move |s, _, w, cx| s.finish_pick(Some(id), w, cx))),
            );
        }
        let n = ids.len();
        card = card.child(
            row()
                .child(muted(format!("{} 项    ·    ↑ ↓ 选择    Enter 确认", n)))
                .child(div().flex_1())
                .when(start > 0, |d| {
                    d.child(button(cx, "back-page", "上一页", false, |s, _| {
                        s.pick_index -= PAGE
                    }))
                })
                .when(start + PAGE < n, |d| {
                    d.child(button(cx, "next-page", "下一页", false, move |s, _| {
                        s.pick_index = start + PAGE
                    }))
                }),
        );
        col()
            .absolute()
            .inset_0()
            .bg(rgba(0x16283f25))
            .items_center()
            .pt(px(60.))
            .occlude()
            .child(
                div()
                    .id("picker-away")
                    .absolute()
                    .inset_0()
                    .on_click(cx.listener(|s, _, w, cx| s.finish_pick(None, w, cx))),
            )
            .child(card.occlude())
    }
}

#[cfg(windows)]
pub(super) fn window_buttons(maximized: bool) -> Div {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    #[link(name = "user32")]
    unsafe extern "system" {
        fn PostMessageW(hwnd: isize, msg: u32, wp: usize, lp: isize) -> i32;
        fn IsZoomed(hwnd: isize) -> i32;
    }
    let mut controls = row().flex_shrink_0();
    for (i, icon) in [
        "\u{e921}",
        if maximized { "\u{e923}" } else { "\u{e922}" },
        "\u{e8bb}",
    ]
    .into_iter()
    .enumerate()
    {
        controls = controls.child(
            row()
                .id(("caption", i))
                .w(px(44.))
                .h(px(40.))
                .justify_center()
                .font_family("Segoe MDL2 Assets")
                .text_size(px(12.))
                .when(i == 1, |d| d.window_control_area(WindowControlArea::Max))
                .hover(move |d| {
                    if i == 2 {
                        d.bg(gpui::rgb(0xc42b1c)).text_color(white())
                    } else {
                        d.bg(theme::color(0xdfe7f2))
                    }
                })
                .child(icon)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, w, cx| {
                    cx.stop_propagation();
                    let Ok(handle) = w.window_handle() else {
                        return;
                    };
                    let RawWindowHandle::Win32(h) = handle.as_raw() else {
                        return;
                    };
                    let hwnd = h.hwnd.get();
                    // Use the system command queue, including WM_CLOSE and the session-save callback.
                    let cmd = match i {
                        0 => 0xf020,
                        1 if unsafe { IsZoomed(hwnd) } != 0 => 0xf120,
                        1 => 0xf030,
                        _ => 0xf060,
                    };
                    unsafe {
                        PostMessageW(hwnd, 0x0112, cmd, 0);
                    }
                }),
        );
    }
    controls
}
