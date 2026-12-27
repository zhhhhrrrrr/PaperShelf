use super::*;
use gpui::StyledImage;
fn clips(full_w: u32, full_h: u32, view: [f32; 4]) -> Vec<pdf::Clip> {
    const SIDE: u32 = 1024;
    let [x, y, right, bottom] = view;
    let mut result = vec![];
    for y in
        ((y.floor() as u32 / SIDE) * SIDE..full_h.min(bottom.ceil() as u32)).step_by(SIDE as usize)
    {
        for x in ((x.floor() as u32 / SIDE) * SIDE..full_w.min(right.ceil() as u32))
            .step_by(SIDE as usize)
        {
            result.push(pdf::Clip {
                x,
                y,
                w: SIDE.min(full_w - x),
                h: SIDE.min(full_h - y),
                full_h,
            });
        }
    }
    result
}

pub struct Tile {
    pub image: Arc<RenderImage>,
    text: String,
    boxes: Vec<pdf::Rect>,
    pub annots: Vec<pdf::PdfAnnot>,
}
impl Tile {
    pub fn search_sample(&self) -> String {
        let i = self.boxes.iter().position(|b| b[2] > b[0]).unwrap();
        let r = self.boxes[i];
        assert!(
            self.nearest((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5)
                .is_some()
        );
        assert!(!self.rects(i, i).is_empty());
        self.text
            .split_whitespace()
            .find(|w| w.chars().count() >= 3)
            .unwrap()
            .to_lowercase()
    }
    pub fn new(r: pdf::Raster) -> Self {
        let buf = image::RgbaImage::from_raw(r.width, r.height, r.data).unwrap();
        let image = Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(
            buf
        )]));
        Self {
            image,
            text: r.text,
            boxes: r.boxes,
            annots: r.annots,
        }
    }
    pub(crate) fn text_slice(&self, lo: usize, hi: usize) -> String {
        self.text
            .chars()
            .skip(lo)
            .take(hi.saturating_sub(lo) + 1)
            .collect()
    }
    fn nearest(&self, x: f32, y: f32) -> Option<usize> {
        self.boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| b[2] > b[0])
            .min_by_key(|(_, b)| {
                let dx = x - (b[0] + b[2]) * 0.5;
                let dy = y - (b[1] + b[3]) * 0.5;
                ((dx * dx + dy * dy * 3.) * 1e8) as i64
            })
            .map(|(i, _)| i)
    }
    pub(crate) fn rects(&self, lo: usize, hi: usize) -> Vec<pdf::Rect> {
        let mut rows: Vec<pdf::Rect> = vec![];
        for &b in self.boxes.iter().take(hi + 1).skip(lo) {
            if b[0] >= b[2] || b[1] >= b[3] {
                continue;
            }
            if let Some(r) = rows.last_mut() {
                if b[1] < r[3] && b[3] > r[1] && b[0] - r[2] < 0.04 && b[0] >= r[0] - 0.005 {
                    r[2] = r[2].max(b[2]);
                    r[1] = r[1].min(b[1]);
                    r[3] = r[3].max(b[3]);
                    continue;
                }
            }
            rows.push(b)
        }
        rows
    }
    pub(crate) fn word_range(&self, idx: usize) -> (usize, usize) {
        let chars: Vec<char> = self.text.chars().collect();
        if chars.is_empty() {
            return (0, 0);
        }
        let idx = idx.min(chars.len() - 1);
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        if !is_word(chars[idx]) {
            return (idx, idx);
        }
        let is_cjk = |c: char| ('\u{4e00}'..='\u{9fff}').contains(&c);
        let mut lo = idx;
        let mut hi = idx;
        if is_cjk(chars[idx]) {
            while lo > 0 && is_cjk(chars[lo - 1]) {
                lo -= 1;
            }
            while hi + 1 < chars.len() && is_cjk(chars[hi + 1]) {
                hi += 1;
            }
        } else {
            while lo > 0 && is_word(chars[lo - 1]) && !is_cjk(chars[lo - 1]) {
                lo -= 1;
            }
            while hi + 1 < chars.len() && is_word(chars[hi + 1]) && !is_cjk(chars[hi + 1]) {
                hi += 1;
            }
        }
        (lo, hi)
    }
    pub(crate) fn paragraph_range(&self, idx: usize) -> (usize, usize) {
        let chars: Vec<char> = self.text.chars().collect();
        if chars.is_empty() {
            return (0, 0);
        }
        let idx = idx.min(chars.len() - 1);
        let mut lo = idx;
        while lo > 0 {
            if chars[lo - 1] == '\n' && (lo >= 2 && matches!(chars[lo - 2], '\n' | '\r')) {
                break;
            }
            if let (Some(prev), Some(cur)) = (self.boxes.get(lo - 1), self.boxes.get(lo)) {
                let lh = (cur[3] - cur[1]).max(0.01);
                if cur[1] - prev[3] > lh * 1.8 {
                    break;
                }
            }
            lo -= 1;
        }
        let mut hi = idx;
        while hi + 1 < chars.len() {
            if chars[hi] == '\n' && chars[hi + 1] == '\n' {
                break;
            }
            if let (Some(cur), Some(next)) = (self.boxes.get(hi), self.boxes.get(hi + 1)) {
                let lh = (cur[3] - cur[1]).max(0.01);
                if next[1] - cur[3] > lh * 1.8 {
                    break;
                }
            }
            hi += 1;
        }
        (lo, hi)
    }
}
pub struct View {
    pub anchor: Option<(f32, f32)>,
    pub(crate) fraction: f32,
    pub path: PathBuf,
    pub mode: usize,
    pub page: usize,
    pub jump: bool,
    pub visible: Vec<Key>,
    pub hit: String,
    pub hits: Vec<worker::Hit>,
    pub cursor: usize,
    pub scanning: bool,
    locate: bool,
    pub zoom: f32,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub rev: Arc<AtomicU64>,
    pub search: Arc<AtomicU64>,
    pub width: f32,
    panel_width: f32,
    pub(crate) preferred: Option<f32>,
    pub height: f32,
    pub nav_back: Vec<(usize, f32)>,
    pub nav_forward: Vec<(usize, f32)>,
}
#[derive(Clone, Copy)]
pub struct Pan {
    id: usize,
    button: MouseButton,
    start: Point<Pixels>,
    origin: (f32, f32),
    bar: Option<f32>,
}
fn bar_geometry(width: f32, edge: f32, x: f32) -> (f32, f32, f32) {
    let track = width - 16.;
    let thumb = (track * width / (width + 2. * edge)).clamp(36., track - 1.);
    let factor = 2. * edge / (track - thumb);
    (8. + (x + edge) / factor, thumb, factor)
}
impl View {
    fn fit_width(&self) -> f32 {
        (self.width - 32.).max(90.)
    }
    pub fn page_width(&self) -> f32 {
        let fit = self.fit_width();
        let Some(preferred) = self.preferred else {
            return fit * self.zoom;
        };
        // Manual magnification should reveal more of the page as the panel recedes.
        // Smaller pages first spend the surrounding whitespace, down to a 4px gutter.
        if self.zoom > 1. {
            preferred.max(fit)
        } else if self.zoom == 1. {
            preferred.max(fit).min((self.width - 8.).max(90.))
        } else {
            preferred.min((self.width - 8.).max(90.))
        }
    }
    pub fn relative_zoom(&self) -> f32 {
        self.page_width() / self.fit_width()
    }
    fn resize_pane(&mut self, width: f32, panel: f32) {
        let old = self.page_width();
        let changed = self.width > 0. && (self.width - width).abs() > 0.1;
        if changed {
            if (panel - self.panel_width).abs() > 0.1 {
                let preferred = self.preferred.get_or_insert(old);
                if self.zoom == 1. {
                    *preferred = preferred.max(old);
                }
            } else {
                // Window and split layout changes still use the ordinary fit ratio.
                self.preferred = None;
            }
        }
        let prev = self.width;
        self.panel_width = panel;
        self.width = width;
        if changed && self.anchor.is_none() && !self.jump {
            if (self.page_width() - old).abs() > 0.01 {
                self.anchor = Some((self.x / old, self.fraction));
            } else if old > prev && old > width {
                // Keep the left edge of magnified text still while moving the right boundary.
                self.x += (width - prev) / 2.;
            }
        }
    }
    pub fn position(&self) -> session::Position {
        let (horizontal, vertical) = self
            .anchor
            .unwrap_or((self.x / self.page_width(), self.fraction));
        session::Position {
            mode: self.mode,
            page: self.page,
            zoom: self.zoom,
            preferred: self.preferred,
            horizontal,
            vertical: if self.jump { 0. } else { vertical },
        }
    }

