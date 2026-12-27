use super::*;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    Tab,
    Row,
}

#[derive(Clone, Copy, Debug)]
pub struct Menu {
    pub kind: MenuKind,
    pub id: usize,
    pub x: f32,
    pub y: f32,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Pin,
    Lock,
    Reveal,
    CopyTitle,
    Right,
    Bottom,
    Close,
    Others,
    After,
    Restore,
    OpenOriginal,
    OpenDual,
    OpenMono,
    TranslatePaper,
    CompareChosen,
    OpenExternal,
    OpenObsidian,
    RevealFile,
    CopyRowTitle,
    CopyLink,
    RemoveFromBranch,
    ReconnectFile,
    MoveToTrash,
}
use self::Action::*;

fn strip_verbatim(path: &Path) -> String {
    let raw = path.to_string_lossy();
    raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_owned()
}

pub(super) fn file_uri(path: &Path) -> String {
    let clean = strip_verbatim(path).replace('\\', "/");
    let mut encoded = String::with_capacity(clean.len() + 16);
    if clean.starts_with('/') {
        encoded.push_str("file://");
    } else {
        encoded.push_str("file:///");
    }
    for ch in clean.chars() {
        match ch {
            ' ' | '%' | '#' | '?' | '[' | ']' | '"' | '<' | '>' | '{' | '}' | '|' | '^' | '`' => {
                let mut buf = [0u8; 4];
                for b in ch.encode_utf8(&mut buf).bytes() {
                    encoded.push_str(&format!("%{b:02X}"));
                }
            }
            _ => encoded.push(ch),
        }
    }
    encoded
}

pub(super) fn menu_origin(
    x: f32,
    y: f32,
    menu_w: f32,
    menu_h: f32,
    win_w: f32,
    win_h: f32,
) -> (f32, f32) {
    let left = x.min((win_w - menu_w - 8.).max(8.)).max(8.);
    let top = if y + menu_h + 8. > win_h && y >= menu_h + 8. {
        y - menu_h
    } else {
        y.min((win_h - menu_h - 8.).max(8.))
    }
    .max(8.);
    (left, top)
}

pub(crate) fn reveal_in_explorer(path: &Path) -> bool {
    let file = strip_verbatim(path);
    std::process::Command::new("explorer.exe")
        .arg("/select,")
        .arg(file)
        .spawn()
        .is_ok()
}

#[cfg(windows)]
pub(super) fn open_uri(target: &str) -> bool {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show_cmd: i32,
        ) -> isize;
    }
    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let file: Vec<u16> = target
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let res = unsafe {
        ShellExecuteW(
            0,
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            5,
        )
    };
    res > 32
}

#[cfg(not(windows))]
pub(super) fn open_uri(target: &str) -> bool {
    std::process::Command::new("xdg-open")
        .arg(target)
        .spawn()
        .is_ok()
}

fn open_external(path: &Path) -> bool {
    open_uri(&strip_verbatim(path))
}

