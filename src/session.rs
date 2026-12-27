use super::*;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path, time::Duration};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Position {
    pub mode: usize,
    pub page: usize,
    pub zoom: f32,
    #[serde(default)]
    pub preferred: Option<f32>,
    pub horizontal: f32,
    pub vertical: f32,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarkItem {
    pub page: usize,
    pub label: String,
}
impl Position {
    pub fn apply(self, v: &mut View) {
        v.page = self.page;
        v.zoom = self.zoom.clamp(0.25, 8.);
        v.preferred = self
            .preferred
            .filter(|width| (1.0..=65536.).contains(width));
        v.anchor = Some((
            self.horizontal.clamp(-0.5, 0.5),
            self.vertical.clamp(-1., 1.),
        ));
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    prefs: tools::Preferences,
    order: list::Sort,
    reverse: bool,
    tabs: Vec<String>,
    pins: Vec<String>,
    locks: Vec<String>,
    left: Option<String>,
    right: Option<String>,
    focus: Option<String>,
    pub positions: HashMap<String, Position>,
    stacked: bool,
    split: Option<f32>,
    sidebar: Option<f32>,
    recent: Vec<String>,
    branches_closed: bool,
    pub parents: HashMap<String, String>,
    pub folded: HashSet<String>,
    pub direct_only: bool,
    pub custom_branches: Vec<String>,
    pub smart_collections: Vec<filter::SmartCollection>,
    pub bookmarks: HashMap<String, Vec<BookmarkItem>>,
    pub custom_outline: HashMap<String, Vec<pdf::OutlineItem>>,
    reader_nav: bool,
    details_hidden: bool,
    details_width: Option<f32>,
    notes: bool,
}
fn load(path: &Path) -> std::io::Result<Session> {
    match fs::read(path) {
        Ok(data) => Ok(serde_json::from_slice(&data)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Session::default()),
        Err(e) => Err(e),
    }
}
fn save(path: &Path, state: &Session) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(state)?;
    fs::create_dir_all(path.parent().unwrap())?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temp, bytes)?;
    fs::rename(temp, path)
}
impl Shelf {
    pub fn restore(&mut self, path: PathBuf) {
        if self.papers.is_empty() {
            return;
        }
        let mut saved = match load(&path) {
            Ok(s) => s,
            Err(e) => {
                self.error = format!("无法读取上次会话，已保留原始文件 · {e}");
                return;
            }
        };
        let indices: HashMap<String, usize> = self
            .papers
            .iter()
            .enumerate()
            .map(|(i, p)| (p.uid.clone(), i))
            .collect();
        let mut skipped = 0;
        for uid in &saved.tabs {
            let Some(&id) = indices.get(uid) else {
                skipped += 1;
                continue;
            };
            if self.views.contains_key(&id) {
                continue;
            }
            let paper = &self.papers[id];
            let pos = saved.positions.get(uid).copied();
            let mode = pos.map_or(0, |p| p.mode).min(2);
            let Some((mode, path)) = paper
                .path(mode)
                .map(|p| (mode, p))
                .or_else(|| paper.path(0).map(|p| (0, p)))
            else {
                skipped += 1;
                continue;
            };
            let mut v = View::new(path, mode);
            if let Some(p) = pos {
                if mode == p.mode {
                    p.apply(&mut v)
                } else {
                    v.page = p.page;
                    v.jump = true
                }
            }
            self.tabs.push(id);
            self.views.insert(id, v);
            self.modes
                .insert(id, [true, paper.path(1).is_some(), paper.path(2).is_some()]);
        }
        self.pins = saved
            .pins
            .iter()
            .filter_map(|id| indices.get(id).copied())
            .filter(|id| self.views.contains_key(id))
            .collect();
        self.locks = saved
            .locks
            .iter()
            .filter_map(|id| indices.get(id).copied())
            .filter(|id| self.views.contains_key(id))
            .collect();
        self.tabs.sort_by_key(|i| !self.pins.contains(i));
        self.closed.clear();
        let resolve = |uid: &Option<String>| {
            uid.as_ref()
                .and_then(|s| indices.get(s))
                .copied()
                .filter(|id| self.views.contains_key(id))
        };
        self.active = resolve(&saved.left).or_else(|| resolve(&saved.right));
        self.right = resolve(&saved.right).filter(|id| Some(*id) != self.active);
        self.focus = resolve(&saved.focus)
            .filter(|id| Some(*id) == self.active || Some(*id) == self.right)
            .or(self.active)
            .unwrap_or_default();
        self.stacked = saved.stacked;
        self.split = saved.split.unwrap_or(0.5).clamp(0.24, 0.76);
        self.sidebar = saved.sidebar.unwrap_or(238.).clamp(178., 390.);
        self.recent = saved
            .recent
            .iter()
            .filter_map(|uid| indices.get(uid).copied())
            .collect();
        self.branches_closed = saved.branches_closed;
        self.reader_nav = saved.reader_nav;
        self.details_hidden = saved.details_hidden;
        self.details_width = saved.details_width.unwrap_or(350.).clamp(260., 620.);
        self.notes = saved.notes;
        saved.positions.retain(|id, _| indices.contains_key(id));
        self.list.order = saved.order;
        self.list.reverse = saved.reverse;
        self.tools.prefs = std::mem::take(&mut saved.prefs);
        self.history = saved;
        self.merge_custom_branches();
        self.state_file = Some(path);
        if skipped > 0 {
            self.error = format!("有 {skipped} 个标签的论文已不可用")
        }
    }
    pub fn remember_position(&mut self, id: usize) {
        if let Some(v) = self.views.get(&id) {
            self.history
                .positions
                .insert(self.papers[id].uid.clone(), v.position());
        }
    }
    pub fn persist(&mut self) -> std::io::Result<()> {
        let Some(path) = self.state_file.clone() else {
            return Ok(());
        };
        for id in self.tabs.clone() {
            self.remember_position(id)
        }
        let uid = |id: usize| self.papers[id].uid.clone();
        self.history.pins = self.pins.iter().copied().map(uid).collect();
        self.history.locks = self.locks.iter().copied().map(uid).collect();
        self.history.tabs = self.tabs.iter().copied().map(uid).collect();
        self.history.left = self.active.map(uid);
        self.history.right = self.right.map(uid);
        self.history.focus = self.active.map(|_| uid(self.focus));
        self.history.stacked = self.stacked;
        self.history.split = Some(self.split);
        self.history.sidebar = Some(self.sidebar);
        self.history.recent = self
            .recent
            .iter()
            .map(|&i| self.papers[i].uid.clone())
            .collect();
        self.history.branches_closed = self.branches_closed;
        self.history.reader_nav = self.reader_nav;
        self.history.details_hidden = self.details_hidden;
        self.history.details_width = Some(self.details_width);
        self.history.notes = self.notes;
        self.history.order = self.list.order;
        self.history.reverse = self.list.reverse;
        self.history.prefs = self.tools.prefs.clone();
        save(&path, &self.history)
    }
    pub fn enable_session(&mut self, cx: &mut Context<Self>) {
        self.restore(library::base().join("PaperShelf-Resources/native/session-v1.json"));
        self.refresh_backup_status_async(cx);
        if self.state_file.is_none() {
            return;
        }
        cx.observe_self(|s, cx| {
            s.save_task = Some(cx.spawn(async move |this, cx| {
                Timer::after(Duration::from_millis(900)).await;
                let _ = this.update(cx, |s, cx| {
                    if let Err(e) = s.persist() {
                        s.error = format!("会话保存失败 · {e}");
                        s.state_file = None;
                        cx.notify()
                    }
                });
            }));
        })
        .detach();
    }
}
