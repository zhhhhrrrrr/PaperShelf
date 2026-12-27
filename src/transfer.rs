use super::*;
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};

#[derive(Default)]
pub struct Transfer {
    pending: Option<Bundle>,
    previous: Option<Bundle>,
    pub(super) info: String,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Bundle {
    papershelf_settings: u32,
    theme: theme::Mode,
    #[serde(default)]
    font_size: Option<u8>,
    #[serde(default)]
    note_font_size: Option<u8>,
    density: usize,
    layout: Layout,
    layouts: Vec<(String, Layout)>,
    shortcuts: HashMap<String, String>,
}

fn valid_layout(l: &Layout) -> bool {
    (178.0..=390.0).contains(&l.left)
        && (260.0..=620.0).contains(&l.right)
        && l.notes_width.is_none_or(|n| (220.0..=620.0).contains(&n))
        && (0.24..=0.76).contains(&l.ratio)
}
fn valid_key(k: &str) -> bool {
    let Some(key) = k.strip_prefix("Ctrl+") else {
        return false;
    };
    let key = key.strip_prefix("Alt+").unwrap_or(key);
    let key = key.strip_prefix("Shift+").unwrap_or(key);
    key.len() == 1
        && key.as_bytes()[0].is_ascii_graphic()
        && key == key.to_uppercase()
        && !matches!(
            key,
            "A" | "C" | "V" | "X" | "Y" | "Z" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"
        )
}
impl Bundle {
    fn validate(&self) -> Result<(), String> {
        if self.papershelf_settings != 1 {
            return Err("不支持此配置版本".into());
        }
        if self
            .font_size
            .is_some_and(|n| !theme::FONT_RANGE.contains(&n))
        {
            return Err("界面字号应在 12 至 18 之间".into());
        }
        if self.note_font_size.is_some_and(|n| !(12..=22).contains(&n)) {
            return Err("笔记字号应在 12 至 22 之间".into());
        }
        if self.density > 2 || !valid_layout(&self.layout) {
            return Err("列表密度或窗口尺寸无效".into());
        }
        let mut names = HashSet::new();
        for (name, l) in &self.layouts {
            if name.trim().is_empty()
                || name.chars().count() > 32
                || !names.insert(name)
                || !valid_layout(l)
            {
                return Err("命名布局重复或尺寸无效".into());
            }
        }
        let mut used = HashSet::new();
        for (id, k) in &self.shortcuts {
            if !CMDS.iter().any(|c| id == c.0)
                || !valid_key(k)
                || !used.insert(k)
                || CMDS.iter().any(|c| id != c.0 && k == c.3)
            {
                return Err("配置中有未知命令、冲突或保留快捷键".into());
            }
        }
        Ok(())
    }
    fn read(path: &Path) -> Result<Self, String> {
        let mut bytes = Vec::new();
        fs::File::open(path)
            .and_then(|f| f.take(1048577).read_to_end(&mut bytes))
            .map_err(|e| e.to_string())?;
        if bytes.len() > 1048576 {
            return Err("配置超过 1 MB".into());
        }
        let out: Self =
            serde_json::from_slice(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(&bytes))
                .map_err(|_| "无法识别此配置文件")?;
        out.validate()?;
        Ok(out)
    }
    fn write(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        if path
            .extension()
            .is_none_or(|e| !e.eq_ignore_ascii_case("json"))
        {
            return Err("文件名需以 .json 结尾".into());
        }
        if path.exists() && Self::read(path).is_err() {
            return Err("请选择新文件，避免覆盖其他数据".into());
        }
        let data = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        if data.len() > 1048576 {
            return Err("配置超过 1 MB".into());
        }
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut file = fs::File::create_new(&tmp).map_err(|e| e.to_string())?;
        let result = file.write_all(&data).and_then(|_| file.sync_all());
        drop(file);
        if let Err(e) = result.and_then(|_| fs::rename(&tmp, path)) {
            let _ = fs::remove_file(&tmp);
            return Err(e.to_string());
        }
        Ok(())
    }
}
impl Shelf {
    fn snapshot(&self) -> Bundle {
        let p = &self.tools.prefs;
        Bundle {
            papershelf_settings: 1,
            theme: p.theme,
            font_size: p.font_size,
            note_font_size: p.note_font_size,
            density: p.density,
            layout: self.current_layout(),
            layouts: p.layouts.clone(),
            shortcuts: p.keys.clone(),
        }
    }
    fn use_bundle(&mut self, b: Bundle) {
        self.set_layout(&b.layout);
        self.tools.prefs.theme = b.theme;
        self.tools.prefs.font_size = b.font_size;
        self.tools.prefs.note_font_size = b.note_font_size;
        self.tools.prefs.density = b.density;
        self.tools.prefs.keys = b.shortcuts;
        self.tools.prefs.layouts = b.layouts;
        self.tools.recording = None;
    }
    fn select_import(&mut self, cx: &mut Context<Self>) {
        self.tools.transfer.pending = None;
        let f = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择 PaperShelf 配置".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = match f.await {
                Ok(Ok(Some(paths))) if !paths.is_empty() => Bundle::read(&paths[0]),
                Ok(Ok(_)) => return,
                _ => Err("未能打开配置文件".into()),
            };
            let _ = this.update(cx, |s, cx| {
                match result {
                    Ok(b) => {
                        s.tools.transfer.pending = Some(b);
                        s.tools.transfer.info.clear()
                    }
                    Err(e) => s.tools.transfer.info = e,
                }
                cx.notify()
            });
        })
        .detach();
    }
    fn select_export(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.snapshot();
        let f = cx.prompt_for_new_path(&library::base(), Some("PaperShelf-settings.json"));
        cx.spawn(async move |this, cx| {
            let result = match f.await {
                Ok(Ok(Some(mut p))) => {
                    if p.extension().is_none() {
                        p.set_extension("json");
                    }
                    snapshot
                        .write(&p)
                        .map(|_| format!("已导出到 {}", p.display()))
                }
                Ok(Ok(None)) => return,
                _ => Err("未能选择保存位置".into()),
            };
            let _ = this.update(cx, |s, cx| {
                s.tools.transfer.info = result.unwrap_or_else(|e| e);
                cx.notify()
            });
        })
        .detach();
    }
    fn confirm_import(&mut self) {
        if let Some(b) = self.tools.transfer.pending.take() {
            self.tools.transfer.previous = Some(self.snapshot());
            self.use_bundle(b);
            self.tools.transfer.info = "已应用。可在本次运行中撤销最近一次导入。".into();
        }
    }
    fn undo_import(&mut self) {
        if let Some(b) = self.tools.transfer.previous.take() {
            self.use_bundle(b);
            self.tools.transfer.info = "已恢复导入前的设置".into()
        }
    }
    pub(super) fn transfer_panel(&self, cx: &mut Context<Self>) -> Div {
        let t = &self.tools.transfer;
        col()
            .gap_3()
            .child(div().text_size(theme::font(4.)).child("配置导入与导出"))
            .child(muted(
                "包含主题、字号、列表密度、窗口布局和快捷键。排除论文、会话、阅读历史和凭据。",
            ))
            .child(
                row()
                    .gap_2()
                    .child(button(cx, "export", "导出 JSON", true, Self::select_export))
                    .child(button(cx, "import", "导入配置", false, Self::select_import))
                    .when(t.previous.is_some() && t.pending.is_none(), |d| {
                        d.child(button(
                            cx,
                            "undo-import",
                            "撤销上次导入",
                            false,
                            |s, _| s.undo_import(),
                        ))
                    }),
            )
            .when_some(t.pending.as_ref(), |d, b| {
                d.child(div().child(format!(
                    "将替换当前配置，包含 {} 个命名布局、{} 项快捷键改动。",
                    b.layouts.len(),
                    b.shortcuts.len()
                )))
                .child(
                    row()
                        .gap_2()
                        .child(button(cx, "apply-import", "应用配置", true, |s, _| {
                            s.confirm_import()
                        }))
                        .child(button(cx, "cancel-import", "取消", false, |s, _| {
                            s.tools.transfer.pending = None
                        })),
                )
            })
            .child(muted(t.info.clone()))
    }
    pub(crate) fn check_transfer(&mut self) {
        let path = std::env::temp_dir().join(format!(
            "papershelf-export-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let b = self.snapshot();
        b.write(&path).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(v.as_object().unwrap().len(), 8);
        let loaded = Bundle::read(&path).unwrap();
        assert_eq!(loaded.font_size, b.font_size);
        assert_eq!(loaded.note_font_size, b.note_font_size);
        let mut old = v.clone();
        old.as_object_mut().unwrap().remove("font_size");
        old.as_object_mut().unwrap().remove("note_font_size");
        let parsed_old = serde_json::from_value::<Bundle>(old).unwrap();
        assert!(parsed_old.font_size.is_none());
        assert!(parsed_old.note_font_size.is_none());
        let mut invalid = b.clone();
        invalid.font_size = Some(99);
        assert!(invalid.validate().is_err());
        let mut invalid_note = b.clone();
        invalid_note.note_font_size = Some(99);
        assert!(invalid_note.validate().is_err());
        fs::remove_file(path).unwrap();
        self.tools.prefs.density = if b.density == 0 { 1 } else { 0 };
        let before = self.tools.prefs.density;
        self.tools.transfer.pending = Some(loaded);
        self.confirm_import();
        assert_eq!(self.tools.prefs.density, b.density);
        self.undo_import();
        assert_eq!(self.tools.prefs.density, before);
        let mut bad = b.clone();
        bad.shortcuts.insert("open".into(), "Ctrl+P".into());
        assert!(bad.validate().is_err());
        bad = b.clone();
        bad.layout.ratio = 1.2;
        assert!(bad.validate().is_err());
        self.use_bundle(b);
    }
}
