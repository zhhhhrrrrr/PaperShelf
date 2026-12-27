use super::*;

#[derive(Clone)]
pub(super) struct PaperDrag(pub usize, pub String);
#[derive(Clone)]
struct BranchDrag(usize, String);

fn ghost(label: String) -> Div {
    row()
        .px_3()
        .py_1()
        .bg(theme::surface())
        .text_color(theme::color(ACC))
        .rounded_md()
        .shadow_sm()
        .child(label)
}
impl Render for PaperDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        ghost(self.1.clone())
    }
}
impl Render for BranchDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        ghost(self.1.clone())
    }
}

#[derive(Clone, Debug)]
pub struct BatchItem {
    pub id: usize,
    pub uid: String,
    pub title: String,
    pub old_topics: Vec<String>,
    pub new_topics: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct BatchFailure {
    pub item: BatchItem,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct BatchReport {
    pub label: String,
    pub succeeded: usize,
    pub failures: Vec<BatchFailure>,
}

pub enum BatchEvent {
    Progress(usize, usize),
    Finished {
        label: String,
        record_undo: bool,
        succeeded: Vec<BatchItem>,
        failures: Vec<BatchFailure>,
    },
}

#[derive(Clone)]
pub enum BranchDialog {
    Create(Entity<input::TextInput>),
    Rename(usize, Entity<input::TextInput>),
}

#[derive(Clone, Copy, Debug)]
pub struct BranchMenu {
    pub id: usize,
    pub x: f32,
    pub y: f32,
}

pub enum Undo {
    Status(usize, usize),
    Group(String, Option<String>),
    BatchTopics(String, Vec<BatchItem>),
    CreateBranch(String),
    RenameBranch {
        from: String,
        to: String,
        items: Vec<BatchItem>,
    },
}

pub(super) fn under(map: &HashMap<String, String>, t: &str, parent: &str) -> bool {
    let mut current = t;
    for _ in 0..=map.len() {
        if current == parent {
            return true;
        }
        let Some(next) = map.get(current) else {
            return false;
        };
        current = next;
    }
    false
}

fn validate_branch_name(raw: &str, existing: &[String], ignore: Option<usize>) -> Result<String, &'static str> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("分支名称不能为空");
    }
    if name.contains('/') || name.contains('\\') || name.contains("[[") || name.contains("]]") {
        return Err("分支名称不能包含斜杠或双括号");
    }
    let lower = name.to_lowercase();
    for (i, t) in existing.iter().enumerate() {
        if Some(i) != ignore && t.to_lowercase() == lower {
            return Err("已存在同名分支");
        }
    }
    Ok(name.to_owned())
}

fn rename_metadata(
    topics: &mut [String],
    custom: &mut Vec<String>,
    parents: &mut HashMap<String, String>,
    folded: &mut HashSet<String>,
    old: &str,
    new: &str,
) {
    for t in topics.iter_mut() {
        if t == old {
            *t = new.to_owned();
        }
    }
    for c in custom.iter_mut() {
        if c == old {
            *c = new.to_owned();
        }
    }
    let mut updated_parents = HashMap::with_capacity(parents.len());
    for (k, v) in parents.drain() {
        let nk = if k == old { new.to_owned() } else { k };
        let nv = if v == old { new.to_owned() } else { v };
        if nk != nv {
            updated_parents.insert(nk, nv);
        }
    }
    *parents = updated_parents;
    if folded.remove(old) {
        folded.insert(new.to_owned());
    }
}

fn build_topic_plan(
    papers: &[Paper],
    ids: &[usize],
    topic: &str,
    add: bool,
) -> Vec<BatchItem> {
    let mut seen = HashSet::new();
    let mut plan = Vec::new();
    for &id in ids {
        if !seen.insert(id) || id >= papers.len() {
            continue;
        }
        let p = &papers[id];
        if p.topics.iter().any(|x| x == topic) == add {
            continue;
        }
        let mut next = p.topics.clone();
        if add {
            next.push(topic.to_owned());
        } else {
            next.retain(|x| x != topic);
        }
        plan.push(BatchItem {
            id,
            uid: p.uid.clone(),
            title: p.title.clone(),
            old_topics: p.topics.clone(),
            new_topics: next,
        });
    }
    plan
}

