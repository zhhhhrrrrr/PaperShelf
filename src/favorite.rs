use super::*;
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::{fs, io::Write, path::Path};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

impl Shelf {
    pub(super) fn toggle_favorite(&mut self, id: usize) {
        let p = &self.papers[id];
        let next = !p.star;
        if let Err(e) = save(&library::root(), &p.uid, Edit::Star(next)) {
            self.error = format!("收藏未保存 · {e}");
            return;
        }
        self.papers[id].star = next;
        self.error.clear();
        if self.filter == 1 && !next {
            self.list.chosen.remove(&id);
            if self.list.anchor == Some(id) {
                self.list.anchor = None
            }
            if self.selected == Some(id) {
                self.selected = self.list.chosen.iter().copied().next()
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Edit<'a> {
    Star(bool),
    Topics(&'a [String], &'a [String]),
    Status(&'a str, usize),
}
const STATES: [(&str, &str, &str); 3] = [
    ("unread", "待读", "待阅读"),
    ("reading", "阅读中", "阅读中"),
    ("read", "已读", "已读完"),
];

fn note_update(raw: &str, key: &str, value: &str) -> Result<String> {
    let nl = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines = raw.split_inclusive('\n');
    let first = lines.next().unwrap_or("");
    if first.trim_start_matches('\u{feff}').trim_end() != "---" {
        return Err("笔记缺少元数据区".into());
    }
    let mut out = String::from(first);
    let mut found = false;
    for line in lines.by_ref() {
        if line.trim_end() == "---" {
            if !found {
                out.push_str(&format!("{key}: {value}{nl}"))
            }
            out.push_str(line);
            out.extend(lines);
            return Ok(out);
        }
        if line
            .strip_prefix(key)
            .is_some_and(|rest| rest.starts_with(':'))
        {
            if found {
                return Err("笔记元数据字段重复".into());
            }
            found = true;
            out.push_str(&format!("{key}: {value}{nl}"));
        } else {
            out.push_str(line)
        }
    }
    Err("笔记元数据区未闭合".into())
}

fn stage_temp_file(path: &Path, idx: usize, new: &str) -> Result<PathBuf> {
    let tmp = path.with_extension(format!("{}.{idx}.star.tmp", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let mut file = fs::File::create_new(&tmp)?;
    let res = (|| -> Result<()> {
        file.write_all(new.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();
    drop(file);
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
        res?;
    }
    Ok(tmp)
}

fn restore_file_sync(path: &Path, content: &str) -> Result<()> {
    let tmp = path.with_extension(format!("{}.rollback.tmp", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let mut file = fs::File::create_new(&tmp)?;
    file.write_all(content.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, path)?;
    Ok(())
}

fn save(root: &Path, id: &str, edit: Edit) -> Result<()> {
    let mut db =
        Connection::open_with_flags(root.join("papers.db"), OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    db.busy_timeout(std::time::Duration::from_millis(100))?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (folder, note, stamp): (String, String, String) = tx.query_row(
        "SELECT folder,note_file,datetime('now','localtime') FROM papers WHERE id=?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let base = root.join("论文").canonicalize()?;
    let dir = base.join(folder).canonicalize()?;
    if dir.parent() != Some(base.as_path()) {
        return Err("论文目录异常".into());
    }
    let mut changes = Vec::new();
    for (file, json) in [("资料信息.json", true), (note.as_str(), false)] {
        if file.is_empty() {
            continue;
        }
        let path = dir.join(file);
        if !path.try_exists()? {
            continue;
        }
        let path = path.canonicalize()?;
        if path.parent() != Some(dir.as_path()) || (!json && !file.to_lowercase().ends_with(".md"))
        {
            return Err("资料路径异常".into());
        }
        let old = fs::read_to_string(&path)?;
        let new = if json {
            let mut meta: serde_json::Value = serde_json::from_str(&old)?;
            if meta["id"] != id {
                return Err("资料编号不匹配".into());
            }
            match edit {
                Edit::Topics(before, new) => {
                    if let Some(saved) = meta.get("topics") {
                        if saved != &serde_json::json!(before) {
                            return Err("资料信息与数据库专题不一致".into());
                        }
                    }
                    meta["topics"] = serde_json::json!(new);
                }
                Edit::Star(v) => meta["starred"] = v.into(),
                Edit::Status(_, i) => meta["status"] = STATES[i].0.into(),
            }
            meta["updatedAt"] = stamp.replace(' ', "T").into();
            serde_json::to_string_pretty(&meta)?
        } else {
            match edit {
                Edit::Topics(before, new) => topic_note(&old, before, new)?,
                Edit::Star(v) => note_update(&old, "星标", if v { "true" } else { "false" })?,
                Edit::Status(_, i) => note_update(&old, "阅读状态", STATES[i].2)?,
            }
        };
        changes.push((path, old, new));
    }
    let changed = match edit {
        Edit::Topics(old, new) => {
            let raw: String =
                tx.query_row("SELECT topics FROM papers WHERE id=?1", [id], |r| r.get(0))?;
            if serde_json::from_str::<Vec<String>>(&raw)? != old {
                return Err("专题已变更，请重新打开".into());
            }
            tx.execute(
                "UPDATE papers SET topics=?1,updated_at=?2 WHERE id=?3",
                rusqlite::params![serde_json::to_string(new)?, stamp.replace(' ', "T"), id],
            )?
        }
        Edit::Status(old, i) => tx.execute(
            "UPDATE papers SET status=?1,updated_at=?2 WHERE id=?3 AND status=?4",
            rusqlite::params![STATES[i].0, stamp.replace(' ', "T"), id, old],
        )?,
        Edit::Star(value) => tx.execute(
            "UPDATE papers SET starred=?1,updated_at=?2 WHERE id=?3 AND starred=?4",
            rusqlite::params![value, stamp.replace(' ', "T"), id, !value],
        )?,
    };
    if changed != 1 {
        return Err("资料已变更，请重新打开".into());
    }
    // Phase 1: Stage & fsync all temporary files before touching any live file or committing DB.
    let mut staged: Vec<PathBuf> = Vec::with_capacity(changes.len());
    for (idx, (path, _, new)) in changes.iter().enumerate() {
        match stage_temp_file(path, idx, new) {
            Ok(tmp) => staged.push(tmp),
            Err(e) => {
                for t in staged {
                    let _ = fs::remove_file(t);
                }
                return Err(e);
            }
        }
    }
    // Verify none of the target files drifted while staging.
    for (path, old, _) in &changes {
        if fs::read_to_string(path).map_or(true, |cur| &cur != old) {
            for t in staged {
                let _ = fs::remove_file(t);
            }
            return Err("资料已变更，请重新打开".into());
        }
    }
    // Phase 2: Commit SQLite transaction first while holding Immediate lock, then atomically swap pre-synced temp files.
    if let Err(e) = tx.commit() {
        for t in staged {
            let _ = fs::remove_file(t);
        }
        return Err(e.into());
    }
    let mut swapped = 0usize;
    let mut swap_err: Option<Box<dyn std::error::Error>> = None;
    for ((path, _, _), tmp) in changes.iter().zip(staged.iter()) {
        if let Err(e) = fs::rename(tmp, path) {
            swap_err = Some(e.into());
            break;
        }
        swapped += 1;
    }
    if let Some(err) = swap_err {
        for t in &staged[swapped..] {
            let _ = fs::remove_file(t);
        }
        let mut failed = false;
        for (path, old, _) in changes[..swapped].iter().rev() {
            failed |= restore_file_sync(path, old).is_err();
        }
        // Best-effort revert DB row to match rolled-back files.
        if let Ok(rb_db) = Connection::open_with_flags(root.join("papers.db"), OpenFlags::SQLITE_OPEN_READ_WRITE) {
            let _ = match edit {
                Edit::Topics(old_t, _) => rb_db.execute(
                    "UPDATE papers SET topics=?1 WHERE id=?2",
                    rusqlite::params![serde_json::to_string(old_t).unwrap_or_default(), id],
                ),
                Edit::Status(old_s, _) => rb_db.execute(
                    "UPDATE papers SET status=?1 WHERE id=?2",
                    rusqlite::params![old_s, id],
                ),
                Edit::Star(v) => rb_db.execute(
                    "UPDATE papers SET starred=?1 WHERE id=?2",
                    rusqlite::params![!v, id],
                ),
            };
        }
        if failed {
            return Err("回滚失败，请检查笔记和资料信息".into());
        }
        return Err(err);
    }
    Ok(())
}

pub(super) fn save_topics(
    root: &Path,
    id: &str,
    before: &[String],
    after: &[String],
) -> Result<()> {
    save(root, id, Edit::Topics(before, after))
}

impl Shelf {
    pub(super) fn open_status(&mut self, id: usize, pos: Point<Pixels>) {
        self.menu = None;
        let k = STATES
            .iter()
            .position(|v| v.0 == self.papers[id].status)
            .unwrap_or(0);
        self.status_popup = Some((id, pos, k));
    }
    fn set_status(&mut self, id: usize, k: usize) {
        self.status_popup = None;
        let Some(old) = STATES.iter().position(|v| v.0 == self.papers[id].status) else {
            self.error = "未知阅读状态，已保留原值".into();
            return;
        };
        if old != k && self.write_status(id, k) {
            self.remember(branch::Undo::Status(id, old));
        }
    }
    pub(super) fn write_status(&mut self, id: usize, k: usize) -> bool {
        let p = &self.papers[id];
        if let Err(e) = save(&library::root(), &p.uid, Edit::Status(&p.status, k)) {
            self.error = format!("阅读状态未保存 · {e}");
            return false;
        }
        self.error.clear();
        self.list
            .original_status
            .entry(id)
            .or_insert_with(|| p.status.clone());
        self.papers[id].status = STATES[k].0.into();
        if self.list.original_status[&id] == STATES[k].0 {
            self.list.original_status.remove(&id);
        }
        true
    }
    pub(super) fn status_key(&mut self, key: &str) {
        if let Some((id, pos, k)) = self.status_popup {
            match key {
                "escape" => self.status_popup = None,
                "enter" => self.set_status(id, k),
                "up" | "down" => {
                    self.status_popup = Some((id, pos, (k + if key == "up" { 2 } else { 1 }) % 3))
                }
                _ => {}
            }
        }
    }
    pub(super) fn status_menu(
        &self,
        (id, pos, k): (usize, Point<Pixels>, usize),
        w: f32,
        h: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut card = col()
            .absolute()
            .left(px((f32::from(pos.x) - 14.).min(w - 144.).max(4.)))
            .top(px((f32::from(pos.y) + 8.).min(h - 128.).max(4.)))
            .w(px(136.))
            .p_1()
            .bg(theme::surface())
            .rounded_lg()
            .border_1()
            .border_color(theme::color(LINE))
            .shadow_lg()
            .occlude();
        for (i, (code, label, _)) in STATES.into_iter().enumerate() {
            card = card.child(
                row()
                    .id(("state", i))
                    .px_3()
                    .h(px(36.))
                    .rounded_md()
                    .cursor_pointer()
                    .when(i == k, |d| d.bg(theme::color(BG)))
                    .hover(|d| d.bg(theme::color(SOFT)).text_color(theme::color(ACC)))
                    .child(label)
                    .child(div().flex_1())
                    .when(self.papers[id].status == code, |d| d.child("✓"))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.set_status(id, i);
                        cx.notify()
                    })),
            );
        }
        let mut outside = div().absolute().inset_0();
        for button in [MouseButton::Left, MouseButton::Right] {
            outside = outside.on_mouse_down(
                button,
                cx.listener(|s, _, _, cx| {
                    s.status_popup = None;
                    cx.notify()
                }),
            )
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .child(outside)
            .child(card)
    }
}
#[cfg(test)]
mod tests {
    use super::note_update;
    #[test]
    fn edits_keep_body_and_other_attributes() {
        let raw = "---\r\n阅读状态: 待阅读\r\n星标: true\r\n---\r\n阅读状态: 待阅读";
        let changed = note_update(raw, "阅读状态", "已读完").unwrap();
        assert_eq!(changed, raw.replacen("待阅读", "已读完", 1));
        assert!(note_update("正文", "阅读状态", "已读完").is_err());
    }
}

fn topic_note(raw: &str, before: &[String], new: &[String]) -> Result<String> {
    let nl = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines = raw.split_inclusive('\n').peekable();
    let first = lines.next().unwrap_or("");
    if first.trim_start_matches('\u{feff}').trim_end() != "---" {
        return Err("笔记缺少元数据区".into());
    }
    let mut out = first.to_owned();
    let mut found = false;
    let link = |name: &String| format!("[[概念与专题/{name}|{name}]]");
    let mut field = String::from("所属专题:");
    if new.is_empty() {
        field.push_str(" []")
    }
    field.push_str(nl);
    for t in new {
        field.push_str(&format!("- {}{nl}", serde_json::to_string(&link(t))?))
    }
    while let Some(line) = lines.next() {
        if line.trim_end() == "---" {
            if !found {
                out.push_str(&field)
            }
            out.push_str(line);
            out.extend(lines);
            return Ok(out);
        }
        if let Some(rest) = line.strip_prefix("所属专题:") {
            if found || !matches!(rest.trim(), "" | "[]") {
                return Err("笔记专题格式不支持".into());
            }
            found = true;
            while lines
                .peek()
                .is_some_and(|l| l.trim_start().starts_with("- "))
            {
                let item = lines.next().unwrap().trim_start()[2..].trim();
                if !before
                    .iter()
                    .any(|t| item.trim_matches(['\'', '"']) == link(t))
                {
                    return Err("笔记专题已变更".into());
                }
            }
            out.push_str(&field);
        } else {
            out.push_str(line)
        }
    }
    Err("笔记元数据区未闭合".into())
}

#[cfg(test)]
mod topic_tests {
    use super::{save_topics, topic_note};
    use rusqlite::Connection;
    use std::fs;

    #[test]
    fn append_then_remove_preserves_body() {
        let a = ["A".into()];
        let both = ["A".into(), "B".into()];
        let raw =
            "---\r\n所属专题:\r\n- '[[概念与专题/A|A]]'\r\n星标: true\r\n---\r\n所属专题: 正文";
        let out = topic_note(raw, &a, &both).unwrap();
        assert!(out.contains("/B|B"));
        let result = topic_note(&out, &both, &a).unwrap();
        assert!(result.contains("/A|A") && !result.contains("/B|B"));
        assert!(result.ends_with("星标: true\r\n---\r\n所属专题: 正文"));
        assert!(topic_note(raw, &[], &both).is_err());
    }

    #[test]
    fn save_topics_writes_db_json_and_markdown_atomically() {
        let dir = std::env::temp_dir().join(format!(
            "ps-topic-isolated-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let note_dir = dir.join("论文").join("DemoPaper");
        fs::create_dir_all(&note_dir).unwrap();
        let db_path = dir.join("papers.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "CREATE TABLE papers (id TEXT PRIMARY KEY, folder TEXT, note_file TEXT, topics TEXT, updated_at TEXT)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO papers (id, folder, note_file, topics, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            ("p1", "DemoPaper", "DemoPaper.md", r#"["A"]"#, "2026-01-01 00:00:00"),
        )
        .unwrap();
        drop(conn);
        let json_path = note_dir.join("资料信息.json");
        fs::write(&json_path, r#"{"id":"p1","topics":["A"]}"#).unwrap();
        let note_path = note_dir.join("DemoPaper.md");
        fs::write(
            &note_path,
            "---\r\n所属专题:\r\n- '[[概念与专题/A|A]]'\r\n---\r\n正文保持不变",
        )
        .unwrap();

        let before = vec!["A".to_owned()];
        let after = vec!["A".to_owned(), "B".to_owned()];
        save_topics(&dir, "p1", &before, &after).unwrap();
        let conn = Connection::open(&db_path).unwrap();
        let db_topics: String = conn
            .query_row("SELECT topics FROM papers WHERE id = 'p1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(db_topics, r#"["A","B"]"#);
        let json_raw = fs::read_to_string(&json_path).unwrap();
        assert!(json_raw.contains(r#""B""#));
        let note_raw = fs::read_to_string(&note_path).unwrap();
        assert!(note_raw.contains("/B|B") && note_raw.ends_with("正文保持不变"));

        // Stale `before` must be rejected without corrupting disk
        assert!(save_topics(&dir, "p1", &before, &vec!["C".to_owned()]).is_err());

        // Remove B -> restores ["A"]
        save_topics(&dir, "p1", &after, &before).unwrap();
        let db_topics2: String = conn
            .query_row("SELECT topics FROM papers WHERE id = 'p1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(db_topics2, r#"["A"]"#);
        drop(conn);
        let _ = fs::remove_dir_all(&dir);
    }
}
