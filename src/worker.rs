use crate::pdf::{Engine, OutlineItem, Raster, Size};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub path: PathBuf,
    pub index: usize,
    pub width: u32,
    pub clip: Option<crate::pdf::Clip>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FindOptions {
    pub whole_word: bool,
    pub case_sensitive: bool,
    pub cross_line: bool,
}

impl Default for FindOptions {
    fn default() -> Self {
        Self {
            whole_word: false,
            case_sensitive: false,
            cross_line: true,
        }
    }
}

pub enum Job {
    Retain(Vec<PathBuf>),
    Open(PathBuf),
    Outline(PathBuf),
    Paint(Key, Arc<AtomicU64>, u64),
    Find(PathBuf, String, FindOptions, Arc<AtomicU64>, u64),
    AddAnnot(PathBuf, crate::pdf::NewAnnot),
    UpdateAnnot(PathBuf, usize, usize, String, Option<[u8; 4]>),
    DeleteAnnot(PathBuf, usize, usize),
    ScanAnnots(PathBuf),
    CaptureRegion(PathBuf, usize, [f32; 4], usize, usize),
}

pub enum Done {
    Open(PathBuf, Result<Vec<Size>, String>),
    Outline(PathBuf, Vec<OutlineItem>),
    Paint(Key, Result<Raster, String>),
    Found(Arc<AtomicU64>, u64, String, Result<Vec<Hit>, String>),
    AnnotSaved(PathBuf, Result<(), String>),
    Annots(PathBuf, Vec<(usize, crate::pdf::PdfAnnot)>),
    Captured(usize, usize, usize, [f32; 4], Result<Vec<u8>, String>),
    Error(String),
}

