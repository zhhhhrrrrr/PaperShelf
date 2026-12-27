use libloading::Library;
use std::{
    ffi::c_void,
    path::{Path, PathBuf},
    ptr,
};
type P = *mut c_void;
pub type Size = (f32, f32);
pub type Rect = [f32; 4];
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Clip {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub full_h: u32,
}
pub fn preview_width(width: u32, ratio: f32) -> u32 {
    width
        .min((4200000.0 / ratio).sqrt() as u32)
        .min((8192. / ratio) as u32)
        .clamp(1, 8192)
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct FsRectF {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct FsQuadPointsF {
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    x3: f32,
    y3: f32,
    x4: f32,
    y4: f32,
}
#[repr(C)]
struct FpdfFileWrite {
    version: i32,
    write_block: unsafe extern "C" fn(*mut FpdfFileWrite, *const c_void, std::ffi::c_ulong) -> i32,
    buf: *mut Vec<u8>,
}
unsafe extern "C" fn write_pdf_block(
    p_this: *mut FpdfFileWrite,
    p_data: *const c_void,
    size: std::ffi::c_ulong,
) -> i32 {
    if p_this.is_null() || p_data.is_null() {
        return 0;
    }
    unsafe {
        let buf = &mut *(*p_this).buf;
        let slice = std::slice::from_raw_parts(p_data as *const u8, size as usize);
        buf.extend_from_slice(slice);
    }
    1
}
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnotKind {
    Text,
    Square,
    Highlight,
    Underline,
    Strikeout,
}
impl AnnotKind {
    pub fn subtype(self) -> i32 {
        match self {
            Self::Text => 1,
            Self::Square => 5,
            Self::Highlight => 9,
            Self::Underline => 10,
            Self::Strikeout => 12,
        }
    }
    pub fn label_from_subtype(sub: u8) -> &'static str {
        match sub {
            1 => "批注",
            5 => "框选",
            9 => "高亮",
            10 => "下划线",
            12 => "删除线",
            _ => "注释",
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct PdfAnnot {
    pub index: usize,
    pub subtype: u8,
    pub rect: Rect,
    pub color: [u8; 4],
    pub contents: String,
    pub id: String,
}
#[derive(Clone, Debug)]
pub struct NewAnnot {
    pub page: usize,
    pub kind: AnnotKind,
    pub rects: Vec<Rect>,
    pub color: [u8; 4],
    pub contents: String,
    pub id: String,
}
pub struct Raster {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub text: String,
    pub boxes: Vec<Rect>,
    pub notes: Vec<String>,
    pub annots: Vec<PdfAnnot>,
}
macro_rules! api {($($name:ident($($a:ty),*) -> $ret:ty;)*)=>{
 #[allow(non_snake_case)]
 struct Api{_lib:Library,$($name:unsafe extern "system" fn($($a),*)->$ret,)*}
 impl Api{unsafe fn load(lib:Library)->Result<Self,libloading::Error>{
  unsafe{Ok(Self{$($name:*lib.get(stringify!($name).as_bytes())?,)*_lib:lib})}
 }}
}}
api! {
 FPDF_InitLibrary()->();
 FPDF_DestroyLibrary()->();
 FPDF_LoadMemDocument64(*const u8,usize,*const u8)->P;
 FPDF_CloseDocument(P)->();
 FPDF_GetPageCount(P)->i32;
 FPDF_GetPageSizeByIndex(P,i32,*mut f64,*mut f64)->i32;
 FPDF_LoadPage(P,i32)->P;
 FPDF_ClosePage(P)->();
 FPDFBitmap_CreateEx(i32,i32,i32,P,i32)->P;
 FPDFBitmap_Destroy(P)->();
 FPDF_RenderPageBitmap(P,P,i32,i32,i32,i32,i32,i32)->();
 FPDFText_LoadPage(P)->P;
 FPDFText_ClosePage(P)->();
 FPDFText_CountChars(P)->i32;
 FPDFText_GetUnicode(P,i32)->u32;
 FPDFText_GetCharBox(P,i32,*mut f64,*mut f64,*mut f64,*mut f64)->i32;
 FPDF_PageToDevice(P,i32,i32,i32,i32,i32,f64,f64,*mut i32,*mut i32)->i32;
 FPDF_DeviceToPage(P,i32,i32,i32,i32,i32,i32,i32,*mut f64,*mut f64)->i32;
 FPDFPage_GetAnnotCount(P)->i32;
 FPDFPage_GetAnnot(P,i32)->P;
 FPDFPage_CreateAnnot(P,i32)->P;
 FPDFPage_RemoveAnnot(P,i32)->i32;
 FPDFPage_CloseAnnot(P)->();
 FPDFPage_GenerateContent(P)->i32;
 FPDFAnnot_GetSubtype(P)->i32;
 FPDFAnnot_GetRect(P,*mut FsRectF)->i32;
 FPDFAnnot_SetRect(P,*const FsRectF)->i32;
 FPDFAnnot_AppendAttachmentPoints(P,*const FsQuadPointsF)->i32;
 FPDFAnnot_GetColor(P,i32,*mut u32,*mut u32,*mut u32,*mut u32)->i32;
 FPDFAnnot_SetColor(P,i32,u32,u32,u32,u32)->i32;
 FPDFAnnot_SetBorder(P,f32,f32,f32)->i32;
 FPDFAnnot_GetStringValue(P,*const u8,*mut u16,u32)->u32;
 FPDFAnnot_SetStringValue(P,*const u8,*const u16)->i32;
 FPDF_SaveAsCopy(P,*mut FpdfFileWrite,std::ffi::c_ulong)->i32;
 FPDFBookmark_GetFirstChild(P,P)->P;
 FPDFBookmark_GetNextSibling(P,P)->P;
 FPDFBookmark_GetTitle(P,*mut u16,u32)->u32;
 FPDFBookmark_GetDest(P,P)->P;
 FPDFDest_GetDestPageIndex(P,P)->i32;
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OutlineItem {
    pub title: String,
    pub page: usize,
    pub level: usize,
}
struct Doc {
    cached: Option<(usize, P, String, Vec<Rect>, Vec<String>, Vec<PdfAnnot>)>,
    path: PathBuf,
    handle: P,
    _bytes: Vec<u8>,
    sizes: Vec<Size>,
}
pub struct Engine {
    api: Api,
    docs: Vec<Doc>,
}
impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            for d in self.docs.drain(..) {
                if let Some((_, page, ..)) = d.cached {
                    (self.api.FPDF_ClosePage)(page)
                }
                (self.api.FPDF_CloseDocument)(d.handle)
            }
            (self.api.FPDF_DestroyLibrary)()
        }
    }
}
impl Engine {
    pub fn retain_visible(&mut self, paths: &[PathBuf]) {
        self.docs.retain(|d| {
            if paths.contains(&d.path) {
                return true;
            }
            unsafe {
                if let Some((_, page, ..)) = &d.cached {
                    (self.api.FPDF_ClosePage)(*page)
                }
                (self.api.FPDF_CloseDocument)(d.handle)
            }
            false
        })
    }
    pub fn new() -> Result<Self, String> {
        let env_dll = std::env::var_os("PAPERSHELF_PDFIUM").map(PathBuf::from);
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        let dll = resolve_pdfium_dll(env_dll.as_deref(), exe_dir.as_deref(), &crate::library::base())
            .ok_or_else(|| {
                "PDFium 不可用：请将 pdfium.dll 放在 PaperShelf-Native.exe 同目录，或设置 PAPERSHELF_PDFIUM".to_owned()
            })?;
        let dll = dll
            .canonicalize()
            .map_err(|e| format!("PDFium 不可用 {e}"))?;
        unsafe {
            let api = Api::load(Library::new(dll).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            (api.FPDF_InitLibrary)();
            Ok(Self { api, docs: vec![] })
        }
    }
    // All handles live on one worker. Keep the backing bytes until CloseDocument.
    fn open(&mut self, path: &Path) -> Result<(), String> {
        if let Some(i) = self.docs.iter().position(|d| d.path == path) {
            self.docs.swap(0, i);
            return Ok(());
        }
        let a = &self.api;
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        unsafe {
            let h = (a.FPDF_LoadMemDocument64)(bytes.as_ptr(), bytes.len(), ptr::null());
            if h.is_null() {
                return Err("PDF 损坏或需要密码".into());
            }
            let n = (a.FPDF_GetPageCount)(h);
            if !(1..=50000).contains(&n) {
                (a.FPDF_CloseDocument)(h);
                return Err("页数异常".into());
            }
            let mut sizes = vec![];
            for i in 0..n {
                let (mut w, mut hgt) = (0., 0.);
                (a.FPDF_GetPageSizeByIndex)(h, i, &mut w, &mut hgt);
                if !(1.0..=100000.0).contains(&w) || !(1.0..=100000.0).contains(&hgt) {
                    (a.FPDF_CloseDocument)(h);
                    return Err("无效页面".into());
                }
                sizes.push((w as f32, hgt as f32))
            }
            if self.docs.len() == 2 {
                let d = self.docs.pop().unwrap();
                if let Some((_, page, ..)) = d.cached {
                    (a.FPDF_ClosePage)(page)
                }
                (a.FPDF_CloseDocument)(d.handle)
            }
            self.docs.insert(
                0,
                Doc {
                    handle: h,
                    path: path.into(),
                    _bytes: bytes,
                    cached: None,
                    sizes,
                },
            );
            Ok(())
        }
    }
    pub fn sizes(&mut self, path: &Path) -> Result<Vec<Size>, String> {
        self.open(path)?;
        Ok(self.docs[0].sizes.clone())
    }
    pub fn page_count(&mut self, path: &Path) -> Result<usize, String> {
        self.open(path)?;
        Ok(self.docs[0].sizes.len())
    }
    pub fn outline(&mut self, path: &Path) -> Result<Vec<OutlineItem>, String> {
        self.open(path)?;
        let handle = self.docs[0].handle;
        let count = self.docs[0].sizes.len();
        let a = &self.api;
        let mut items = Vec::new();
        unsafe {
            let mut stack: Vec<(P, usize)> = Vec::new();
            let mut cur = (a.FPDFBookmark_GetFirstChild)(handle, ptr::null_mut());
            let mut roots = Vec::new();
            while !cur.is_null() && roots.len() < 200 {
                roots.push(cur);
                cur = (a.FPDFBookmark_GetNextSibling)(handle, cur);
            }
            for b in roots.into_iter().rev() {
                stack.push((b, 0));
            }
            while let Some((bm, level)) = stack.pop() {
                if items.len() >= 400 {
                    break;
                }
                let mut buf = [0u16; 256];
                let n = (a.FPDFBookmark_GetTitle)(bm, buf.as_mut_ptr(), 512);
                let title = if n > 2 && n <= 512 {
                    String::from_utf16_lossy(&buf[..n as usize / 2 - 1]).trim().to_owned()
                } else {
                    String::new()
                };
                let dest = (a.FPDFBookmark_GetDest)(handle, bm);
                let page_idx = if !dest.is_null() {
                    (a.FPDFDest_GetDestPageIndex)(handle, dest)
                } else {
                    -1
                };
                if !title.is_empty() && page_idx >= 0 && (page_idx as usize) < count {
                    items.push(OutlineItem { title, page: page_idx as usize, level });
                }
                if level < 3 {
                    let mut child = (a.FPDFBookmark_GetFirstChild)(handle, bm);
                    let mut children = Vec::new();
                    while !child.is_null() && children.len() < 100 {
                        children.push(child);
                        child = (a.FPDFBookmark_GetNextSibling)(handle, child);
                    }
                    for c in children.into_iter().rev() {
                        stack.push((c, level + 1));
                    }
                }
            }
        }
        let _ = count;
        Ok(items)
    }
    pub fn extract_text_and_notes(
        &mut self,
        path: &Path,
        include_text: bool,
        include_notes: bool,
    ) -> Result<(Vec<String>, Vec<(usize, String)>), String> {
        self.open(path)?;
        let count = self.docs[0].sizes.len();
        let handle = self.docs[0].handle;
        let a = &self.api;
        let mut pages = if include_text {
            Vec::with_capacity(count)
        } else {
            Vec::new()
        };
        let mut notes = Vec::new();
        unsafe {
            for i in 0..count {
                let page = (a.FPDF_LoadPage)(handle, i as i32);
                if page.is_null() {
                    if include_text {
                        pages.push(String::new());
                    }
                    continue;
                }
                if include_notes {
                    for k in 0..(a.FPDFPage_GetAnnotCount)(page).min(5000) {
                        let annot = (a.FPDFPage_GetAnnot)(page, k);
                        if annot.is_null() {
                            continue;
                        }
                        let mut buf = [0u16; 2048];
                        let n = (a.FPDFAnnot_GetStringValue)(
                            annot,
                            b"Contents\0".as_ptr(),
                            buf.as_mut_ptr(),
                            4096,
                        );
                        if n > 2 && n <= 4096 {
                            let s = String::from_utf16_lossy(&buf[..n as usize / 2 - 1]);
                            let trimmed = s.trim();
                            if !trimmed.is_empty() {
                                notes.push((i + 1, trimmed.to_owned()));
                            }
                        }
                        (a.FPDFPage_CloseAnnot)(annot);
                    }
                }
                if include_text {
                    let mut text_out = String::new();
                    let text = (a.FPDFText_LoadPage)(page);
                    if !text.is_null() {
                        for k in 0..(a.FPDFText_CountChars)(text).min(250000) {
                            if let Some(c) = char::from_u32((a.FPDFText_GetUnicode)(text, k)) {
                                text_out.push(c);
                            }
                        }
                        (a.FPDFText_ClosePage)(text);
                    }
                    pages.push(text_out);
                }
                (a.FPDF_ClosePage)(page);
            }
        }
        Ok((pages, notes))
    }
    pub fn page(&mut self, path: &Path, i: usize, width: u32) -> Result<Raster, String> {
        self.render(path, i, width, None)
    }
    pub fn render(
        &mut self,
        path: &Path,
        i: usize,
        width: u32,
        clip: Option<Clip>,
    ) -> Result<Raster, String> {
        self.open(path)?;
        let doc = &mut self.docs[0];
        let a = &self.api;
        let &(pw, ph) = doc.sizes.get(i).ok_or("无此页")?;
        let ratio = ph / pw;
        let (w, h, dx, dy, full_w, full_h) = if let Some(c) = clip {
            if c.w == 0
                || c.h == 0
                || c.w > 1536
                || c.h > 1536
                || width > 1_000_000
                || c.full_h > 1_000_000
                || c.x.saturating_add(c.w) > width
                || c.y.saturating_add(c.h) > c.full_h
            {
                return Err("无效的高清区域".into());
            }
            (
                c.w as i32,
                c.h as i32,
                -(c.x as i32),
                -(c.y as i32),
                width as i32,
                c.full_h as i32,
            )
        } else {
            let w = preview_width(width, ratio) as i32;
            let h = (w as f32 * ratio).round().clamp(1., 8192.) as i32;
            (w, h, 0, 0, w, h)
        };
        unsafe {
            // Retain one parsed page per document, and never evict it for text-only searches.
            let reuse = doc.cached.as_ref().is_some_and(|v| v.0 == i);
            if width == 0 && reuse {
                return Ok(Raster {
                    data: vec![],
                    width: 0,
                    height: 0,
                    text: doc.cached.as_ref().unwrap().2.clone(),
                    boxes: vec![],
                    notes: vec![],
                    annots: vec![],
                });
            }
            let page = if reuse {
                doc.cached.as_ref().unwrap().1
            } else {
                (a.FPDF_LoadPage)(doc.handle, i as i32)
            };
            if page.is_null() {
                return Err("无法加载 PDF 页".into());
            }
            let mut out = Raster {
                data: vec![255; (w * h * 4) as usize],
                width: w as u32,
                height: h as u32,
                text: String::new(),
                boxes: vec![],
                notes: vec![],
                annots: vec![],
            };
            if width > 0 {
                let bmp = (a.FPDFBitmap_CreateEx)(w, h, 4, out.data.as_mut_ptr().cast(), w * 4);
                if bmp.is_null() {
                    if !reuse {
                        (a.FPDF_ClosePage)(page);
                    }
                    return Err("无法分配画布".into());
                }
                (a.FPDF_RenderPageBitmap)(bmp, page, dx, dy, full_w, full_h, 0, 1);
                (a.FPDFBitmap_Destroy)(bmp);
                // Text and links belong to the preview. Detail pixels use the full
                // device-space transform with a negative origin into this bitmap.
                if clip.is_some() {
                    if !reuse {
                        (a.FPDF_ClosePage)(page)
                    }
                    return Ok(out);
                }
                if let Some((_, _, text, boxes, notes, annots)) = doc.cached.as_ref().filter(|e| e.0 == i) {
                    out.text = text.clone();
                    out.boxes = boxes.clone();
                    out.notes = notes.clone();
                    out.annots = annots.clone();
                    return Ok(out);
                }
                let device_pt = |x: f64, y: f64| {
                    let (mut dx, mut dy) = (0, 0);
                    (a.FPDF_PageToDevice)(page, 0, 0, w, h, 0, x, y, &mut dx, &mut dy);
                    (dx as f32 / w as f32, dy as f32 / h as f32)
                };
                for k in 0..(a.FPDFPage_GetAnnotCount)(page).min(5000) {
                    let annot = (a.FPDFPage_GetAnnot)(page, k);
                    if annot.is_null() {
                        continue;
                    }
                    let sub = (a.FPDFAnnot_GetSubtype)(annot).clamp(0, 255) as u8;
                    let mut buf = [0u16; 2048];
                    let n = (a.FPDFAnnot_GetStringValue)(
                        annot,
                        b"Contents\0".as_ptr(),
                        buf.as_mut_ptr(),
                        4096,
                    );
                    let contents = if n > 2 && n <= 4096 {
                        String::from_utf16_lossy(&buf[..n as usize / 2 - 1])
                    } else {
                        String::new()
                    };
                    if !contents.is_empty() {
                        out.notes.push(contents.clone());
                    }
                    let mut id_buf = [0u16; 128];
                    let id_n = (a.FPDFAnnot_GetStringValue)(
                        annot,
                        b"NM\0".as_ptr(),
                        id_buf.as_mut_ptr(),
                        256,
                    );
                    let id = if id_n > 2 && id_n <= 256 {
                        String::from_utf16_lossy(&id_buf[..id_n as usize / 2 - 1])
                    } else {
                        format!("p{}-a{}", i, k)
                    };
                    let mut fr = FsRectF::default();
                    let rect = if (a.FPDFAnnot_GetRect)(annot, &mut fr) != 0 {
                        let (x0, y0) = device_pt(fr.left as f64, fr.top as f64);
                        let (x1, y1) = device_pt(fr.right as f64, fr.bottom as f64);
                        [
                            x0.min(x1).clamp(0., 1.),
                            y0.min(y1).clamp(0., 1.),
                            x0.max(x1).clamp(0., 1.),
                            y0.max(y1).clamp(0., 1.),
                        ]
                    } else {
                        [0., 0., 0., 0.]
                    };
                    let (mut r, mut g, mut b, mut al) = (255u32, 224u32, 102u32, 160u32);
                    if (a.FPDFAnnot_GetColor)(annot, 0, &mut r, &mut g, &mut b, &mut al) == 0 {
                        let _ = (a.FPDFAnnot_GetColor)(annot, 1, &mut r, &mut g, &mut b, &mut al);
                    }
                    if matches!(sub, 1 | 5 | 9 | 10 | 11 | 12 | 3) || !contents.is_empty() {
                        out.annots.push(PdfAnnot {
                            index: k as usize,
                            subtype: sub,
                            rect,
                            color: [r as u8, g as u8, b as u8, al as u8],
                            contents,
                            id,
                        });
                    }
                    (a.FPDFPage_CloseAnnot)(annot)
                }
            }
            let text = (a.FPDFText_LoadPage)(page);
            if !text.is_null() {
                let device = |x, y| {
                    let (mut dx, mut dy) = (0, 0);
                    (a.FPDF_PageToDevice)(page, 0, 0, w, h, 0, x, y, &mut dx, &mut dy);
                    (dx as f32 / w as f32, dy as f32 / h as f32)
                };
                for k in 0..(a.FPDFText_CountChars)(text).min(250000) {
                    let Some(c) = char::from_u32((a.FPDFText_GetUnicode)(text, k)) else {
                        continue;
                    };
                    out.text.push(c);
                    if width == 0 {
                        continue;
                    }
                    let (mut l, mut r, mut b, mut t) = (0., 0., 0., 0.);
                    (a.FPDFText_GetCharBox)(text, k, &mut l, &mut r, &mut b, &mut t);
                    let (x, y) = device(l, t);
                    let (xx, yy) = device(r, b);
                    out.boxes.push([x.min(xx), y.min(yy), x.max(xx), y.max(yy)])
                }
                (a.FPDFText_ClosePage)(text)
            }
            if width == 0 {
                (a.FPDF_ClosePage)(page)
            } else if let Some((_, old, ..)) = doc.cached.replace((
                i,
                page,
                out.text.clone(),
                out.boxes.clone(),
                out.notes.clone(),
                out.annots.clone(),
            )) {
                (a.FPDF_ClosePage)(old)
            }
            Ok(out)
        }
    }
    fn evict(&mut self, path: &Path) {
        if let Some(idx) = self.docs.iter().position(|d| d.path == path) {
            let d = self.docs.remove(idx);
            unsafe {
                if let Some((_, page, ..)) = d.cached {
                    (self.api.FPDF_ClosePage)(page);
                }
                (self.api.FPDF_CloseDocument)(d.handle);
            }
        }
    }
    fn save_protected(&mut self, path: &Path, handle: P, expected_pages: i32) -> Result<(), String> {
        let a = &self.api;
        let mut out_bytes: Vec<u8> = Vec::new();
        let mut writer = FpdfFileWrite {
            version: 1,
            write_block: write_pdf_block,
            buf: &mut out_bytes as *mut Vec<u8>,
        };
        let ok = unsafe { (a.FPDF_SaveAsCopy)(handle, &mut writer as *mut FpdfFileWrite, 0) };
        if ok == 0 || out_bytes.is_empty() {
            return Err("PDFium 保存失败，原文件未修改".into());
        }
        unsafe {
            let check = (a.FPDF_LoadMemDocument64)(out_bytes.as_ptr(), out_bytes.len(), ptr::null());
            if check.is_null() {
                return Err("写前校验失败：生成的新 PDF 无法解析，原文件未修改".into());
            }
            let pages = (a.FPDF_GetPageCount)(check);
            (a.FPDF_CloseDocument)(check);
            if pages != expected_pages {
                return Err(format!("写前校验失败：页数不一致 ({pages} != {expected_pages})，原文件未修改"));
            }
        }
        let parent = path.parent().ok_or("无效 PDF 路径")?;
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("paper.pdf");
        let bak_dir = parent.join(".papershelf-annot-bak");
        std::fs::create_dir_all(&bak_dir).map_err(|e| format!("无法创建写前保护备份目录：{e}"))?;
        let bak_path = bak_dir.join(format!("{name}.bak"));
        std::fs::copy(path, &bak_path).map_err(|e| format!("无法创建写前保护备份：{e}"))?;
        let tmp_path = parent.join(format!("{name}.tmp.{}", std::process::id()));
        {
            use std::io::Write;
            let mut f = std::fs::File::create(&tmp_path).map_err(|e| format!("无法创建临时文件：{e}"))?;
            f.write_all(&out_bytes).map_err(|e| format!("写入临时文件失败：{e}"))?;
            f.sync_all().map_err(|e| format!("刷盘失败：{e}"))?;
        }
        if let Err(e) = std::fs::rename(&tmp_path, path) {
            let _ = std::fs::copy(&tmp_path, path).or_else(|e2| {
                let _ = std::fs::copy(&bak_path, path);
                Err(e2)
            });
            let _ = std::fs::remove_file(&tmp_path);
            if std::fs::metadata(path).map_or(true, |m| m.len() == 0) {
                let _ = std::fs::copy(&bak_path, path);
                return Err(format!("替换 PDF 失败（已从保护备份恢复）：{e}"));
            }
        }
        Ok(())
    }
    pub fn add_annotation(&mut self, path: &Path, new: &NewAnnot) -> Result<(), String> {
        if new.rects.is_empty() {
            return Err("批注区域为空".into());
        }
        self.evict(path);
        let bytes = std::fs::read(path).map_err(|e| format!("无法读取原文 PDF：{e}"))?;
        let a = &self.api;
        unsafe {
            let doc = (a.FPDF_LoadMemDocument64)(bytes.as_ptr(), bytes.len(), ptr::null());
            if doc.is_null() {
                return Err("无法加载原文 PDF".into());
            }
            let count = (a.FPDF_GetPageCount)(doc);
            if new.page as i32 >= count {
                (a.FPDF_CloseDocument)(doc);
                return Err("批注页码越界".into());
            }
            let page = (a.FPDF_LoadPage)(doc, new.page as i32);
            if page.is_null() {
                (a.FPDF_CloseDocument)(doc);
                return Err("无法加载目标页".into());
            }
            let annot = (a.FPDFPage_CreateAnnot)(page, new.kind.subtype());
            if annot.is_null() {
                (a.FPDF_ClosePage)(page);
                (a.FPDF_CloseDocument)(doc);
                return Err("无法创建标准 PDF 批注".into());
            }
            let to_page = |nx: f32, ny: f32| -> (f32, f32) {
                let (mut px, mut py) = (0.0f64, 0.0f64);
                (a.FPDF_DeviceToPage)(
                    page,
                    0,
                    0,
                    10000,
                    10000,
                    0,
                    (nx.clamp(0., 1.) * 10000.).round() as i32,
                    (ny.clamp(0., 1.) * 10000.).round() as i32,
                    &mut px,
                    &mut py,
                );
                (px as f32, py as f32)
            };
            let mut min_l = f32::MAX;
            let mut max_r = f32::MIN;
            let mut min_b = f32::MAX;
            let mut max_t = f32::MIN;
            for r in &new.rects {
                let (x0, y0) = to_page(r[0], r[1]);
                let (x1, y1) = to_page(r[2], r[3]);
                let l = x0.min(x1);
                let ri = x0.max(x1);
                let b = y0.min(y1);
                let t = y0.max(y1);
                min_l = min_l.min(l);
                max_r = max_r.max(ri);
                min_b = min_b.min(b);
                max_t = max_t.max(t);
                if matches!(new.kind, AnnotKind::Highlight | AnnotKind::Underline | AnnotKind::Strikeout) {
                    let qp = FsQuadPointsF {
                        x1: l,
                        y1: t,
                        x2: ri,
                        y2: t,
                        x3: l,
                        y3: b,
                        x4: ri,
                        y4: b,
                    };
                    (a.FPDFAnnot_AppendAttachmentPoints)(annot, &qp);
                }
            }
            let bounds = FsRectF {
                left: min_l,
                top: max_t,
                right: max_r,
                bottom: min_b,
            };
            let _ = (a.FPDFAnnot_SetRect)(annot, &bounds);
            let [cr, cg, cb, ca] = new.color;
            let _ = (a.FPDFAnnot_SetColor)(annot, 0, cr as u32, cg as u32, cb as u32, ca as u32);
            if new.kind == AnnotKind::Square {
                let _ = (a.FPDFAnnot_SetBorder)(annot, 0., 0., 2.0);
            }
            if !new.contents.is_empty() {
                let mut u16s: Vec<u16> = new.contents.encode_utf16().collect();
                u16s.push(0);
                let _ = (a.FPDFAnnot_SetStringValue)(annot, b"Contents\0".as_ptr(), u16s.as_ptr());
            }
            if !new.id.is_empty() {
                let mut u16s: Vec<u16> = new.id.encode_utf16().collect();
                u16s.push(0);
                let _ = (a.FPDFAnnot_SetStringValue)(annot, b"NM\0".as_ptr(), u16s.as_ptr());
            }
            (a.FPDFPage_CloseAnnot)(annot);
            let _ = (a.FPDFPage_GenerateContent)(page);
            (a.FPDF_ClosePage)(page);
            let res = self.save_protected(path, doc, count);
            (self.api.FPDF_CloseDocument)(doc);
            res
        }
    }
    pub fn update_annotation(
        &mut self,
        path: &Path,
        page_idx: usize,
        annot_idx: usize,
        contents: &str,
        color: Option<[u8; 4]>,
    ) -> Result<(), String> {
        self.evict(path);
        let bytes = std::fs::read(path).map_err(|e| format!("无法读取原文 PDF：{e}"))?;
        let a = &self.api;
        unsafe {
            let doc = (a.FPDF_LoadMemDocument64)(bytes.as_ptr(), bytes.len(), ptr::null());
            if doc.is_null() {
                return Err("无法加载原文 PDF".into());
            }
            let count = (a.FPDF_GetPageCount)(doc);
            let page = (a.FPDF_LoadPage)(doc, page_idx as i32);
            if page.is_null() {
                (a.FPDF_CloseDocument)(doc);
                return Err("无法加载目标页".into());
            }
            let annot = (a.FPDFPage_GetAnnot)(page, annot_idx as i32);
            if annot.is_null() {
                (a.FPDF_ClosePage)(page);
                (a.FPDF_CloseDocument)(doc);
                return Err("未找到对应批注".into());
            }
            let mut u16s: Vec<u16> = contents.encode_utf16().collect();
            u16s.push(0);
            let _ = (a.FPDFAnnot_SetStringValue)(annot, b"Contents\0".as_ptr(), u16s.as_ptr());
            if let Some([cr, cg, cb, ca]) = color {
                let _ = (a.FPDFAnnot_SetColor)(annot, 0, cr as u32, cg as u32, cb as u32, ca as u32);
            }
            (a.FPDFPage_CloseAnnot)(annot);
            let _ = (a.FPDFPage_GenerateContent)(page);
            (a.FPDF_ClosePage)(page);
            let res = self.save_protected(path, doc, count);
            (self.api.FPDF_CloseDocument)(doc);
            res
        }
    }
    pub fn delete_annotation(
        &mut self,
        path: &Path,
        page_idx: usize,
        annot_idx: usize,
    ) -> Result<(), String> {
        self.evict(path);
        let bytes = std::fs::read(path).map_err(|e| format!("无法读取原文 PDF：{e}"))?;
        let a = &self.api;
        unsafe {
            let doc = (a.FPDF_LoadMemDocument64)(bytes.as_ptr(), bytes.len(), ptr::null());
            if doc.is_null() {
                return Err("无法加载原文 PDF".into());
            }
            let count = (a.FPDF_GetPageCount)(doc);
            let page = (a.FPDF_LoadPage)(doc, page_idx as i32);
            if page.is_null() {
                (a.FPDF_CloseDocument)(doc);
                return Err("无法加载目标页".into());
            }
            let ok = (a.FPDFPage_RemoveAnnot)(page, annot_idx as i32);
            let _ = (a.FPDFPage_GenerateContent)(page);
            (a.FPDF_ClosePage)(page);
            if ok == 0 {
                (a.FPDF_CloseDocument)(doc);
                return Err("删除 PDF 批注失败".into());
            }
            let res = self.save_protected(path, doc, count);
            (self.api.FPDF_CloseDocument)(doc);
            res
        }
    }
}

fn resolve_pdfium_dll(
    env_override: Option<&Path>,
    exe_dir: Option<&Path>,
    base: &Path,
) -> Option<PathBuf> {
    if let Some(p) = env_override {
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    if let Some(dir) = exe_dir {
        let sibling = dir.join("pdfium.dll");
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    let res_dll = base.join("PaperShelf-Resources").join("native").join("pdfium.dll");
    if res_dll.is_file() {
        return Some(res_dll);
    }
    let legacy = base.join("PaperShelf-App/.venv/Lib/site-packages/pypdfium2_raw/pdfium.dll");
    if legacy.is_file() {
        return Some(legacy);
    }
    None
}

#[cfg(test)]
mod tests {
    static PDF_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());
    use super::*;

    #[test]
    fn resolve_pdfium_dll_prefers_exe_sibling_over_legacy_venv() {
        let dir = std::env::temp_dir().join(format!("ps_pdfium_res_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let exe_dir = dir.join("bin");
        let base_dir = dir.join("root");
        let legacy_dir = base_dir.join("PaperShelf-App/.venv/Lib/site-packages/pypdfium2_raw");
        std::fs::create_dir_all(&exe_dir).unwrap();
        std::fs::create_dir_all(&legacy_dir).unwrap();
        let legacy_dll = legacy_dir.join("pdfium.dll");
        std::fs::write(&legacy_dll, b"legacy").unwrap();
        assert_eq!(resolve_pdfium_dll(None, Some(&exe_dir), &base_dir), Some(legacy_dll.clone()));
        let sibling_dll = exe_dir.join("pdfium.dll");
        std::fs::write(&sibling_dll, b"sibling").unwrap();
        assert_eq!(resolve_pdfium_dll(None, Some(&exe_dir), &base_dir), Some(sibling_dll));
        let env_dll = dir.join("custom.dll");
        std::fs::write(&env_dll, b"env").unwrap();
        assert_eq!(resolve_pdfium_dll(Some(&env_dll), Some(&exe_dir), &base_dir), Some(env_dll));
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn pdfium_annotation() {
        let _lock = PDF_TEST.lock().unwrap();
        let Some(path) = std::env::var_os("PAPERSHELF_ANNOT_FIXTURE") else {
            return;
        };
        let mut engine = Engine::new().unwrap();
        let path = Path::new(&path);
        for width in [700, 1100] {
            let page = engine.page(path, 0, width).unwrap();
            assert!(page.notes.iter().any(|v| v.contains("测试批注")));
            assert!(page.text.contains("Sample"));
            assert_eq!(page.boxes.len(), page.text.chars().count())
        }
    }

    #[test]
    fn check_zoom() {
        let _lock = PDF_TEST.lock().unwrap();
        let Some(folder) = std::env::var_os("PAPERSHELF_ZOOM_FIXTURE") else {
            return;
        };
        let mut engine = Engine::new().unwrap();
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if path.extension().and_then(|x| x.to_str()) != Some("pdf") {
                continue;
            }
            let base = engine.page(&path, 0, 1400).unwrap();
            let region = Clip {
                x: 311,
                y: 60,
                w: 710,
                h: 405,
                full_h: base.height,
            };
            let raster = engine.render(&path, 0, 1400, Some(region)).unwrap();
            let mut difference = 0u64;
            for y in 0..region.h {
                let start = (((y + region.y) * base.width + region.x) * 4) as usize;
                let line = &base.data[start..start + (region.w * 4) as usize];
                let offset = (y * region.w * 4) as usize;
                difference += line
                    .iter()
                    .zip(&raster.data[offset..])
                    .map(|(l, r)| l.abs_diff(*r) as u64)
                    .sum::<u64>();
            }
            assert!(
                difference < raster.data.len() as u64,
                "clip alignment {difference}"
            );
            let fw = 6090;
            let fh = (base.height as f32 * fw as f32 / 1400.).round() as u32;
            let old = engine.page(&path, 0, fw).unwrap();
            let clip = Clip {
                x: 450,
                y: 405,
                w: 1000,
                h: 370,
                full_h: fh,
            };
            let hd = engine.render(&path, 0, fw, Some(clip)).unwrap();
            assert!(hd.data.iter().any(|c| *c < 100));
            assert!(old.width < fw);
            println!(
                "preview={} full={} clip={}x{} mean error {:.3}",
                old.width,
                fw,
                hd.width,
                hd.height,
                difference as f64 / raster.data.len() as f64
            );
        }
    }

    #[test]
    fn pdfium_write_edit_delete_annotation_and_recovery() {
        let _lock = PDF_TEST.lock().unwrap();
        let Some(src) = std::env::var_os("PAPERSHELF_ANNOT_FIXTURE") else {
            return;
        };
        let dir = std::env::temp_dir().join(format!(
            "ps-annot-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let copy = dir.join("sample.pdf");
        std::fs::copy(&src, &copy).unwrap();
        let mut engine = Engine::new().unwrap();
        let before = engine.page(&copy, 0, 800).unwrap().annots.len();
        for (kind, id, note) in [
            (AnnotKind::Highlight, "ann-hl-1", "重点高亮"),
            (AnnotKind::Underline, "ann-ul-1", "方法下划线"),
            (AnnotKind::Strikeout, "ann-so-1", "删除线备注"),
            (AnnotKind::Square, "ann-sq-1", "框选图区"),
            (AnnotKind::Text, "ann-tx-1", "独立批注"),
        ] {
            engine
                .add_annotation(
                    &copy,
                    &NewAnnot {
                        page: 0,
                        kind,
                        rects: vec![[0.12, 0.18, 0.48, 0.24]],
                        color: [0xff, 0xe0, 0x66, 0x99],
                        contents: note.into(),
                        id: id.into(),
                    },
                )
                .unwrap();
        }
        assert!(dir.join(".papershelf-annot-bak").join("sample.pdf.bak").exists());
        let after_add = engine.page(&copy, 0, 800).unwrap();
        assert_eq!(after_add.annots.len(), before + 5);
        assert!(after_add.annots.iter().any(|a| a.id == "ann-hl-1" && a.subtype == 9 && a.contents == "重点高亮"));
        assert!(after_add.annots.iter().any(|a| a.id == "ann-ul-1" && a.subtype == 10));
        assert!(after_add.annots.iter().any(|a| a.id == "ann-so-1" && a.subtype == 12));
        assert!(after_add.annots.iter().any(|a| a.id == "ann-sq-1" && a.subtype == 5));
        assert!(after_add.annots.iter().any(|a| a.id == "ann-tx-1" && a.subtype == 1));
        let hl_idx = after_add.annots.iter().find(|a| a.id == "ann-hl-1").unwrap().index;
        engine
            .update_annotation(&copy, 0, hl_idx, "修改后的批注内容", Some([0x74, 0xc0, 0xfc, 0x99]))
            .unwrap();
        let after_edit = engine.page(&copy, 0, 800).unwrap();
        assert!(after_edit.annots.iter().any(|a| a.id == "ann-hl-1" && a.contents == "修改后的批注内容"));
        let del_idx = after_edit.annots.iter().find(|a| a.id == "ann-sq-1").unwrap().index;
        engine.delete_annotation(&copy, 0, del_idx).unwrap();
        let after_del = engine.page(&copy, 0, 800).unwrap();
        assert_eq!(after_del.annots.len(), before + 4);
        assert!(!after_del.annots.iter().any(|a| a.id == "ann-sq-1"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