    pub(crate) fn nudge(&mut self, key: &str, fine: bool) -> bool {
        let step = if fine { 2. } else { 10. };
        match key {
            "up" => self.y -= step,
            "down" => self.y += step,
            "left" => self.x -= step,
            "right" => self.x += step,
            _ => return false,
        }
        true
    }
    pub(crate) fn wheel(&mut self, dx: f32, dy: f32, shift: bool) {
        if shift {
            self.x -= if dx != 0. { dx } else { dy }
        } else {
            self.x -= dx;
            self.y -= dy
        }
    }

    pub fn new(path: PathBuf, mode: usize) -> Self {
        Self {
            path,
            mode,
            anchor: None,
            fraction: 0.,
            page: 0,
            jump: false,
            visible: vec![],
            hit: String::new(),
            hits: vec![],
            cursor: 0,
            scanning: false,
            locate: false,
            zoom: 1.,
            x: 0.,
            y: 0.,
            rev: Arc::default(),
            search: Arc::default(),
            width: 0.,
            panel_width: 0.,
            preferred: None,
            height: 0.,
            nav_back: vec![],
            nav_forward: vec![],
        }
    }
    pub fn jump_to_page(&mut self, page: usize) {
        if self.page != page {
            self.nav_back.push((self.page, self.fraction));
            if self.nav_back.len() > 100 {
                self.nav_back.remove(0);
            }
            self.nav_forward.clear();
        }
        self.page = page;
        self.jump = true;
        self.anchor = None;
    }
    pub fn go_back(&mut self) -> bool {
        let Some((page, frac)) = self.nav_back.pop() else {
            return false;
        };
        self.nav_forward.push((self.page, self.fraction));
        self.page = page;
        self.jump = false;
        self.anchor = Some((self.x / self.page_width().max(1.), frac));
        true
    }
    pub fn go_forward(&mut self) -> bool {
        let Some((page, frac)) = self.nav_forward.pop() else {
            return false;
        };
        self.nav_back.push((self.page, self.fraction));
        self.page = page;
        self.jump = false;
        self.anchor = Some((self.x / self.page_width().max(1.), frac));
        true
    }
    pub fn clear_find(&mut self) {
        self.search.fetch_add(1, Ordering::Relaxed);
        self.hit.clear();
        self.hits.clear();
        self.cursor = 0;
        self.scanning = false;
        self.locate = false;
    }
    pub fn show_hit(&mut self, index: usize) {
        if let Some(hit) = self.hits.get(index) {
            if self.page != hit.page {
                self.nav_back.push((self.page, self.fraction));
                if self.nav_back.len() > 100 {
                    self.nav_back.remove(0);
                }
                self.nav_forward.clear();
            }
            self.cursor = index;
            self.jump = self.page != hit.page;
            self.page = hit.page;
            self.anchor = None;
            self.locate = true;
        }
    }
    pub fn cancel(&self) {
        self.rev.fetch_add(1, Ordering::Relaxed);
        self.search.fetch_add(1, Ordering::Relaxed);
    }
    pub fn set_zoom(&mut self, target: f32, x: f32, y: f32) {
        let current = self.relative_zoom().max(0.01);
        self.preferred = None;
        let z = target.clamp(0.25, 8.0);
        let ratio = z / current;
        self.y =
            (self.y + y - 12. - self.page as f32 * 12.) * ratio - y + 12. + self.page as f32 * 12.;
        self.x = (self.x + x - self.width / 2.) * ratio - x + self.width / 2.;
        self.zoom = z;
    }
    pub fn scale(&mut self, factor: f32, x: f32, y: f32) {
        let current = self.relative_zoom();
        self.preferred = None;
        let z = if factor == 0. {
            1.
        } else {
            (current * factor).clamp(0.25_f32.min(current), 8.0_f32.max(current))
        };
        let ratio = z / current;
        self.y =
            (self.y + y - 12. - self.page as f32 * 12.) * ratio - y + 12. + self.page as f32 * 12.;
        self.x = (self.x + x - self.width / 2.) * ratio - x + self.width / 2.;
        self.zoom = z
    }
    pub fn fit_page(&mut self, page_size: pdf::Size) {
        let (pw, ph) = page_size;
        if pw <= 0. || ph <= 0. {
            return;
        }
        let target_h = (self.height - 24.).max(90.);
        let target_w = target_h * pw / ph;
        let z = (target_w / self.fit_width()).clamp(0.25, 8.0);
        self.preferred = None;
        self.zoom = z;
        self.x = 0.;
        self.jump = true;
        self.anchor = None;
    }
    pub fn actual_size(&mut self, page_size: pdf::Size) {
        let (pw, _) = page_size;
        if pw <= 0. {
            return;
        }
        let target_w = pw * (96. / 72.);
        let z = (target_w / self.fit_width()).clamp(0.25, 8.0);
        self.set_zoom(z, self.width / 2., self.height / 2.);
    }
    pub fn sync_from(&mut self, other: &View) {
        self.page = other.page;
        self.zoom = other.zoom;
        self.preferred = None;
        let hx = other.x / other.page_width().max(1.);
        self.anchor = Some((hx, other.fraction));
        self.jump = false;
    }
}
impl Shelf {
    fn start_pan(&mut self, id: usize, e: &MouseDownEvent, bar: Option<f32>) {
        let v = &self.views[&id];
        self.focus = id;
        self.selecting = false;
        self.pan = Some(Pan {
            id,
            button: e.button,
            start: e.position,
            origin: (v.x, v.y),
            bar,
        });
    }
    pub fn move_pan(&mut self, e: &MouseMoveEvent) -> bool {
        let Some(d) = self.pan else { return false };
        if e.pressed_button != Some(d.button)
            || !(self.active == Some(d.id) || self.right == Some(d.id))
        {
            self.pan = None;
            return false;
        }
        let v = self.views.get_mut(&d.id).unwrap();
        let dx = f32::from(e.position.x - d.start.x);
        if let Some(f) = d.bar {
            v.x = d.origin.0 + dx * f
        } else {
            v.x = d.origin.0 - dx;
            v.y = d.origin.1 - f32::from(e.position.y - d.start.y)
        }
        true
    }
    pub fn copy_selection(&mut self, cx: &mut Context<Self>) {
        if let Some((k, a, b)) = &self.selection {
            if let Some(t) = self.tiles.get(k) {
                let content: String = t
                    .text
                    .chars()
                    .skip(*a.min(b))
                    .take(a.abs_diff(*b) + 1)
                    .collect();
                cx.write_to_clipboard(ClipboardItem::new_string(content));
                self.error = "已复制所选文字".into()
            }
        }
    }
    fn search_dir(&mut self, forward: bool, cx: &mut Context<Self>) {
        let raw = self.find.read(cx).content.trim().to_owned();
        let q = if self.find_opts.case_sensitive {
            raw
        } else {
            raw.to_lowercase()
        };
        let Some(v) = self.views.get_mut(&self.focus) else {
            return;
        };
        self.error.clear();
        if q.is_empty() {
            v.clear_find();
            return;
        }
        if q == v.hit {
            if !v.hits.is_empty() {
                let next = if forward {
                    (v.cursor + 1) % v.hits.len()
                } else if v.cursor == 0 {
                    v.hits.len() - 1
                } else {
                    v.cursor - 1
                };
                v.show_hit(next);
            }
            return;
        }
        v.clear_find();
        v.hit = q.clone();
        v.scanning = true;
        let ticket = v.search.load(Ordering::Relaxed);
        if self
            .tx
            .try_send(Job::Find(
                v.path.clone(),
                q,
                self.find_opts,
                v.search.clone(),
                ticket,
            ))
            .is_err()
        {
            v.clear_find();
            self.error = "查找服务不可用".into();
        }
    }
    pub fn search(&mut self, cx: &mut Context<Self>) {
        self.search_dir(true, cx);
    }
    pub fn search_prev(&mut self, cx: &mut Context<Self>) {
        self.search_dir(false, cx);
    }
    pub fn fit_page_focused(&mut self) {
        let Some(v) = self.views.get_mut(&self.focus) else {
            return;
        };
        if let Some(sz) = self.sizes.get(&v.path).and_then(|s| s.get(v.page)).copied() {
            v.fit_page(sz);
            self.maybe_sync_pair(false);
        }
    }
    pub fn actual_size_focused(&mut self) {
        let Some(v) = self.views.get_mut(&self.focus) else {
            return;
        };
        if let Some(sz) = self.sizes.get(&v.path).and_then(|s| s.get(v.page)).copied() {
            v.actual_size(sz);
            self.maybe_sync_pair(false);
        }
    }
    pub fn apply_page_input(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let raw = self.page_input.read(cx).content.trim().to_owned();
        let Ok(page_1) = raw.parse::<usize>() else {
            self.error = "请输入有效页码".into();
            return;
        };
        let Some(v) = self.views.get_mut(&self.focus) else {
            return;
        };
        let total = self.sizes.get(&v.path).map_or(0, Vec::len);
        if total == 0 {
            return;
        }
        let target = page_1.saturating_sub(1).min(total - 1);
        v.jump_to_page(target);
        self.maybe_sync_pair(false);
        self.error.clear();
        self.keyboard.focus(w);
    }
    pub fn apply_zoom_input(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let raw = self
            .zoom_input
            .read(cx)
            .content
            .trim()
            .trim_end_matches('%')
            .trim()
            .to_owned();
        let Ok(pct) = raw.parse::<f32>() else {
            self.error = "请输入 25–800 之间的缩放比例".into();
            return;
        };
        let Some(v) = self.views.get_mut(&self.focus) else {
            return;
        };
        v.set_zoom((pct / 100.).clamp(0.25, 8.0), v.width / 2., v.height / 2.);
        self.maybe_sync_pair(false);
        self.error.clear();
        self.keyboard.focus(w);
    }
    pub fn toggle_current_bookmark(&mut self) {
        let Some(v) = self.views.get(&self.focus) else {
            return;
        };
        let page = v.page;
        let uid = self.papers[self.focus].uid.clone();
        let list = self.history.bookmarks.entry(uid).or_default();
        if let Some(pos) = list.iter().position(|b| b.page == page) {
            list.remove(pos);
            self.error = format!("已取消第 {} 页书签", page + 1);
        } else {
            list.push(session::BookmarkItem {
                page,
                label: format!("第 {} 页", page + 1),
            });
            list.sort_by_key(|b| b.page);
            self.error = format!("已添加第 {} 页书签", page + 1);
        }
    }
    pub fn add_custom_outline_item(&mut self) {
        let Some(v) = self.views.get(&self.focus) else {
            return;
        };
        let page = v.page;
        let uid = self.papers[self.focus].uid.clone();
        let list = self.history.custom_outline.entry(uid).or_default();
        if !list.iter().any(|o| o.page == page) {
            list.push(pdf::OutlineItem {
                title: format!("手动目录 · 第 {} 页", page + 1),
                page,
                level: 0,
            });
            list.sort_by_key(|o| o.page);
            self.error = format!("已将第 {} 页加入目录", page + 1);
        }
    }
    pub fn toggle_pair_compare(&mut self) {
        let Some(id) = self.active else { return };
        if self.pair_view.as_ref().is_some_and(|(pid, _)| *pid == id) {
            if let Some((_, pv)) = self.pair_view.take() {
                pv.cancel();
            }
            self.pair_focused = false;
            self.error = "已退出同篇原译对照".into();
            return;
        }
        let pair_mode = if self.papers[id].path(2).is_some() {
            Some(2)
        } else if self.papers[id].path(1).is_some() {
            Some(1)
        } else {
            None
        };
        let Some(m) = pair_mode else {
            self.error = "当前论文没有纯译文或双语版，无法开启同篇对照".into();
            return;
        };
        let Some(path) = self.papers[id].path(m) else {
            return;
        };
        self.right = None;
        let mut pv = View::new(path.clone(), m);
        if let Some(orig) = self.views.get(&id) {
            pv.sync_from(orig);
        }
        self.pair_view = Some((id, pv));
        self.pair_focused = false;
        self.sync_scroll = true;
        if !self.sizes.contains_key(&path) && self.loading.insert(path.clone()) {
            let _ = self.tx.try_send(Job::Open(path));
        }
        self.error = format!("已开启同篇{}对照（默认同步滚动缩放）", MODES[m]);
    }
    pub fn maybe_sync_pair(&mut self, from_pair: bool) {
        if !self.sync_scroll {
            return;
        }
        let Some((pid, pv)) = &mut self.pair_view else {
            return;
        };
        let Some(orig) = self.views.get_mut(pid) else {
            return;
        };
        if from_pair {
            orig.sync_from(pv);
        } else {
            pv.sync_from(orig);
        }
    }
    pub(super) fn drop_paper(&mut self, drag: usize, target: usize, x: f32, y: f32) {
        if !self.tabs.contains(&drag) || drag == target {
            return;
        }
        let zone = docking::Zone::at(x, y);
        if zone == docking::Zone::Center {
            if self.active == Some(drag) || self.right == Some(drag) {
                std::mem::swap(&mut self.active, &mut self.right);
            } else if self.right == Some(target) {
                self.right = Some(drag)
            } else {
                self.active = Some(drag)
            }
        } else {
            self.stacked = zone.vertical();
            let before = zone.before();
            let (a, b) = if before {
                (drag, target)
            } else {
                (target, drag)
            };
            self.active = Some(a);
            self.right = Some(b);
        }
        self.focus = drag;
        self.selection = None;
        self.error.clear();
    }
    pub fn pane(
        &mut self,
        id: usize,
        left: f32,
        panel_top: f32,
        panel_width: f32,
        width: f32,
        height: f32,
        dpi: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut panel = div()
            .id(("panel", id))
            .relative()
            .w(px(width))
            .h(px(height))
            .overflow_hidden()
            .bg(theme::desk_bg())
            .on_drop(cx.listener(move |s, d: &DragTab, w, cx| {
                let pos = w.mouse_position();
                let x = (f32::from(pos.x) - left) / width;
                let y = (f32::from(pos.y) - panel_top) / height;
                s.ghost = None;
                s.drop_paper(d.0, id, x, y);
                cx.notify()
            }))
            .on_scroll_wheel(cx.listener(move |s, e: &ScrollWheelEvent, _, cx| {
                s.focus = id;
                s.pair_focused = false;
                let d = e.delta.pixel_delta(px(36.));
                let v = s.views.get_mut(&id).unwrap();
                if e.modifiers.control {
                    let f = if d.y > px(0.) { 1.1 } else { 1. / 1.1 };
                    v.scale(
                        f,
                        f32::from(e.position.x) - left,
                        f32::from(e.position.y) - panel_top,
                    )
                } else {
                    v.wheel(f32::from(d.x), f32::from(d.y), e.modifiers.shift)
                }
                s.maybe_sync_pair(false);
                cx.stop_propagation();
                cx.notify()
            }));
        let is_orig_mode = self.views.get(&id).is_some_and(|v| v.mode == 0);
        let cursor = if self.pan.is_some() {
            CursorStyle::ClosedHand
        } else if self.hand {
            CursorStyle::OpenHand
        } else if self.snip_mode || (self.box_mode && is_orig_mode) {
            CursorStyle::Crosshair
        } else {
            CursorStyle::IBeam
        };
        if self.hand {
            panel = panel.cursor(cursor)
        }
        for button in [MouseButton::Left, MouseButton::Middle] {
            panel = panel.on_mouse_down(
                button,
                cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                    s.keyboard.focus(w);
                    s.focus = id;
                    s.pair_focused = false;
                    if e.button == MouseButton::Left && e.click_count == 2 && !s.hand && !e.modifiers.shift {
                        if let Some(v) = s.views.get_mut(&id) {
                            v.scale(0., v.width / 2., v.height / 2.);
                        }
                        s.maybe_sync_pair(false);
                    } else if e.button == MouseButton::Middle || s.hand || e.modifiers.shift {
                        s.start_pan(id, e, None)
                    }
                    cx.notify()
                }),
            )
        }
        let v = self.views.get_mut(&id).unwrap();
        v.resize_pane(width, panel_width);
        let w = v.page_width();
        let edge = if w > width {
            (w - width) / 2. + 12.
        } else {
            0.
        };
        let height = if edge > 0. { height - 18. } else { height };
        v.height = height;
        let Some(sizes) = self.sizes.get(&v.path) else {
            return panel.child(muted("正在读取文档…")).into_any_element();
        };
        v.page = v.page.min(sizes.len() - 1);
        let h = |i: usize| w * sizes[i].1 / sizes[i].0;
        let y_at = |idx: usize| (0..idx).map(|i| h(i) + 12.).sum::<f32>();
        if let Some((x, y)) = v.anchor.take() {
            v.x = x * w;
            v.y = y_at(v.page) + y * h(v.page)
        }
        if v.jump {
            v.y = y_at(v.page);
            v.jump = false
        }
        if v.locate {
            let hit = v.hits[v.cursor];
            if let Some((_, t)) = self
                .tiles
                .iter()
                .find(|(k, _)| k.path == v.path && k.index == hit.page && k.clip.is_none())
            {
                if let Some(r) = t.rects(hit.first, hit.last).first() {
                    v.y = y_at(hit.page) + h(hit.page) * r[1] - height * 0.27;
                    v.x = ((r[0] + r[2]) * 0.5 - 0.5) * w;
                }
                v.locate = false;
            } else {
                v.y = y_at(hit.page)
            }
        }
        v.y = v.y.clamp(0., (y_at(sizes.len()) + 12. - height).max(0.));
        v.x = v.x.clamp(-edge, edge);
        let x = (width - w) / 2. - v.x;
        let mut y = 12. - v.y;
        let mut now = vec![];
        let mut pages = vec![];
        for i in 0..sizes.len() {
            let ph = h(i);
            if y <= height * 0.32 {
                v.page = i
            }
            if y + ph > 0. && y < height {
                let full_w = (w * dpi).round().max(1.) as u32;
                let full_h = (ph * dpi).round().max(1.) as u32;
                let preview = pdf::preview_width(full_w, sizes[i].1 / sizes[i].0);
                let k = Key {
                    path: v.path.clone(),
                    index: i,
                    width: preview,
                    clip: None,
                };
                now.push(k.clone());
                let mut detail = vec![];
                if preview < full_w {
                    for c in clips(
                        full_w,
                        full_h,
                        [-x * dpi, -y * dpi, (width - x) * dpi, (height - y) * dpi],
                    ) {
                        let part = Key {
                            width: full_w,
                            clip: Some(c),
                            ..k.clone()
                        };
                        now.push(part.clone());
                        detail.push((part, c))
                    }
                }
                pages.push((k, y, ph, detail))
            }
            y += ph + 12.;
            if y >= height {
                break;
            }
        }
        v.fraction = (v.y - y_at(v.page)) / h(v.page);
        if now != v.visible {
            v.rev.fetch_add(1, Ordering::Relaxed);
            for k in &v.visible {
                self.pending.remove(k);
            }
            v.visible = now
        }
        for k in &v.visible {
            if !self.tiles.contains_key(k)
                && !self.failed.contains(&v.path)
                && self.pending.insert(k.clone())
            {
                let _ = self.tx.try_send(Job::Paint(
                    k.clone(),
                    v.rev.clone(),
                    v.rev.load(Ordering::Relaxed),
                ));
            }
        }
        let mut sel_bar_anchor: Option<(f32, f32)> = None;
        let mut hover_tip: Option<(f32, f32, String, String)> = None;
        let v_mode = v.mode;
        let v_path = v.path.clone();
        for (k, top, ph, detail) in pages {
            let page_idx = k.index;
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
            if let Some((key, t)) = self.tiles.get_key_value(&k).or_else(|| {
                self.tiles.iter().find(|(other, _)| {
                    other.clip.is_none() && other.path == k.path && other.index == k.index
                })
            }) {
                let select_key = key.clone();
                let move_key = key.clone();
                let local = move |p: Point<Pixels>| {
                    (
                        (f32::from(p.x) - left - x) / w,
                        (f32::from(p.y) - panel_top - top) / ph,
                    )
                };
                page = page
                    .child(img(t.image.clone()).size_full().object_fit(ObjectFit::Fill))
                    .children(detail.into_iter().filter_map(|(key, c)| {
                        let tile = self.tiles.get(&key)?;
                        Some(
                            img(tile.image.clone())
                                .absolute()
                                .left(px(c.x as f32 / dpi))
                                .top(px(c.y as f32 / dpi))
                                .w(px(c.w as f32 / dpi))
                                .h(px(c.h as f32 / dpi))
                                .object_fit(ObjectFit::Fill),
                        )
                    }))
                    .cursor(cursor)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                            if s.hand || e.modifiers.shift {
                                return;
                            }
                            cx.stop_propagation();
                            s.keyboard.focus(w);
                            s.focus = id;
                            s.pair_focused = false;
                            s.flash_rect = None;
                            let (lx, ly) = local(e.position);
                            if s.snip_mode
                                || (s.box_mode && s.views.get(&id).is_some_and(|v| v.mode == 0))
                            {
                                s.selection = None;
                                s.selecting = false;
                                s.translate.word_card = None;
                                s.box_drag = Some((page_idx, [lx, ly], [lx, ly]));
                                cx.notify();
                                return;
                            }
                            s.selection = None;
                            s.translate.word_card = None;
                            if let Some(t) = s.tiles.get(&select_key) {
                                if let Some(i) = t.nearest(lx, ly) {
                                    if e.click_count >= 3 {
                                        let (lo, hi) = t.paragraph_range(i);
                                        s.selection = Some((select_key.clone(), lo, hi));
                                        s.selecting = false;
                                        s.refresh_word_card();
                                        s.maybe_auto_translate_offline_selection(cx);
                                    } else if e.click_count == 2 {
                                        let (lo, hi) = t.word_range(i);
                                        s.selection = Some((select_key.clone(), lo, hi));
                                        s.selecting = false;
                                        s.refresh_word_card();
                                        s.maybe_auto_translate_offline_selection(cx);
                                    } else {
                                        s.selection = Some((select_key.clone(), i, i));
                                        s.selecting = true;
                                    }
                                }
                            }
                            cx.notify()
                        }),
                    )
                    .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                        if e.pressed_button != Some(MouseButton::Left) {
                            return;
                        }
                        let (lx, ly) = local(e.position);
                        if let Some((bp, _, end)) = &mut s.box_drag {
                            if *bp == page_idx {
                                *end = [lx.clamp(0., 1.), ly.clamp(0., 1.)];
                                cx.notify();
                                return;
                            }
                        }
                        if !s.selecting {
                            return;
                        }
                        if let Some((k, _, end)) = &mut s.selection {
                            if *k == move_key {
                                if let Some(j) = s.tiles.get(k).and_then(|t| t.nearest(lx, ly)) {
                                    *end = j;
                                    cx.notify()
                                }
                            }
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| {
                            if s.selecting {
                                s.selecting = false;
                                s.refresh_word_card();
                                s.maybe_auto_translate_offline_selection(cx);
                                cx.notify();
                            }
                            if let Some((bp, p0, p1)) = s.box_drag.take() {
                                if bp == page_idx {
                                    let rect = [p0[0], p0[1], p1[0], p1[1]];
                                    if s.snip_mode {
                                        s.snip_mode = false;
                                        if (rect[2] - rect[0]).abs() > 0.01
                                            && (rect[3] - rect[1]).abs() > 0.01
                                        {
                                            if let Some(v) = s.views.get(&id) {
                                                let _ = s.tx.try_send(Job::CaptureRegion(
                                                    v.path.clone(),
                                                    bp,
                                                    rect,
                                                    v.mode,
                                                    id,
                                                ));
                                                s.error = "正在截取 PDF 区域并插入笔记…".into();
                                            }
                                        }
                                    } else {
                                        s.create_box_annot(bp, rect);
                                    }
                                    cx.notify();
                                }
                            }
                        }),
                    );
                let mut rects = vec![];
                let start = v.hits.partition_point(|m| m.page < k.index);
                let end = v.hits.partition_point(|m| m.page <= k.index);
                for index in start..end {
                    let m = v.hits[index];
                    if index - start >= 100 && index != v.cursor {
                        continue;
                    }
                    let color = if index == v.cursor {
                        0xff84158a
                    } else {
                        0xf7ce154a
                    };
                    rects.extend(t.rects(m.first, m.last).into_iter().map(|r| (r, color)));
                }
                if let Some((fp, frects)) = &self.flash_rect {
                    if *fp == page_idx {
                        rects.extend(frects.iter().copied().map(|r| (r, 0x205ad145)));
                    }
                }
                if let Some((sk, a, b)) = &self.selection {
                    if sk == key && a != b {
                        let srects = t.rects(*a.min(b), *a.max(b));
                        if !self.selecting && id == self.focus {
                            if let Some(first_r) = srects.first() {
                                sel_bar_anchor = Some((x + w * first_r[0], top + ph * first_r[1]));
                            }
                        }
                        rects.extend(srects.into_iter().map(|r| (r, 0x4189ff60)));
                    }
                }
                for (r, color) in rects {
                    page = page.child(
                        div()
                            .absolute()
                            .left(px(w * r[0]))
                            .top(px(ph * r[1]))
                            .w(px(w * (r[2] - r[0])))
                            .h(px(ph * (r[3] - r[1])))
                            .bg(rgba(color)),
                    )
                }
                if let Some((bp, p0, p1)) = self.box_drag {
                    if bp == page_idx {
                        let bx0 = p0[0].min(p1[0]);
                        let by0 = p0[1].min(p1[1]);
                        let bw = (p0[0] - p1[0]).abs();
                        let bh = (p0[1] - p1[1]).abs();
                        page = page.child(
                            div()
                                .absolute()
                                .left(px(w * bx0))
                                .top(px(ph * by0))
                                .w(px(w * bw))
                                .h(px(ph * bh))
                                .border_2()
                                .border_color(theme::color(ACC))
                                .bg(rgba(0x205ad122)),
                        );
                    }
                }
                for annot in &t.annots {
                    let r = annot.rect;
                    if r[2] <= r[0] || r[3] <= r[1] {
                        continue;
                    }
                    let a_idx = annot.index;
                    let a_path = v_path.clone();
                    let a_path_h = v_path.clone();
                    let a_text = annot.contents.clone();
                    let is_hovered =
                        self.hover_annot.as_ref() == Some(&(v_path.clone(), page_idx, a_idx));
                    if is_hovered {
                        hover_tip = Some((
                            x + w * r[0],
                            top + ph * r[1],
                            pdf::AnnotKind::label_from_subtype(annot.subtype).into(),
                            if annot.contents.is_empty() {
                                "（双击可添加或编辑批注内容）".into()
                            } else {
                                annot.contents.clone()
                            },
                        ));
                    }
                    page = page.child(
                        div()
                            .id(("annot-hit", (page_idx << 16) ^ a_idx))
                            .absolute()
                            .left(px(w * r[0]))
                            .top(px(ph * r[1]))
                            .w(px((w * (r[2] - r[0])).max(10.)))
                            .h(px((ph * (r[3] - r[1])).max(10.)))
                            .cursor_pointer()
                            .on_hover(cx.listener(move |s, hovered: &bool, _, cx| {
                                let target = (a_path_h.clone(), page_idx, a_idx);
                                if *hovered {
                                    s.hover_annot = Some(target);
                                } else if s.hover_annot.as_ref() == Some(&target) {
                                    s.hover_annot = None;
                                }
                                cx.notify();
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |s, e: &MouseDownEvent, win, cx| {
                                    if s.hand || s.box_mode || s.snip_mode || e.modifiers.shift {
                                        return;
                                    }
                                    cx.stop_propagation();
                                    s.focus = id;
                                    s.selected_annot = Some((a_path.clone(), page_idx, a_idx));
                                    s.notes = true;
                                    s.notes_tab = 0;
                                    if e.click_count >= 2 && v_mode == 0 {
                                        s.begin_edit_annot(
                                            a_path.clone(),
                                            page_idx,
                                            a_idx,
                                            &a_text,
                                            win,
                                            cx,
                                        );
                                    }
                                    cx.notify();
                                }),
                            ),
                    );
                }
            } else {
                page = page.child(muted(format!("  第 {} 页", k.index + 1)))
            }
            panel = panel.child(page)
        }
        if let Some((hx, hy, kind, tip)) = hover_tip {
            panel = panel.child(
                col()
                    .absolute()
                    .left(px(hx.clamp(8., (width - 260.).max(8.))))
                    .top(px((hy - 56.).max(8.)))
                    .max_w(px(250.))
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(theme::surface())
                    .border_1()
                    .border_color(theme::color(LINE))
                    .shadow_lg()
                    .child(muted(kind))
                    .child(div().text_size(theme::font(-1.)).child(short(&tip, 120))),
            );
        }
        let v_x = v.x;
        if let Some((sx, sy)) = sel_bar_anchor {
            let bar_max_w = if v_mode == 0 {
                (width - 16.).clamp(200., 456.)
            } else {
                (width - 16.).clamp(180., 240.)
            };
            let single_row = v_mode != 0 || bar_max_w >= 400.;
            let bar_est_h = if single_row { 34. } else { 64. };
            let bar_left = sx.clamp(8., (width - bar_max_w - 8.).max(8.));
            let bar_top = (sy - bar_est_h - 6.).max(8.);
            let mut bar = row()
                .id("sel-toolbar")
                .absolute()
                .left(px(bar_left))
                .top(px(bar_top))
                .max_w(px(bar_max_w))
                .flex_wrap()
                .items_center()
                .px_2()
                .py(px(4.))
                .gap(px(4.))
                .when(single_row, |d| d.rounded_full())
                .when(!single_row, |d| d.rounded_lg())
                .bg(theme::surface())
                .border_1()
                .border_color(theme::color(LINE))
                .shadow_md()
                .occlude();
            if v_mode == 0 {
                let mut dots = row().items_center().gap(px(3.));
                for (ci, (cname, rgba_c, hex_c)) in annot::COLORS.into_iter().enumerate() {
                    let is_active = self.annot_color == ci;
                    let tip = cname.to_owned();
                    dots = dots.child(
                        row()
                            .id(("sel-hl-color", ci))
                            .w(px(20.))
                            .h(px(20.))
                            .justify_center()
                            .items_center()
                            .rounded_full()
                            .cursor_pointer()
                            .when(is_active, |d| {
                                d.bg(theme::color(SOFT))
                                    .border_1()
                                    .border_color(theme::color(ACC))
                            })
                            .hover(|d| d.bg(theme::color(SOFT)))
                            .tooltip(move |_, cx| {
                                cx.new(|_| list::TitleTooltip(tip.clone())).into()
                            })
                            .child(
                                div()
                                    .w(px(13.))
                                    .h(px(13.))
                                    .rounded_full()
                                    .bg(rgb(hex_c))
                                    .border_1()
                                    .border_color(theme::color(LINE)),
                            )
                            .on_click(cx.listener(move |s, _, win, cx| {
                                cx.stop_propagation();
                                s.annot_color = ci;
                                s.create_text_annot(
                                    pdf::AnnotKind::Highlight,
                                    rgba_c,
                                    String::new(),
                                    false,
                                    win,
                                    cx,
                                );
                                cx.notify();
                            })),
                    );
                }
                let cur_rgba = annot::COLORS[self.annot_color.min(annot::COLORS.len() - 1)].1;
                bar = bar
                    .child(dots)
                    .child(div().w(px(1.)).h(px(14.)).mx(px(2.)).bg(theme::color(LINE)))
                    .child(
                        row()
                            .id("sel-ul")
                            .px(px(6.))
                            .h(px(24.))
                            .rounded_md()
                            .cursor_pointer()
                            .text_size(theme::font(-1.5))
                            .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                            .child("下划")
                            .on_click(cx.listener(move |s, _, win, cx| {
                                cx.stop_propagation();
                                s.create_text_annot(
                                    pdf::AnnotKind::Underline,
                                    cur_rgba,
                                    String::new(),
                                    false,
                                    win,
                                    cx,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        row()
                            .id("sel-so")
                            .px(px(6.))
                            .h(px(24.))
                            .rounded_md()
                            .cursor_pointer()
                            .text_size(theme::font(-1.5))
                            .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                            .child("删除")
                            .on_click(cx.listener(move |s, _, win, cx| {
                                cx.stop_propagation();
                                s.create_text_annot(
                                    pdf::AnnotKind::Strikeout,
                                    cur_rgba,
                                    String::new(),
                                    false,
                                    win,
                                    cx,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        row()
                            .id("sel-note")
                            .px(px(6.))
                            .h(px(24.))
                            .rounded_md()
                            .cursor_pointer()
                            .text_size(theme::font(-1.5))
                            .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                            .child("批注")
                            .on_click(cx.listener(move |s, _, win, cx| {
                                cx.stop_propagation();
                                s.create_text_annot(
                                    pdf::AnnotKind::Highlight,
                                    cur_rgba,
                                    String::new(),
                                    true,
                                    win,
                                    cx,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        row()
                            .h(px(24.))
                            .rounded_md()
                            .border_1()
                            .border_color(if self.excerpt_section_menu {
                                theme::color(ACC)
                            } else {
                                theme::color(LINE)
                            })
                            .bg(if self.excerpt_section_menu {
                                theme::color(SOFT)
                            } else {
                                theme::surface()
                            })
                            .child(
                                row()
                                    .id("sel-excerpt")
                                    .px(px(6.))
                                    .h_full()
                                    .cursor_pointer()
                                    .text_size(theme::font(-1.5))
                                    .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                                    .child("摘录")
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        cx.stop_propagation();
                                        s.create_excerpt_from_selection_to(
                                            annot::ExcerptTarget::CursorOrLastEdit,
                                            cx,
                                        );
                                        cx.notify();
                                    })),
                            )
                            .child(div().w(px(1.)).h(px(12.)).bg(theme::color(LINE)))
                            .child(
                                row()
                                    .id("sel-excerpt-drop")
                                    .px(px(5.))
                                    .h_full()
                                    .cursor_pointer()
                                    .text_size(theme::font(-2.))
                                    .text_color(theme::color(SUB))
                                    .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                                    .child("▾")
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        cx.stop_propagation();
                                        s.excerpt_section_menu = !s.excerpt_section_menu;
                                        cx.notify();
                                    })),
                            ),
                    );
            } else {
                bar = bar.child(muted("译文仅复制").px_1());
            }
            bar = bar
                .child(
                    row()
                        .id("sel-translate")
                        .px(px(7.))
                        .h(px(24.))
                        .rounded_md()
                        .cursor_pointer()
                        .text_size(theme::font(-1.5))
                        .text_color(theme::color(ACC))
                        .bg(theme::color(SOFT))
                        .hover(|d| d.bg(theme::color(0xdbe7ff)))
                        .child("翻译")
                        .on_click(cx.listener(|s, _, _, cx| {
                            cx.stop_propagation();
                            s.excerpt_section_menu = false;
                            s.trigger_selection_translate(cx);
                            cx.notify();
                        })),
                )
                .child(
                    row()
                        .id("sel-copy")
                        .px(px(6.))
                        .h(px(24.))
                        .rounded_md()
                        .cursor_pointer()
                        .text_size(theme::font(-1.5))
                        .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                        .child("复制")
                        .on_click(cx.listener(|s, _, _, cx| {
                            cx.stop_propagation();
                            s.copy_selection(cx);
                            s.selection = None;
                            s.excerpt_section_menu = false;
                            s.translate.word_card = None;
                            cx.notify();
                        })),
                );
            panel = panel.child(bar);
            if self.excerpt_section_menu && v_mode == 0 {
                let (default_hint, sections) = self.current_note_excerpt_targets();
                let menu_w = 276.;
                let menu_left = (bar_left + 80.).clamp(8., (width - menu_w - 8.).max(8.));
                let menu_top = (bar_top + bar_est_h + 6.).min((height - 340.).max(8.));
                let mut menu = col()
                    .id("sel-excerpt-menu")
                    .absolute()
                    .left(px(menu_left))
                    .top(px(menu_top))
                    .w(px(menu_w))
                    .max_h(px(340.))
                    .overflow_y_scroll()
                    .p_1p5()
                    .gap(px(2.))
                    .rounded_lg()
                    .bg(theme::surface())
                    .border_1()
                    .border_color(theme::color(LINE))
                    .shadow_lg()
                    .occlude()
                    .child(
                        div()
                            .px_2()
                            .py(px(3.))
                            .text_size(theme::font(-2.5))
                            .text_color(theme::color(SUB))
                            .child("选择摘录写入位置"),
                    )
                    .child(
                        row()
                            .id("sel-ex-default")
                            .px_2()
                            .py(px(5.))
                            .rounded_md()
                            .cursor_pointer()
                            .items_center()
                            .gap_1p5()
                            .bg(theme::color(SOFT))
                            .hover(|d| d.bg(theme::color(0xdbe7ff)))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(theme::font(-1.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::color(ACC))
                                    .child("上次编辑位置（默认）"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_right()
                                    .text_size(theme::font(-2.5))
                                    .text_color(theme::color(SUB))
                                    .child(default_hint),
                            )
                            .on_click(cx.listener(|s, _, _, cx| {
                                cx.stop_propagation();
                                s.create_excerpt_from_selection_to(
                                    annot::ExcerptTarget::CursorOrLastEdit,
                                    cx,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        row()
                            .id("sel-ex-bilingual")
                            .px_2()
                            .py(px(5.))
                            .rounded_md()
                            .cursor_pointer()
                            .items_center()
                            .gap_1p5()
                            .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(theme::font(-1.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::color(ACC))
                                    .child("中英双语摘录（附译文）"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_right()
                                    .text_size(theme::font(-2.5))
                                    .text_color(theme::color(SUB))
                                    .child("原文 + 译文"),
                            )
                            .on_click(cx.listener(|s, _, _, cx| {
                                cx.stop_propagation();
                                s.create_bilingual_excerpt_from_selection(
                                    annot::ExcerptTarget::CursorOrLastEdit,
                                    cx,
                                );
                                cx.notify();
                            })),
                    )
                    .child({
                        let topic_label = self
                            .papers
                            .get(self.focus)
                            .and_then(|p| p.topics.first().cloned())
                            .or_else(|| {
                                (!self.topic_note.topic_name.is_empty())
                                    .then(|| self.topic_note.topic_name.clone())
                            })
                            .unwrap_or_else(|| "未分类文献".into());
                        row()
                            .id("sel-ex-topic")
                            .px_2()
                            .py(px(5.))
                            .rounded_md()
                            .cursor_pointer()
                            .items_center()
                            .gap_1p5()
                            .hover(|d| d.bg(theme::color(SOFT)))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(theme::font(-1.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(0x7c54b8))
                                    .child("摘录到专题综述"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_right()
                                    .text_size(theme::font(-2.5))
                                    .text_color(theme::color(SUB))
                                    .child(format!("# {topic_label}")),
                            )
                            .on_click(cx.listener(|s, _, _, cx| {
                                cx.stop_propagation();
                                s.create_excerpt_to_topic_from_selection(cx);
                                cx.notify();
                            }))
                    })
                    .child(div().h(px(1.)).my(px(2.)).bg(theme::color(LINE)));
                for (si, sec) in sections.into_iter().enumerate() {
                    let sec_click = sec.clone();
                    menu = menu.child(
                        row()
                            .id(("sel-ex-sec", si))
                            .px_2()
                            .py(px(5.))
                            .rounded_md()
                            .cursor_pointer()
                            .items_center()
                            .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                            .child(
                                div()
                                    .text_size(theme::font(-1.5))
                                    .child(format!("§ {sec}")),
                            )
                            .on_click(cx.listener(move |s, _, _, cx| {
                                cx.stop_propagation();
                                s.create_excerpt_from_selection_to(
                                    annot::ExcerptTarget::Section(sec_click.clone()),
                                    cx,
                                );
                                cx.notify();
                            })),
                    );
                }
                panel = panel.child(menu);
            }
            let wc_left = bar_left.clamp(8., (width - 312.).max(8.));
            let wc_top = (sy + 26.).min((height - 190.).max(8.));
            if let Some(wc) = self.word_card_popover(wc_left, wc_top, cx) {
                panel = panel.child(wc);
            }
        }
        if edge > 0. && width > 60. {
            let (offset, thumb, factor) = bar_geometry(width, edge, v_x);
            let bar = div()
                .id(("h-scroll", id))
                .absolute()
                .bottom_0()
                .left_0()
                .w_full()
                .h(px(18.))
                .bg(theme::desk_bg())
                .block_mouse_except_scroll()
                // The track occludes the page, so it must also handle drag and release.
                .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                    if s.move_pan(e) {
                        cx.notify()
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|s, _, _, cx| {
                        s.pan = None;
                        s.selecting = false;
                        cx.notify()
                    }),
                )
                .on_mouse_up(
                    MouseButton::Middle,
                    cx.listener(|s, _, _, cx| {
                        s.pan = None;
                        cx.notify()
                    }),
                )
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseDownEvent, win, cx| {
                        cx.stop_propagation();
                        s.keyboard.focus(win);
                        let x = f32::from(e.position.x) - left;
                        if x < offset || x > offset + thumb {
                            s.views.get_mut(&id).unwrap().x =
                                ((x - 8. - thumb / 2.) * factor - edge).clamp(-edge, edge)
                        }
                        s.start_pan(id, e, Some(factor));
                        cx.notify()
                    }),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(offset))
                        .top(px(4.))
                        .w(px(thumb))
                        .h(px(10.))
                        .rounded_full()
                        .bg(theme::color(0x8295ae))
                        .hover(|d| d.bg(theme::color(ACC))),
                );
            panel = panel.child(bar)
        }
        panel.into_any_element()
    }
}
#[cfg(test)]
mod tests {
    use super::{Ordering, View};
    #[test]
    fn sidebar_consumes_whitespace_first() {
        let mut v = View::new("sample".into(), 0);
        v.resize_pane(1032., 270.);
        v.scale(0.8, 500., 300.);
        v.y = 123.;
        v.resize_pane(907., 395.);
        assert_eq!(v.page_width(), 800.);
        assert_eq!(v.y, 123.);
        assert!(v.anchor.is_none());
        v.resize_pane(780., 522.);
        assert_eq!(v.page_width(), 772.);
        v.resize_pane(1032., 270.);
        assert_eq!(v.page_width(), 800.);
    }
    #[test]
    fn sidebar_reveals_magnified_content() {
        let mut v = View::new("sample".into(), 0);
        v.resize_pane(832., 470.);
        v.scale(1.25, 416., 200.);
        let x_left = (v.width - v.page_width()) / 2. - v.x;
        v.resize_pane(932., 370.);
        assert_eq!((v.width - v.page_width()) / 2. - v.x, x_left);
        let mut restored = View::new("sample".into(), 0);
        v.position().apply(&mut restored);
        restored.resize_pane(932., 370.);
        assert_eq!(restored.page_width(), v.page_width());
        assert_eq!(v.page_width(), 1000.);
        v.resize_pane(1032., 270.);
        assert_eq!(v.page_width(), 1000.);
        v.scale(0., 516., 200.);
        assert_eq!(v.relative_zoom(), 1.);
        v.resize_pane(1012., 290.);
        assert_eq!(v.page_width(), 1000.);
        v.resize_pane(960., 342.);
        assert_eq!(v.page_width(), 952.);
        v.resize_pane(500., 342.);
        assert_eq!(v.page_width(), 468.);
    }
    #[test]
    fn arrow_steps() {
        let mut v = View::new("sample".into(), 0);
        v.zoom = 4.;
        for (key, expected) in [
            ("right", (10., 0.)),
            ("down", (10., 10.)),
            ("left", (0., 10.)),
            ("up", (0., 0.)),
        ] {
            assert!(v.nudge(key, false));
            assert_eq!((v.x, v.y), expected);
        }
        assert!(v.nudge("right", true));
        assert!(v.nudge("down", true));
        assert_eq!((v.x, v.y), (2., 2.));
        assert!(!v.nudge("enter", false));
    }
    #[test]
    fn shift_wheel_axes() {
        let mut v = View::new("sample".into(), 0);
        v.wheel(-108., 0., true);
        assert_eq!((v.x, v.y), (108., 0.));
        v.wheel(0., 108., true);
        assert_eq!((v.x, v.y), (0., 0.));
        v.wheel(0., -108., false);
        assert_eq!((v.x, v.y), (0., 108.));
    }
    #[test]
    fn track_endpoints() {
        for (width, edge) in [(1024., 1600.), (240., 32.), (940., 1.)] {
            let (a, t, f) = super::bar_geometry(width, edge, -edge);
            let (b, _, _) = super::bar_geometry(width, edge, edge);
            assert_eq!(a, 8.);
            assert!((b + t + 8. - width).abs() < 0.01);
            assert!(((b - a) * f - 2. * edge).abs() < 0.01);
        }
    }
    #[test]
    fn anchor_and_zoom_limits() {
        let mut v = View::new("test".into(), 0);
        v.width = 800.;
        v.y = 90.;
        v.x = 0.;
        v.scale(1.5, 500., 300.);
        assert_eq!(v.x, 50.);
        assert_eq!(v.y, 279.);
        v.scale(1000., 500., 300.);
        assert_eq!(v.zoom, 8.);
        v.scale(0.01, 500., 300.);
        assert_eq!(v.zoom, 0.25);
        v.scale(0., 500., 300.);
        assert_eq!(v.zoom, 1.);
    }
    #[test]
    fn fit_page_actual_size_history_and_pair_sync() {
        let mut v = View::new("orig.pdf".into(), 0);
        v.width = 800.;
        v.height = 600.;
        v.fit_page((612., 792.));
        assert!(v.zoom > 0.25 && v.zoom < 1.0);
        v.actual_size((612., 792.));
        assert!((v.page_width() - 816.).abs() < 1.0);

        v.jump_to_page(4);
        assert_eq!(v.page, 4);
        assert!(v.go_back());
        assert_eq!(v.page, 0);
        assert!(v.go_forward());
        assert_eq!(v.page, 4);

        let mut pair = View::new("mono.pdf".into(), 2);
        pair.sync_from(&v);
        assert_eq!(pair.page, 4);
        assert_eq!(pair.zoom, v.zoom);
    }
    #[test]
    fn stale_work() {
        let v = View::new("test".into(), 1);
        v.cancel();
        assert_eq!(v.search.load(Ordering::Relaxed), 1);
        assert_eq!(v.rev.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn clipped_grid() {
        let parts = super::clips(6090, 4060, [450., 620., 2012.5, 1445.]);
        assert_eq!(parts.len(), 4);
        let edge = super::clips(6090, 4060, [5900., 3900., 7200., 4900.]);
        assert_eq!(edge.len(), 1);
        assert_eq!(edge[0].w, 970);
        assert_eq!(edge[0].h, 988);
    }
}