pub fn run() -> (async_channel::Sender<Job>, async_channel::Receiver<Done>) {
    let (tx, rx) = async_channel::unbounded();
    let (out, events) = async_channel::unbounded();
    std::thread::spawn(move || {
        let mut pdf = match Engine::new() {
            Ok(e) => e,
            Err(e) => {
                let _ = out.send_blocking(Done::Error(e));
                return;
            }
        };
        // Yield to queued page renders between text-only scans.
        let mut scans = std::collections::VecDeque::<Scan>::new();
        loop {
            let job = if scans.is_empty() {
                let Ok(job) = rx.recv_blocking() else { break };
                job
            } else if let Ok(job) = rx.try_recv() {
                job
            } else {
                let mut scan = scans.pop_front().unwrap();
                if scan.rev.load(Ordering::Relaxed) != scan.ticket {
                    continue;
                }
                let page = scan.page;
                let result = match pdf.page(&scan.path, page, 0) {
                    Ok(r) => {
                        collect_hits(&r.text, &scan.query, page, scan.opts, &mut scan.hits);
                        scan.page += 1;
                        if scan.page < scan.total {
                            scans.push_back(scan);
                            continue;
                        }
                        Ok(scan.hits)
                    }
                    Err(e) => Err(e),
                };
                if out
                    .send_blocking(Done::Found(scan.rev, scan.ticket, scan.query, result))
                    .is_err()
                {
                    break;
                }
                continue;
            };
            let result = match job {
                Job::Retain(paths) => {
                    pdf.retain_visible(&paths);
                    continue;
                }
                Job::Open(p) => {
                    let s = pdf.sizes(&p);
                    Done::Open(p, s)
                }
                Job::Outline(p) => {
                    let items = pdf.outline(&p).unwrap_or_default();
                    Done::Outline(p, items)
                }
                Job::Paint(k, rev, ticket) => {
                    if rev.load(Ordering::Relaxed) != ticket {
                        continue;
                    }
                    let r = pdf.render(&k.path, k.index, k.width, k.clip);
                    if rev.load(Ordering::Relaxed) != ticket {
                        continue;
                    }
                    Done::Paint(k, r)
                }
                Job::Find(path, query, opts, rev, ticket) => {
                    if rev.load(Ordering::Relaxed) != ticket {
                        continue;
                    }
                    match pdf.sizes(&path) {
                        Ok(s) if !s.is_empty() => {
                            scans.push_back(Scan {
                                path,
                                query,
                                opts,
                                rev,
                                ticket,
                                page: 0,
                                total: s.len(),
                                hits: vec![],
                            });
                            continue;
                        }
                        Ok(_) => Done::Found(rev, ticket, query, Ok(vec![])),
                        Err(e) => Done::Found(rev, ticket, query, Err(e)),
                    }
                }
                Job::AddAnnot(p, new) => {
                    let r = pdf.add_annotation(&p, &new);
                    Done::AnnotSaved(p, r)
                }
                Job::UpdateAnnot(p, page, idx, contents, color) => {
                    let r = pdf.update_annotation(&p, page, idx, &contents, color);
                    Done::AnnotSaved(p, r)
                }
                Job::DeleteAnnot(p, page, idx) => {
                    let r = pdf.delete_annotation(&p, page, idx);
                    Done::AnnotSaved(p, r)
                }
                Job::ScanAnnots(p) => {
                    let mut all = Vec::new();
                    if let Ok(sizes) = pdf.sizes(&p) {
                        for idx in 0..sizes.len() {
                            if let Ok(r) = pdf.page(&p, idx, 0) {
                                for a in r.annots {
                                    all.push((idx, a));
                                }
                            }
                        }
                    }
                    Done::Annots(p, all)
                }
                Job::CaptureRegion(path, page, rect, mode, paper_id) => {
                    let res = (|| -> Result<Vec<u8>, String> {
                        let sizes = pdf.sizes(&path)?;
                        let (pw, ph) = *sizes.get(page).ok_or_else(|| "页码超出范围".to_owned())?;
                        let full_w = 2400u32;
                        let full_h = ((full_w as f32) * (ph / pw.max(1.))).round().max(1.) as u32;
                        let x0 = rect[0].min(rect[2]).clamp(0., 1.);
                        let y0 = rect[1].min(rect[3]).clamp(0., 1.);
                        let x1 = rect[0].max(rect[2]).clamp(0., 1.);
                        let y1 = rect[1].max(rect[3]).clamp(0., 1.);
                        let cx = (x0 * full_w as f32).floor() as u32;
                        let cy = (y0 * full_h as f32).floor() as u32;
                        let cw = ((x1 - x0) * full_w as f32).ceil().max(8.) as u32;
                        let ch = ((y1 - y0) * full_h as f32).ceil().max(8.) as u32;
                        let clip = crate::pdf::Clip {
                            x: cx.min(full_w.saturating_sub(1)),
                            y: cy.min(full_h.saturating_sub(1)),
                            w: cw.min(full_w.saturating_sub(cx)).max(1),
                            h: ch.min(full_h.saturating_sub(cy)).max(1),
                            full_h,
                        };
                        let raster = pdf.render(&path, page, full_w, Some(clip))?;
                        let mut rgba = raster.data;
                        for px_chunk in rgba.chunks_exact_mut(4) {
                            px_chunk.swap(0, 2);
                        }
                        let mut png_bytes = Vec::new();
                        use image::ImageEncoder;
                        let enc = image::codecs::png::PngEncoder::new(&mut png_bytes);
                        enc.write_image(
                            &rgba,
                            raster.width,
                            raster.height,
                            image::ExtendedColorType::Rgba8,
                        )
                        .map_err(|e| format!("PNG 编码失败：{e}"))?;
                        Ok(png_bytes)
                    })();
                    Done::Captured(paper_id, mode, page, rect, res)
                }
            };
            if out.send_blocking(result).is_err() {
                break;
            }
        }
    });
    (tx, events)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub page: usize,
    pub first: usize,
    pub last: usize,
}