impl Shelf {
    pub(super) fn open_tab_menu(&mut self, id: usize, pos: Point<Pixels>, w: &mut Window) {
        self.status_popup = None;
        self.keyboard.focus(w);
        self.menu = Some(Menu {
            kind: MenuKind::Tab,
            id,
            x: pos.x.into(),
            y: pos.y.into(),
            index: 0,
        });
    }
    pub(super) fn open_row_menu(&mut self, id: usize, pos: Point<Pixels>, w: &mut Window) {
        self.status_popup = None;
        self.keyboard.focus(w);
        if self.list.chosen.len() <= 1 {
            self.list.chosen.clear();
            self.list.chosen.insert(id);
            self.list.anchor = Some(id);
        }
        self.selected = Some(id);
        self.error.clear();
        self.menu = Some(Menu {
            kind: MenuKind::Row,
            id,
            x: pos.x.into(),
            y: pos.y.into(),
            index: 0,
        });
    }
    fn actions(&self, kind: MenuKind, id: usize) -> Vec<(Action, String, &'static str)> {
        match kind {
            MenuKind::Tab => {
                let mut a = vec![
                    (
                        Pin,
                        if self.pins.contains(&id) {
                            "取消置顶"
                        } else {
                            "置顶标签"
                        }
                        .to_owned(),
                        "",
                    ),
                    (
                        Lock,
                        if self.locks.contains(&id) {
                            "解锁标签"
                        } else {
                            "锁定标签"
                        }
                        .to_owned(),
                        "",
                    ),
                    (Reveal, "在资源管理器中显示".to_owned(), ""),
                    (CopyTitle, "复制论文标题".to_owned(), ""),
                ];
                if self.active.is_some() && self.tabs.len() > 1 {
                    a.extend([
                        (Right, "在右侧打开".to_owned(), ""),
                        (Bottom, "在下方打开".to_owned(), ""),
                    ]);
                }
                if !self.locks.contains(&id) {
                    a.push((Close, "关闭标签".to_owned(), "Ctrl + W"))
                }
                if !self.bulk_ids(id, false).is_empty() {
                    a.push((Others, "关闭其他标签".to_owned(), ""))
                }
                if !self.bulk_ids(id, true).is_empty() {
                    a.push((After, "关闭右侧标签".to_owned(), ""))
                }
                if !self.closed.is_empty() {
                    a.push((Restore, "恢复关闭的标签".to_owned(), "Ctrl + Shift + T"))
                }
                a
            }
            MenuKind::Row => {
                let multi = self.list.chosen.len() > 1 && self.list.chosen.contains(&id);
                let mut a = vec![(OpenOriginal, "打开原文".to_owned(), "Enter")];
                if self.papers[id].path(1).is_some() {
                    a.push((OpenDual, "打开双语版".to_owned(), "Shift + T"));
                }
                if self.papers[id].path(2).is_some() {
                    a.push((OpenMono, "打开纯译文".to_owned(), ""));
                }
                a.push((
                    TranslatePaper,
                    if multi {
                        format!("批量全文翻译 ({} 篇，跳过已有)", self.list.chosen.len())
                    } else {
                        "翻译此论文…".to_owned()
                    },
                    if multi { "" } else { "T" },
                ));
                if self.list.chosen.len() == 2 && self.list.chosen.contains(&id) {
                    a.push((CompareChosen, "左右对照".to_owned(), ""));
                }
                a.push((OpenExternal, "用默认阅读器打开".to_owned(), ""));
                a.push((OpenObsidian, "在 Obsidian 中打开".to_owned(), ""));
                a.push((RevealFile, "在资源管理器中定位".to_owned(), ""));
                a.push((
                    CopyRowTitle,
                    if multi {
                        format!("复制已选标题 ({} 篇)", self.list.chosen.len())
                    } else {
                        "复制论文标题".to_owned()
                    },
                    if multi { "Ctrl + C" } else { "" },
                ));
                a.push((CopyLink, "复制论文链接".to_owned(), ""));
                if self.papers[id].path(0).is_none() {
                    a.push((ReconnectFile, "重连原文 PDF".to_owned(), ""));
                }
                if self.filter >= 6 {
                    a.push((
                        RemoveFromBranch,
                        if multi {
                            format!("从当前分支移除 ({} 篇)", self.list.chosen.len())
                        } else {
                            "从当前分支移除".to_owned()
                        },
                        "",
                    ));
                }
                a.push((
                    MoveToTrash,
                    if multi {
                        format!("移入回收站 ({} 篇)", self.list.chosen.len())
                    } else {
                        "移入回收站".to_owned()
                    },
                    "",
                ));
                a
            }
        }
    }
    fn bulk_ids(&self, id: usize, after: bool) -> Vec<usize> {
        self.tabs
            .iter()
            .copied()
            .rev()
            .take_while(|&i| !after || i != id)
            .filter(|&i| i != id && !self.pins.contains(&i) && !self.locks.contains(&i))
            .collect()
    }
    pub(super) fn reopen(&mut self) {
        let Some(&(id, at, pinned)) = self.closed.last() else {
            self.error = "没有可恢复的标签".into();
            return;
        };
        self.tab(id);
        if !self.views.contains_key(&id) {
            return;
        }
        self.tabs.retain(|&i| i != id);
        let n = self.pins.len();
        let index = if pinned {
            self.pins.insert(id);
            at.min(n)
        } else {
            at.clamp(n, self.tabs.len())
        };
        self.tabs.insert(index, id);
    }
    fn perform(&mut self, id: usize, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.keyboard.focus(w);
        self.error.clear();
        match action {
            Pin => {
                self.tabs.retain(|&i| i != id);
                if !self.pins.remove(&id) {
                    self.tabs.insert(self.pins.len(), id);
                    self.pins.insert(id);
                } else {
                    self.tabs.insert(self.pins.len(), id)
                }
            }
            Lock => {
                if !self.locks.remove(&id) {
                    self.locks.insert(id);
                }
            }
            Reveal => {
                let mode = self.views[&id].mode;
                if let Some(path) = self.papers[id].path(mode) {
                    if !reveal_in_explorer(&path) {
                        self.error = "无法启动资源管理器".into()
                    }
                } else {
                    self.error = "找不到当前版本的 PDF".into()
                }
            }
            CopyTitle => {
                cx.write_to_clipboard(ClipboardItem::new_string(self.papers[id].title.clone()));
                self.error = "已复制论文标题".into();
            }
            Right | Bottom => {
                let partner = [Some(self.focus), self.active, self.right]
                    .into_iter()
                    .flatten()
                    .chain(self.tabs.iter().rev().copied())
                    .find(|&i| i != id);
                if let Some(other) = partner {
                    self.active = Some(other);
                    self.right = Some(id);
                    self.focus = id;
                    self.stacked = matches!(action, Bottom);
                    self.selection = None;
                }
            }
            Close => self.close(id),
            Others | After => {
                for i in self.bulk_ids(id, matches!(action, After)) {
                    self.close(i)
                }
            }
            Restore => self.reopen(),
            OpenOriginal => {
                if self.papers[id].path(0).is_none() {
                    self.error = "原文 PDF 文件缺失，请检查本地文件".into();
                } else {
                    self.open(id, 0);
                }
            }
            OpenDual => self.open(id, 1),
            OpenMono => self.open(id, 2),
            TranslatePaper => {
                if self.list.chosen.len() > 1 && self.list.chosen.contains(&id) {
                    let ids = self.selected_ids(cx);
                    self.enqueue_full_translate(&ids, true, cx);
                } else {
                    self.open_translate_workbench_modal(Some(id), cx);
                }
            }
            CompareChosen => self.compare_chosen(cx),
            OpenExternal => {
                if let Some(path) = self.papers[id].path(0) {
                    if !open_external(&path) {
                        self.error = "无法用默认阅读器打开原文 PDF".into();
                    }
                } else {
                    self.error = "原文 PDF 文件缺失，无法用默认阅读器打开".into();
                }
            }
            OpenObsidian => self.open_in_obsidian(id),
            RevealFile => {
                if let Some(path) = self.papers[id].path(0) {
                    if !reveal_in_explorer(&path) {
                        self.error = "无法启动资源管理器".into();
                    }
                } else {
                    self.error = "原文 PDF 文件缺失，无法在资源管理器中定位".into();
                }
            }
            CopyRowTitle => {
                if self.list.chosen.len() > 1 && self.list.chosen.contains(&id) {
                    self.copy_titles(cx);
                } else {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        self.papers[id].title.clone(),
                    ));
                    self.error = "已复制论文标题".into();
                }
            }
            RemoveFromBranch => {
                if let Some(branch) = self
                    .filter
                    .checked_sub(6)
                    .and_then(|i| self.topics.get(i).cloned())
                {
                    let ids = if self.list.chosen.len() > 1 && self.list.chosen.contains(&id) {
                        self.selected_ids(cx)
                    } else {
                        vec![id]
                    };
                    self.remove_from_branch(ids, branch, cx);
                }
            }
            CopyLink => {
                if let Some(path) = self.papers[id].path(0) {
                    cx.write_to_clipboard(ClipboardItem::new_string(file_uri(&path)));
                    self.error = "已复制论文链接".into();
                } else {
                    self.error = "原文 PDF 文件缺失，无法复制论文链接".into();
                }
            }
            ReconnectFile => self.prompt_reconnect_pdf(id, cx),
            MoveToTrash => {
                let ids = if self.list.chosen.len() > 1 && self.list.chosen.contains(&id) {
                    self.selected_ids(cx)
                } else {
                    vec![id]
                };
                self.trash_papers(ids);
            }
        }
        cx.notify()
    }
    pub(super) fn menu_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.menu else {
            return;
        };
        let items = self.actions(m.kind, m.id);
        let n = items.len();
        if n == 0 {
            self.menu = None;
            self.keyboard.focus(w);
            cx.notify();
            return;
        }
        match key {
            "escape" => {
                self.menu = None;
                self.keyboard.focus(w);
            }
            "up" | "down" => {
                self.menu = Some(Menu {
                    index: (m.index + if key == "up" { n - 1 } else { 1 }) % n,
                    ..m
                })
            }
            "enter" => self.perform(m.id, items[m.index.min(n - 1)].0, w, cx),
            _ => return,
        }
        cx.notify()
    }
    pub(super) fn context_menu(
        &self,
        m: Menu,
        w: f32,
        h: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let actions = self.actions(m.kind, m.id);
        let has_sep = |action: Action| match m.kind {
            MenuKind::Tab => matches!(action, Reveal | Right | Close | Restore),
            MenuKind::Row => matches!(action, OpenExternal | CopyRowTitle),
        };
        let sep_count = actions.iter().filter(|(a, _, _)| has_sep(*a)).count();
        let menu_w = if m.kind == MenuKind::Row { 252. } else { 280. };
        let row_h = (f32::from(theme::font(0.)) + 22.).max(36.);
        let menu_h = actions.len() as f32 * row_h + sep_count as f32 * 9. + 12.;
        let (left, top) = menu_origin(m.x, m.y, menu_w, menu_h, w, h);
        let mut card = col()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(menu_w))
            .p_1()
            .bg(theme::surface())
            .rounded_lg()
            .border_1()
            .border_color(theme::color(LINE))
            .shadow_lg()
            .occlude();
        for (i, (action, name, hint)) in actions.into_iter().enumerate() {
            if has_sep(action) {
                card = card.child(div().h(px(1.)).bg(theme::color(LINE)).my_1());
            }
            card = card.child(
                row()
                    .id(("action", i))
                    .px_3()
                    .h(px(row_h))
                    .rounded_md()
                    .cursor_pointer()
                    .when(m.index == i, |d| d.bg(theme::color(BG)))
                    .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                    .child(name)
                    .child(div().flex_1())
                    .child(muted(match action {
                        Close => self.shortcut_hint("close"),
                        Restore => self.shortcut_hint("reopen"),
                        _ => hint.to_owned(),
                    }))
                    .on_click(cx.listener(move |s, _, w, cx| s.perform(m.id, action, w, cx))),
            );
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, w, cx| {
                            s.menu = None;
                            s.keyboard.focus(w);
                            cx.notify()
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|s, _, w, cx| {
                            s.menu = None;
                            s.keyboard.focus(w);
                            cx.notify()
                        }),
                    ),
            )
            .child(card)
    }
}

