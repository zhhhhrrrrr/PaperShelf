use super::*;

pub struct Preview {
    pub id: usize,
    pub path: PathBuf,
    pub mode: usize,
    pub page: usize,
    pub rev: Arc<AtomicU64>,
    pub visible: Vec<Key>,
}

impl Preview {
    fn new(id: usize, path: PathBuf, mode: usize) -> Self {
        Self {
            id,
            path,
            mode,
            page: 0,
            rev: Arc::new(AtomicU64::new(1)),
            visible: vec![],
        }
    }
    fn cancel(&self) {
        self.rev.fetch_add(1, Ordering::Relaxed);
    }
}

impl Shelf {
    pub(super) fn toggle_preview(&mut self, id: usize, w: &mut Window) {
        if self.preview.is_some() {
            self.close_preview(Some(w));
            return;
        }
        let Some(path) = self.papers[id].path(0) else {
            self.error = "未找到该论文的本地 PDF，无法预览".into();
            return;
        };
        let p = &self.papers[id];
        self.modes
            .entry(id)
            .or_insert_with(|| [true, p.path(1).is_some(), p.path(2).is_some()]);
        self.status_popup = None;
        self.menu = None;
        self.error.clear();
        if !self.sizes.contains_key(&path) && self.loading.insert(path.clone()) {
            let _ = self.tx.try_send(Job::Open(path.clone()));
        }
        self.preview = Some(Preview::new(id, path, 0));
    }
    pub(super) fn preview_switch_mode(&mut self, mode: usize) {
        let Some(prev) = self.preview.as_mut() else {
            return;
        };
        if prev.mode == mode {
            return;
        }
        let Some(path) = self.papers[prev.id].path(mode) else {
            self.error = "未找到该版本的本地 PDF".into();
            return;
        };
        prev.cancel();
        prev.visible.clear();
        prev.path = path.clone();
        prev.mode = mode;
        prev.page = 0;
        self.error.clear();
        if !self.sizes.contains_key(&path) && self.loading.insert(path.clone()) {
            let _ = self.tx.try_send(Job::Open(path));
        }
    }
    pub(super) fn close_preview(&mut self, mut window: Option<&mut Window>) {
        let Some(prev) = self.preview.take() else {
            return;
        };
        prev.cancel();
        let used_by_tab = self.views.values().any(|v| v.path == prev.path);
        if !used_by_tab {
            self.pending.retain(|k| k.path != prev.path);
            let drop_keys: Vec<_> = self
                .tiles
                .keys()
                .filter(|k| k.path == prev.path)
                .cloned()
                .collect();
            for k in drop_keys {
                if let Some(t) = self.tiles.remove(&k) {
                    if let Some(w) = window.as_deref_mut() {
                        let _ = w.drop_image(t.image);
                    }
                }
            }
            self.sizes.remove(&prev.path);
            self.loading.remove(&prev.path);
            self.failed.remove(&prev.path);
        }
        let retain: Vec<PathBuf> = [self.active, self.right]
            .into_iter()
            .flatten()
            .filter_map(|id| self.views.get(&id).map(|v| v.path.clone()))
            .collect();
        self.visible_docs = retain.clone();
        let _ = self.tx.try_send(Job::Retain(retain));
        if let Some(w) = window {
            self.keyboard.focus(w);
        }
    }
    pub(super) fn preview_step(&mut self, delta: isize) {
        let Some(prev) = self.preview.as_mut() else {
            return;
        };
        let total = self.sizes.get(&prev.path).map_or(0, Vec::len);
        if total == 0 {
            return;
        }
        let next = (prev.page as isize + delta).clamp(0, total.saturating_sub(1) as isize) as usize;
        if next != prev.page {
            prev.page = next;
        }
    }
    pub(super) fn preview_key(&mut self, key: &str, w: &mut Window) -> bool {
        let Some(prev) = &self.preview else {
            return false;
        };
        let id = prev.id;
        let mode = prev.mode;
        match key {
            "escape" | "space" => self.close_preview(Some(w)),
            "left" | "up" | "pageup" => self.preview_step(-1),
            "right" | "down" | "pagedown" => self.preview_step(1),
            "enter" => {
                self.close_preview(Some(w));
                self.open(id, mode);
            }
            _ => return true,
        }
        true
    }
    pub(super) fn preview_modal(
        &mut self,
        win_w: f32,
        win_h: f32,
        dpi: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(prev) = self.preview.as_mut() else {
            return div().into_any_element();
        };
        let id = prev.id;
        let mode = prev.mode;
        let path = prev.path.clone();
        let page = prev.page;
        let rev = prev.rev.clone();
        let modal_w = (win_w - 120.).clamp(420., 860.);
        let modal_h = (win_h - 90.).clamp(360., 820.);
        let body_w = (modal_w - 48.).max(240.);
        let body_h = (modal_h - 110.).max(200.);
        let title = self.papers[id].title.clone();
        let modes = *self.modes.get(&id).unwrap_or(&[true, false, false]);
        let sizes = self.sizes.get(&path).cloned();
        let total = sizes.as_ref().map_or(0, Vec::len);
        let page = page.min(total.saturating_sub(1));
        if let Some(prev) = self.preview.as_mut() {
            prev.page = page;
            prev.visible.clear();
        }

        let mut content = col()
            .flex_1()
            .min_h_0()
            .w_full()
            .items_center()
            .justify_center()
            .bg(theme::color(BG))
            .overflow_hidden()
            .p_4();

        if let Some(sz_list) = sizes.as_ref().filter(|s| !s.is_empty()) {
            let sz = sz_list[page];
            let ratio = sz.1 / sz.0.max(1.);
            let (dw, dh) = if body_w * ratio <= body_h {
                (body_w, body_w * ratio)
            } else {
                (body_h / ratio.max(0.1), body_h)
            };
            let pixel_w = (dw * dpi).round().clamp(320., 2200.) as u32;
            let key = Key {
                path: path.clone(),
                index: page,
                width: pixel_w,
                clip: None,
            };
            if let Some(prev) = self.preview.as_mut() {
                prev.visible.push(key.clone());
            }
            if let Some(tile) = self.tiles.get(&key) {
                content = content.child(
                    div()
                        .bg(rgb(0xffffff))
                        .border_1()
                        .border_color(theme::color(LINE))
                        .shadow_sm()
                        .child(img(tile.image.clone()).w(px(dw)).h(px(dh))),
                );
            } else {
                if !self.failed.contains(&path) && self.pending.insert(key.clone()) {
                    let ticket = rev.load(Ordering::Relaxed);
                    let _ = self.tx.try_send(Job::Paint(key, rev, ticket));
                }
                content = content.child(muted("正在渲染预览页…"));
            }
        } else if self.failed.contains(&path) {
            content = content.child(muted("无法加载该 PDF 预览"));
        } else {
            content = content.child(muted("正在打开预览…"));
        }

        let mut header = row()
            .h(px(46.))
            .px_4()
            .gap_2()
            .flex_shrink_0()
            .border_b_1()
            .border_color(theme::color(LINE))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            );
        for (m, label) in MODES.iter().enumerate() {
            if modes[m] {
                header = header.child(button(
                    cx,
                    ("preview-mode", m),
                    *label,
                    mode == m,
                    move |s, _| s.preview_switch_mode(m),
                ));
            }
        }
        header = header
            .child(button(cx, "preview-open-tab", "在标签中打开", true, move |s, _| {
                s.close_preview(None);
                s.open(id, mode);
            }))
            .child(button(cx, "preview-close", "×", false, |s, _| {
                s.close_preview(None);
            }));

        let footer = row()
            .h(px(42.))
            .px_4()
            .gap_2()
            .flex_shrink_0()
            .border_t_1()
            .border_color(theme::color(LINE))
            .child(button(cx, "preview-prev", "上一页", false, |s, _| {
                s.preview_step(-1)
            }))
            .child(muted(if total == 0 {
                "0 / 0".to_owned()
            } else {
                format!("{} / {}", page + 1, total)
            }))
            .child(button(cx, "preview-next", "下一页", false, |s, _| {
                s.preview_step(1)
            }))
            .child(div().flex_1())
            .child(muted("空格 / Esc 关闭并释放资源 · 不记入最近阅读"));

        div()
            .id("preview-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x1a2b4138))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    s.close_preview(Some(w));
                    cx.notify()
                }),
            )
            .child(
                col()
                    .id("preview-card")
                    .w(px(modal_w))
                    .h(px(modal_h))
                    .bg(theme::surface())
                    .border_1()
                    .border_color(theme::color(LINE))
                    .rounded_lg()
                    .shadow_lg()
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(header)
                    .child(content)
                    .child(footer),
            )
            .into_any_element()
    }
}