impl Shelf {
    pub(super) fn merge_custom_branches(&mut self) {
        for name in &self.history.custom_branches {
            if !name.trim().is_empty() && !self.topics.iter().any(|t| t == name) {
                self.topics.push(name.clone());
            }
        }
    }
    pub(super) fn remember(&mut self, u: Undo) {
        if self.list.undo.len() >= 100 {
            self.list.undo.remove(0);
        }
        self.list.undo.push(u)
    }
    pub(super) fn undo_edit(&mut self, cx: &mut Context<Self>) {
        if self.batch_running {
            self.error = "批量写入进行中，请稍后再撤销".into();
            return;
        }
        let Some(u) = self.list.undo.pop() else {
            return;
        };
        match u {
            Undo::Status(id, k) => {
                if !self.write_status(id, k) {
                    self.remember(u)
                }
            }
            Undo::Group(t, parent) => {
                self.parent_of(t, parent);
                self.error = "已撤销分支移动".into()
            }
            Undo::BatchTopics(label, items) => {
                let reverse: Vec<BatchItem> = items
                    .into_iter()
                    .filter(|it| it.id < self.papers.len() && self.papers[it.id].topics == it.new_topics)
                    .map(|it| BatchItem {
                        old_topics: it.new_topics,
                        new_topics: it.old_topics,
                        ..it
                    })
                    .collect();
                if reverse.is_empty() {
                    self.error = "无可撤销的专题变更".into();
                } else {
                    self.start_batch(format!("撤销：{label}"), reverse, false, cx);
                }
            }
            Undo::CreateBranch(name) => {
                let used = self.papers.iter().any(|p| p.topics.iter().any(|t| t == &name));
                if used {
                    self.error = format!("分支「{name}」已有论文，无法直接撤销新建");
                } else {
                    if let Some(pos) = self.topics.iter().position(|t| t == &name) {
                        self.topics.remove(pos);
                        if self.filter == pos + 6 {
                            self.filter_by(0);
                        } else if self.filter > pos + 6 {
                            self.filter -= 1;
                        }
                    }
                    self.history.custom_branches.retain(|b| b != &name);
                    self.history.parents.remove(&name);
                    self.history.folded.remove(&name);
                    self.error = format!("已撤销新建分支「{name}」");
                }
            }
            Undo::RenameBranch { from, to, items } => {
                rename_metadata(
                    &mut self.topics,
                    &mut self.history.custom_branches,
                    &mut self.history.parents,
                    &mut self.history.folded,
                    &to,
                    &from,
                );
                let reverse: Vec<BatchItem> = items
                    .into_iter()
                    .filter(|it| it.id < self.papers.len() && self.papers[it.id].topics == it.new_topics)
                    .map(|it| BatchItem {
                        old_topics: it.new_topics,
                        new_topics: it.old_topics,
                        ..it
                    })
                    .collect();
                if reverse.is_empty() {
                    self.error = format!("已撤销改名「{to}」→「{from}」");
                } else {
                    self.start_batch(format!("撤销改名「{to}」→「{from}」"), reverse, false, cx);
                }
            }
        }
    }
    fn parent_of(&mut self, t: String, parent: Option<String>) {
        self.history.parents.remove(&t);
        if let Some(p) = parent {
            self.history.folded.remove(&p);
            self.history.parents.insert(t, p);
        }
        self.branches_closed = false;
    }
    fn group(&mut self, id: usize, parent: Option<usize>) {
        let t = self.topics[id].clone();
        let next = parent.map(|i| self.topics[i].clone());
        if next
            .as_ref()
            .is_some_and(|p| under(&self.history.parents, p, &t))
        {
            self.error = "不能移到自身或下级分支".into();
            return;
        }
        let prev = self.history.parents.get(&t).cloned();
        if prev == next {
            return;
        }
        self.remember(Undo::Group(t.clone(), prev));
        self.parent_of(t, next);
        self.error = "分支已移动 · Ctrl+Z 撤销".into()
    }
    pub(super) fn in_branch_name(&self, id: usize, parent: &str) -> bool {
        self.papers[id].topics.iter().any(|t| {
            t == parent || (!self.history.direct_only && under(&self.history.parents, t, parent))
        })
    }
    pub(super) fn in_branch(&self, id: usize, i: usize) -> bool {
        self.topics
            .get(i)
            .is_some_and(|parent| self.in_branch_name(id, parent))
    }
    pub(super) fn apply_paper_topics(&mut self, id: usize, new: Vec<String>) {
        if let Some(p) = self.papers.get_mut(id) {
            p.terms.truncate(p.base_len);
            p.terms.push(' ');
            p.terms.push_str(&new.join(" ").to_lowercase());
            p.topics = new;
        }
        if self.detail_cache.as_ref().is_some_and(|(cid, _)| *cid == id) {
            self.detail_cache = None;
        }
    }
    pub(super) fn start_batch(
        &mut self,
        label: String,
        items: Vec<BatchItem>,
        record_undo: bool,
        cx: &mut Context<Self>,
    ) {
        if self.batch_running {
            self.error = "已有批量写入任务正在执行，请稍候".into();
            return;
        }
        if items.is_empty() {
            self.error = format!("{label}：无需要变更的论文");
            return;
        }
        let total = items.len();
        self.batch_running = true;
        self.batch_progress = Some((0, total, label.clone()));
        self.batch_failures = None;
        self.error = format!("正在{label}（0 / {total}）…");

        let root = library::root();
        let (tx, rx) = async_channel::unbounded::<BatchEvent>();
        let worker_label = label.clone();
        std::thread::spawn(move || {
            let mut succeeded = Vec::new();
            let mut failures = Vec::new();
            for (idx, item) in items.into_iter().enumerate() {
                match favorite::save_topics(&root, &item.uid, &item.old_topics, &item.new_topics) {
                    Ok(()) => succeeded.push(item),
                    Err(e) => failures.push(BatchFailure {
                        item,
                        reason: e.to_string(),
                    }),
                }
                let _ = tx.send_blocking(BatchEvent::Progress(idx + 1, total));
            }
            let _ = tx.send_blocking(BatchEvent::Finished {
                label: worker_label,
                record_undo,
                succeeded,
                failures,
            });
        });

        cx.spawn(async move |this, cx| {
            while let Ok(ev) = rx.recv().await {
                let stop = this
                    .update(cx, |s, cx| {
                        match ev {
                            BatchEvent::Progress(done, total) => {
                                if let Some((_, _, lbl)) = &s.batch_progress {
                                    let lbl = lbl.clone();
                                    s.batch_progress = Some((done, total, lbl.clone()));
                                    s.error = format!("正在{lbl}（{done} / {total}）…");
                                }
                            }
                            BatchEvent::Finished {
                                label,
                                record_undo,
                                succeeded,
                                failures,
                            } => {
                                s.batch_running = false;
                                s.batch_progress = None;
                                for it in &succeeded {
                                    s.apply_paper_topics(it.id, it.new_topics.clone());
                                }
                                let ok_n = succeeded.len();
                                let fail_n = failures.len();
                                if record_undo && ok_n > 0 {
                                    s.remember(Undo::BatchTopics(label.clone(), succeeded));
                                }
                                if fail_n > 0 {
                                    s.error = format!(
                                        "{label}：成功 {ok_n} 篇，失败 {fail_n} 篇（可查看清单重试）"
                                    );
                                    s.batch_failures = Some(BatchReport {
                                        label,
                                        succeeded: ok_n,
                                        failures,
                                    });
                                } else {
                                    s.error = if record_undo {
                                        format!("{label}（{ok_n} 篇） · Ctrl+Z 撤销")
                                    } else {
                                        format!("{label}（{ok_n} 篇）")
                                    };
                                }
                                if s.filter >= 6 {
                                    let visible = s.library_ids(&s.list.query);
                                    s.list.chosen.retain(|id| visible.contains(id));
                                }
                            }
                        }
                        cx.notify();
                    })
                    .is_err();
                if stop {
                    break;
                }
            }
        })
        .detach();
    }
    pub(super) fn assign(&mut self, ids: Vec<usize>, t: String, add: bool, cx: &mut Context<Self>) {
        let plan = build_topic_plan(&self.papers, &ids, &t, add);
        if plan.is_empty() {
            self.error = if add {
                format!("已在「{t}」中，未重复写入")
            } else {
                format!("所选论文不在「{t}」中")
            };
            return;
        }
        let label = if add {
            format!("加入「{t}」")
        } else {
            format!("移出「{t}」")
        };
        self.start_batch(label, plan, true, cx);
    }
    pub(super) fn remove_from_branch(
        &mut self,
        ids: Vec<usize>,
        topic: String,
        cx: &mut Context<Self>,
    ) {
        self.assign(ids, topic, false, cx);
    }
    pub(super) fn retry_batch_failures(&mut self, cx: &mut Context<Self>) {
        let Some(report) = self.batch_failures.take() else {
            return;
        };
        let items: Vec<BatchItem> = report
            .failures
            .into_iter()
            .filter_map(|f| {
                let p = self.papers.get(f.item.id)?;
                Some(BatchItem {
                    old_topics: p.topics.clone(),
                    ..f.item
                })
            })
            .collect();
        self.start_batch(format!("重试{}", report.label), items, true, cx);
    }
    pub(super) fn open_create_branch(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.branch_menu = None;
        self.menu = None;
        self.status_popup = None;
        let inp = input::new(cx, "输入新分支名称");
        inp.focus_handle(cx).focus(w);
        self.branch_dialog = Some(BranchDialog::Create(inp));
    }
    pub(super) fn open_rename_branch(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.branch_menu = None;
        self.menu = None;
        self.status_popup = None;
        let Some(old) = self.topics.get(id).cloned() else {
            return;
        };
        let inp = input::new(cx, "输入新分支名称");
        inp.update(cx, |q, cx| q.replace_text_in_range(None, &old, w, cx));
        inp.focus_handle(cx).focus(w);
        self.branch_dialog = Some(BranchDialog::Rename(id, inp));
    }
    pub(super) fn submit_branch_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.branch_dialog.clone() else {
            return;
        };
        match dialog {
            BranchDialog::Create(inp) => {
                let raw = inp.read(cx).content.to_string();
                match validate_branch_name(&raw, &self.topics, None) {
                    Ok(name) => {
                        self.topics.push(name.clone());
                        if !self.history.custom_branches.contains(&name) {
                            self.history.custom_branches.push(name.clone());
                        }
                        self.branches_closed = false;
                        self.branch_dialog = None;
                        self.keyboard.focus(w);
                        self.remember(Undo::CreateBranch(name.clone()));
                        self.error = format!("已新建分支「{name}」 · Ctrl+Z 撤销");
                    }
                    Err(msg) => {
                        self.error = msg.into();
                    }
                }
            }
            BranchDialog::Rename(idx, inp) => {
                let raw = inp.read(cx).content.to_string();
                let Some(old) = self.topics.get(idx).cloned() else {
                    self.branch_dialog = None;
                    return;
                };
                if raw.trim() == old {
                    self.branch_dialog = None;
                    self.keyboard.focus(w);
                    return;
                }
                match validate_branch_name(&raw, &self.topics, Some(idx)) {
                    Ok(new) => {
                        let items: Vec<BatchItem> = self
                            .papers
                            .iter()
                            .enumerate()
                            .filter(|(_, p)| p.topics.iter().any(|t| t == &old))
                            .map(|(id, p)| {
                                let mut next = Vec::with_capacity(p.topics.len());
                                for t in &p.topics {
                                    let mapped = if t == &old { new.clone() } else { t.clone() };
                                    if !next.contains(&mapped) {
                                        next.push(mapped);
                                    }
                                }
                                BatchItem {
                                    id,
                                    uid: p.uid.clone(),
                                    title: p.title.clone(),
                                    old_topics: p.topics.clone(),
                                    new_topics: next,
                                }
                            })
                            .collect();
                        rename_metadata(
                            &mut self.topics,
                            &mut self.history.custom_branches,
                            &mut self.history.parents,
                            &mut self.history.folded,
                            &old,
                            &new,
                        );
                        self.branch_dialog = None;
                        self.keyboard.focus(w);
                        if items.is_empty() {
                            self.remember(Undo::RenameBranch {
                                from: old.clone(),
                                to: new.clone(),
                                items: vec![],
                            });
                            self.error = format!("已将空分支「{old}」改名为「{new}」 · Ctrl+Z 撤销");
                        } else {
                            self.remember(Undo::RenameBranch {
                                from: old.clone(),
                                to: new.clone(),
                                items: items.clone(),
                            });
                            self.start_batch(
                                format!("分支改名「{old}」→「{new}」"),
                                items,
                                false,
                                cx,
                            );
                        }
                    }
                    Err(msg) => {
                        self.error = msg.into();
                    }
                }
            }
        }
    }
    pub(super) fn delete_empty_branch(&mut self, idx: usize) {
        self.branch_menu = None;
        let Some(name) = self.topics.get(idx).cloned() else {
            return;
        };
        if self.papers.iter().any(|p| p.topics.iter().any(|t| t == &name)) {
            self.error = format!("分支「{name}」下仍有论文，请先移除关联后再删除");
            return;
        }
        self.topics.remove(idx);
        self.history.custom_branches.retain(|b| b != &name);
        let parent_of_removed = self.history.parents.remove(&name);
        for v in self.history.parents.values_mut() {
            if v == &name {
                if let Some(p) = &parent_of_removed {
                    *v = p.clone();
                }
            }
        }
        if parent_of_removed.is_none() {
            self.history.parents.retain(|_, v| v != &name);
        }
        self.history.folded.remove(&name);
        if self.filter == idx + 6 {
            self.filter_by(0);
        } else if self.filter > idx + 6 {
            self.filter -= 1;
        }
        self.error = format!("已删除空分支「{name}」");
    }
    pub(super) fn branch_dialog_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(dialog) = &self.branch_dialog else {
            return div().into_any_element();
        };
        let (title, inp) = match dialog {
            BranchDialog::Create(i) => ("新建分支", i.clone()),
            BranchDialog::Rename(idx, i) => (
                if self.topics.get(*idx).is_some() {
                    "重命名分支"
                } else {
                    "分支"
                },
                i.clone(),
            ),
        };
        div()
            .id("branch-dialog-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x1a2b4130))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    s.branch_dialog = None;
                    s.keyboard.focus(w);
                    cx.notify()
                }),
            )
            .child(
                col()
                    .id("branch-dialog-card")
                    .w(px(360.))
                    .p_5()
                    .gap_3()
                    .bg(theme::surface())
                    .border_1()
                    .border_color(theme::color(LINE))
                    .rounded_lg()
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(theme::font(1.))
                            .child(title),
                    )
                    .child(
                        div()
                            .border_1()
                            .border_color(theme::color(LINE))
                            .rounded_md()
                            .overflow_hidden()
                            .child(inp),
                    )
                    .child(
                        row()
                            .justify_end()
                            .gap_2()
                            .child(button(cx, "branch-dlg-cancel", "取消", false, |s, _| {
                                s.branch_dialog = None;
                            }))
                            .child(
                                row()
                                    .id("branch-dlg-ok")
                                    .h(px(34.))
                                    .px_4()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .bg(theme::color(SOFT))
                                    .text_color(theme::color(ACC))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child("确定")
                                    .on_click(cx.listener(|s, _, w, cx| {
                                        s.submit_branch_dialog(w, cx);
                                        cx.notify()
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }
    pub(super) fn branch_menu_view(&self, m: BranchMenu, w: f32, h: f32, cx: &mut Context<Self>) -> AnyElement {
        let Some(name) = self.topics.get(m.id) else {
            return div().into_any_element();
        };
        let is_empty = !self.papers.iter().any(|p| p.topics.iter().any(|t| t == name));
        let has_parent = self.history.parents.contains_key(name);
        let item_count = 1 + usize::from(has_parent) + usize::from(is_empty);
        let menu_h = item_count as f32 * 36. + 10.;
        let (left, top) = tab_menu::menu_origin(m.x, m.y, 168., menu_h, w, h);
        let id = m.id;
        let mut card = col()
            .id("branch-ctx-menu")
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(168.))
            .p_1()
            .bg(theme::surface())
            .border_1()
            .border_color(theme::color(LINE))
            .rounded_lg()
            .shadow_lg()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                row()
                    .id("bmenu-rename")
                    .h(px(34.))
                    .px_3()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                    .child("重命名分支")
                    .on_click(cx.listener(move |s, _, win, cx| {
                        s.open_rename_branch(id, win, cx);
                        cx.notify()
                    })),
            );
        if has_parent {
            card = card.child(
                row()
                    .id("bmenu-top")
                    .h(px(34.))
                    .px_3()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                    .child("移回顶层")
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.branch_menu = None;
                        s.group(id, None);
                        cx.notify()
                    })),
            );
        }
        if is_empty {
            card = card.child(
                row()
                    .id("bmenu-del")
                    .h(px(34.))
                    .px_3()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                    .child("删除空分支")
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.delete_empty_branch(id);
                        cx.notify()
                    })),
            );
        }
        div()
            .id("branch-menu-backdrop")
            .absolute()
            .inset_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, win, cx| {
                    s.branch_menu = None;
                    s.keyboard.focus(win);
                    cx.notify()
                }),
            )
            .child(card)
            .into_any_element()
    }
    pub(super) fn batch_failure_banner(&self, cx: &mut Context<Self>) -> Div {
        let Some(report) = &self.batch_failures else {
            return div().h_0();
        };
        let mut list = col().id("batch-fail-list").gap_1().max_h(px(120.)).overflow_y_scroll();
        for f in &report.failures {
            list = list.child(
                div()
                    .text_size(theme::font(-1.))
                    .child(format!("· {} —— {}", short(&f.item.title, 36), f.reason)),
            );
        }
        col()
            .mb_2()
            .p_3()
            .gap_2()
            .bg(theme::color(BG))
            .border_1()
            .border_color(theme::color(ACC))
            .rounded_md()
            .child(
                row()
                    .justify_between()
                    .child(div().font_weight(FontWeight::MEDIUM).child(format!(
                        "{}：成功 {} 篇，失败 {} 篇",
                        report.label,
                        report.succeeded,
                        report.failures.len()
                    )))
                    .child(
                        row()
                            .gap_2()
                            .child(button(cx, "batch-retry", "重试失败项", true, |s, cx| {
                                s.retry_batch_failures(cx)
                            }))
                            .child(button(cx, "batch-dismiss", "关闭", false, |s, _| {
                                s.batch_failures = None;
                            })),
                    ),
            )
            .child(list)
    }
    pub(super) fn branch_nav(&self, nav: Div, cx: &mut Context<Self>) -> Div {
        let mut list = col().gap_1();
        let parent = |i: usize| {
            self.history
                .parents
                .get(&self.topics[i])
                .and_then(|p| self.topics.iter().position(|v| v == p))
        };
        let mut stack: Vec<_> = (0..self.topics.len())
            .rev()
            .filter(|&i| parent(i).is_none())
            .map(|i| (i, 0usize))
            .collect();
        if !self.branches_closed {
            while let Some((i, level)) = stack.pop() {
                let name = &self.topics[i];
                let children: Vec<_> = (0..self.topics.len())
                    .rev()
                    .filter(|&j| parent(j) == Some(i))
                    .collect();
                let folded = self.history.folded.contains(name);
                let mut item = row().pl(px(8. + level.min(5) as f32 * 12.)).flex_shrink_0();
                if children.is_empty() {
                    item = item.child(div().w(px(18.)))
                } else {
                    if !folded {
                        stack.extend(children.into_iter().map(|j| (j, level + 1)))
                    }
                    item = item.child(
                        div()
                            .id(("fold", i))
                            .cursor_pointer()
                            .w(px(18.))
                            .child(if folded { "›" } else { "⌄" })
                            .on_click(cx.listener(move |s, _, _, cx| {
                                let t = s.topics[i].clone();
                                if !s.history.folded.remove(&t) {
                                    s.history.folded.insert(t);
                                }
                                cx.notify()
                            })),
                    )
                }
                let active_branch = !self.trash_view && self.filter == i + 6;
                let branch_count = (0..self.papers.len())
                    .filter(|&pid| self.in_branch(pid, i))
                    .count();
                let (pill_bg, pill_fg) = theme::nav_count_pill(active_branch);
                let target = row()
                    .id(("branch", i))
                    .flex_1()
                    .min_w_0()
                    .h(px(32.))
                    .px_2()
                    .gap_1p5()
                    .rounded_lg()
                    .cursor_pointer()
                    .when(active_branch, |d| {
                        d.bg(theme::surface())
                            .text_color(theme::color(ACC))
                            .font_weight(FontWeight::SEMIBOLD)
                            .shadow_xs()
                    })
                    .when(!active_branch, |d| {
                        d.hover(|h| h.bg(theme::tool_bg()).text_color(theme::color(ACC)))
                    })
                    .child(
                        div()
                            .font_family("Segoe MDL2 Assets")
                            .text_size(theme::font(-2.))
                            .flex_shrink_0()
                            .text_color(if active_branch {
                                theme::color(ACC)
                            } else {
                                theme::color(SUB)
                            })
                            .child("\u{E8B7}"),
                    )
                    .child(div().truncate().flex_1().min_w_0().child(name.clone()))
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
                            .child(branch_count.to_string()),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                            cx.stop_propagation();
                            s.menu = None;
                            s.status_popup = None;
                            s.keyboard.focus(w);
                            s.branch_menu = Some(BranchMenu {
                                id: i,
                                x: e.position.x.into(),
                                y: e.position.y.into(),
                            });
                            cx.notify()
                        }),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.filter_by(i + 6);
                        cx.notify()
                    }))
                    .on_drag(BranchDrag(i, name.clone()), |d, _, _, cx| {
                        cx.new(|_| d.clone())
                    })
                    .drag_over::<BranchDrag>(|d, _, _, _| d.bg(theme::color(SOFT)))
                    .drag_over::<PaperDrag>(|d, _, _, _| {
                        d.bg(theme::color(SOFT)).text_color(theme::color(ACC))
                    })
                    .on_drop(cx.listener(move |s, d: &BranchDrag, w, cx| {
                        s.keyboard.focus(w);
                        s.group(d.0, Some(i));
                        cx.notify()
                    }))
                    .on_drop(cx.listener(move |s, d: &PaperDrag, w, cx| {
                        s.keyboard.focus(w);
                        let ids = if s.list.chosen.contains(&d.0) {
                            s.selected_ids(cx)
                        } else {
                            vec![d.0]
                        };
                        s.assign(ids, s.topics[i].clone(), true, cx);
                        cx.notify()
                    }));
                list = list.child(item.child(target));
            }
        }
        nav.child(
            row()
                .mt_3()
                .gap_1()
                .child(
                    button(
                        cx,
                        "branches",
                        if self.branches_closed {
                            "›   分支库"
                        } else {
                            "⌄   分支库"
                        },
                        false,
                        |s, _| s.branches_closed = !s.branches_closed,
                    )
                    .drag_over::<BranchDrag>(|d, _, _, _| d.bg(theme::color(SOFT)))
                    .on_drop(cx.listener(|s, d: &BranchDrag, w, cx| {
                        s.keyboard.focus(w);
                        s.group(d.0, None);
                        cx.notify()
                    })),
                )
                .child(
                    div()
                        .id("branch-add")
                        .cursor_pointer()
                        .px_2()
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .rounded_md()
                        .text_color(theme::color(SUB))
                        .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                        .child("+")
                        .on_click(cx.listener(|s, _, w, cx| {
                            s.open_create_branch(w, cx);
                            cx.notify()
                        })),
                )
                .when(
                    !self.history.parents.is_empty() && !self.branches_closed,
                    |d| {
                        d.child(
                            button(
                                cx,
                                "aggregate",
                                if self.history.direct_only {
                                    "仅本级"
                                } else {
                                    "含下级"
                                },
                                false,
                                |s, _| {
                                    s.history.direct_only = !s.history.direct_only;
                                    s.filter_by(s.filter)
                                },
                            )
                            .text_size(theme::font(-2.)),
                        )
                    },
                ),
        )
        .when(!self.branches_closed, |d| d.child(list))
    }
}