impl Shelf {
    pub(super) fn check_tab_actions(
        &mut self,
        pin: usize,
        id: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.perform(id, Lock, w, cx);
        self.close(id);
        assert!(self.tabs.contains(&id));
        assert!(self.bulk_ids(pin, false).is_empty());
        self.perform(id, Lock, w, cx);
        self.perform(id, Others, w, cx);
        assert_eq!(self.tabs, vec![pin, id]);
        self.perform(id, Bottom, w, cx);
        assert!(self.stacked && self.right == Some(id));
        let old = self.views[&id].position();
        self.perform(pin, After, w, cx);
        assert_eq!(self.tabs, vec![pin]);
        assert!(self.right.is_none());
        self.reopen();
        assert_eq!(self.tabs, vec![pin, id]);
        assert_eq!(self.views[&id].page, old.page);
        assert_eq!(self.views[&id].mode, old.mode);
        self.perform(pin, Close, w, cx);
        self.reopen();
        assert!(self.pins.contains(&pin));
        assert_eq!(self.tabs, vec![pin, id]);
        println!("Right-click, pin, lock, split, bulk close and restore OK");
    }

    pub(super) fn check_row_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.papers.len() < 3 {
            return;
        }
        self.active = None;
        self.right = None;
        self.filter_by(0);
        let a = 0;
        let b = 1;
        let c = 2;
        self.select_row(a, false, false, cx);
        self.select_row(b, true, false, cx);
        assert_eq!(self.list.chosen.len(), 2);
        self.open_row_menu(b, point(px(1200.), px(780.)), w);
        let m = self.menu.expect("row menu should open");
        assert_eq!(m.kind, MenuKind::Row);
        assert_eq!(m.id, b);
        assert_eq!(self.list.chosen.len(), 2);
        assert!(self.list.chosen.contains(&a) && self.list.chosen.contains(&b));
        let acts = self.actions(m.kind, m.id);
        assert!(acts.iter().any(|(act, _, _)| *act == OpenOriginal));
        assert!(acts.iter().any(|(act, _, _)| *act == OpenExternal));
        assert!(acts.iter().any(|(act, _, _)| *act == RevealFile));
        assert!(acts.iter().any(|(act, _, _)| *act == CopyRowTitle));
        assert!(acts.iter().any(|(act, _, _)| *act == CopyLink));
        assert!(acts.iter().any(|(act, _, _)| *act == CompareChosen));
        self.open_row_menu(c, point(px(100.), px(200.)), w);
        assert_eq!(self.menu.unwrap().id, c);
        assert_eq!(self.list.chosen.len(), 2);
        self.menu_key("escape", w, cx);
        assert!(self.menu.is_none());
        assert!(self.keyboard.is_focused(w));
        println!("Row context menu, multi-select preservation and Escape focus OK");
    }
}

#[cfg(test)]
mod tests {
    use super::{file_uri, menu_origin};
    use std::path::Path;

    #[test]
    fn menu_origin_stays_inside_window_bounds() {
        let (x, y) = menu_origin(1010., 590., 252., 260., 1020., 600.);
        assert!(x >= 8. && x + 252. <= 1020. - 8.);
        assert!(y >= 8. && y + 260. <= 600. - 8.);
        let (lx, ly) = menu_origin(-20., -10., 252., 260., 1020., 600.);
        assert_eq!((lx, ly), (8., 8.));
    }

    #[test]
    fn file_uri_encodes_spaces_and_strips_verbatim_prefix() {
        let p = Path::new(r"\\?\C:\Library\PaperShelf\论文\My Paper #1\doc 100%.pdf");
        assert_eq!(
            file_uri(p),
            "file:///C:/Library/PaperShelf/论文/My%20Paper%20%231/doc%20100%25.pdf"
        );
    }
}