struct Scan {
    path: PathBuf,
    query: String,
    opts: FindOptions,
    rev: Arc<AtomicU64>,
    ticket: u64,
    page: usize,
    total: usize,
    hits: Vec<Hit>,
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn collect_hits(text: &str, query: &str, page: usize, opts: FindOptions, out: &mut Vec<Hit>) {
    if query.is_empty() {
        return;
    }
    let orig_chars: Vec<char> = text.chars().collect();
    let mut norm = String::with_capacity(text.len());
    let mut norm_to_orig: Vec<usize> = Vec::with_capacity(orig_chars.len());

    let mut i = 0;
    while i < orig_chars.len() {
        let c = orig_chars[i];
        if opts.cross_line {
            // Join hyphenated word breaks across newlines: "decod-\ning" -> "decoding"
            if c == '-' && i + 1 < orig_chars.len() {
                let mut j = i + 1;
                if orig_chars[j] == '\r' {
                    j += 1;
                }
                if j < orig_chars.len() && orig_chars[j] == '\n' {
                    i = j + 1;
                    continue;
                }
            }
            if c == '\r' {
                i += 1;
                continue;
            }
            if c == '\n' {
                if !norm.ends_with(' ') {
                    norm.push(' ');
                    norm_to_orig.push(i);
                }
                i += 1;
                continue;
            }
        }
        if opts.case_sensitive {
            norm.push(c);
            norm_to_orig.push(i);
        } else {
            for lc in c.to_lowercase() {
                norm.push(lc);
                norm_to_orig.push(i);
            }
        }
        i += 1;
    }

    let needle = if opts.case_sensitive {
        query.to_owned()
    } else {
        query.to_lowercase()
    };
    if needle.is_empty() {
        return;
    }

    let norm_chars: Vec<char> = norm.chars().collect();
    let needle_len = needle.chars().count();
    let mut byte_to_char = vec![0usize; norm.len() + 1];
    for (ci, (bi, _)) in norm.char_indices().enumerate() {
        byte_to_char[bi] = ci;
    }
    byte_to_char[norm.len()] = norm_chars.len();

    for (byte, _) in norm.match_indices(&needle) {
        let start_ci = byte_to_char[byte];
        let end_ci = start_ci + needle_len;
        if end_ci == 0 || end_ci > norm_to_orig.len() {
            continue;
        }
        if opts.whole_word {
            let before_ok = start_ci == 0 || !is_word_char(norm_chars[start_ci - 1]);
            let after_ok = end_ci >= norm_chars.len() || !is_word_char(norm_chars[end_ci]);
            if !before_ok || !after_ok {
                continue;
            }
        }
        let first = norm_to_orig[start_ci];
        let last = norm_to_orig[end_ci - 1];
        out.push(Hit { page, first, last });
    }
}

#[cfg(test)]
mod tests {
    use super::{FindOptions, Hit, collect_hits};

    #[test]
    fn occurrence_offsets() {
        let mut h = vec![];
        let opts = FindOptions::default();
        collect_hits("中ABC abc", "abc", 0, opts, &mut h);
        collect_hits("无", "abc", 1, opts, &mut h);
        collect_hits("İabc", "abc", 2, opts, &mut h);
        assert_eq!(
            h,
            vec![
                Hit {
                    page: 0,
                    first: 1,
                    last: 3
                },
                Hit {
                    page: 0,
                    first: 5,
                    last: 7
                },
                Hit {
                    page: 2,
                    first: 1,
                    last: 3
                }
            ]
        );
    }

    #[test]
    fn find_whole_word_case_and_cross_line() {
        let mut h = vec![];
        let opts = FindOptions {
            whole_word: true,
            case_sensitive: true,
            cross_line: true,
        };
        collect_hits("EEG eeg EEGNet", "EEG", 0, opts, &mut h);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0], Hit { page: 0, first: 0, last: 2 });

        let mut h2 = vec![];
        collect_hits("neural\ndecod-\ning model", "neural decoding", 1, FindOptions::default(), &mut h2);
        assert_eq!(h2.len(), 1);
        assert_eq!(h2[0].page, 1);
        assert_eq!(h2[0].first, 0);
        assert_eq!(h2[0].last, 16);
    }
}