#[cfg(test)]
mod tests {
    use super::{build_topic_plan, rename_metadata, under, validate_branch_name};
    use crate::library::Paper;
    use std::{
        collections::{HashMap, HashSet},
        path::PathBuf,
    };

    fn dummy_paper(uid: &str, topics: &[&str]) -> Paper {
        Paper {
            uid: uid.into(),
            title_key: uid.to_lowercase(),
            title: uid.into(),
            keywords: vec![],
            summary: String::new(),
            added: "2026-12-17".into(),
            topics: topics.iter().map(|s| s.to_string()).collect(),
            date: "2026-12-17".into(),
            pages: 10,
            star: false,
            status: "unread".into(),
            folder: PathBuf::from("."),
            file: "原文.pdf".into(),
            note_file: String::new(),
            terms: uid.to_lowercase(),
            base_len: uid.len(),
        }
    }

    #[test]
    fn descendants_and_cycle_guard() {
        let m = [("C".into(), "B".into()), ("B".into(), "A".into())]
            .into_iter()
            .collect();
        assert!(under(&m, "C", "A"));
        assert!(!under(&m, "A", "C"));
        assert!(under(&m, "A", "A"));
    }

    #[test]
    fn rename_branch_updates_parents_and_custom_list_without_cycles() {
        let mut topics = vec!["父分支".into(), "子分支".into(), "空分支".into()];
        let mut custom = vec!["空分支".into()];
        let mut parents: HashMap<String, String> = [("子分支".into(), "父分支".into())].into();
        let mut folded: HashSet<String> = ["父分支".into()].into();
        assert!(validate_branch_name("子分支", &topics, Some(0)).is_err());
        assert!(validate_branch_name("新/名", &topics, Some(0)).is_err());
        assert_eq!(validate_branch_name(" 核心父分支 ", &topics, Some(0)).unwrap(), "核心父分支");
        rename_metadata(&mut topics, &mut custom, &mut parents, &mut folded, "父分支", "核心父分支");
        assert_eq!(topics[0], "核心父分支");
        assert_eq!(parents.get("子分支").map(String::as_str), Some("核心父分支"));
        assert!(folded.contains("核心父分支"));
        assert!(under(&parents, "子分支", "核心父分支"));
    }

    #[test]
    fn batch_plan_deduplicates_noops() {
        let papers = vec![
            dummy_paper("p1", &["脑电"]),
            dummy_paper("p2", &[]),
        ];
        // Adding "脑电" to [0, 1, 1] should skip p1 (already present) and deduplicate p2.
        let plan = build_topic_plan(&papers, &[0, 1, 1], "脑电", true);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].id, 1);
        assert_eq!(plan[0].new_topics, vec!["脑电".to_string()]);
        // Removing "脑电" from [0, 1] should only touch p1.
        let rem = build_topic_plan(&papers, &[0, 1], "脑电", false);
        assert_eq!(rem.len(), 1);
        assert_eq!(rem[0].id, 0);
        assert!(rem[0].new_topics.is_empty());
    }
}
