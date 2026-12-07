//! App icons: the AM catalog's and the curated list's PNGs on GitHub, eep's
//! icons as `data:` URLs (PNG or SVG), the demo's files. Nothing here runs on
//! the UI thread: a card asks while the view is built ([`Icons::show`]), the
//! ask travels down a channel, [`subscription`] brings the asks to `update` in
//! batches, and [`Icons::wanted`] starts one task per new icon — the download
//! (at most [`FETCHES`] at once), the decode and the resize to the device
//! pixels the card draws at happen on workers. The page drew a 404 as the
//! app's initial; so does this (a miss is remembered on disk for a day).
//!
//! **On disk.** Downloads are kept in Komble's cache folder
//! (`$XDG_CACHE_HOME/io.github.komble.arch/icons/`, named by a hash of the
//! address): WebKit's HTTP cache did that job for the Tauri page.
//!
//! **In memory.** Decoded pixels, bounded by [`BUDGET`] bytes. Every
//! [`Icons::show`] stamps the entry it draws with a tick; over the bound the
//! entries drawn longest ago go, never one the latest pass drew (ewe Files'
//! lesson: a cache that evicts by load time thrashes when the screen holds
//! more than it does).

use std::cell::Cell;
use std::collections::HashMap;
#[cfg(test)]
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use base64::Engine;
use ewe::iced::futures::{SinkExt, Stream};
use ewe::iced::widget::image::Handle;
use ewe::iced::{Subscription, Task};
use tokio::sync::{Semaphore, mpsc};

/// Decoded icon pixels kept beyond what the latest pass drew.
pub const BUDGET: usize = 24 * 1024 * 1024;
/// Downloads at once.
pub const FETCHES: usize = 6;
/// A miss (404, an unreadable picture) is not asked for again for this long.
const MISS_FOR: Duration = Duration::from_secs(24 * 3600);
/// The largest icon file taken (the AM icons are a few KB; eep caps at 96 KB).
const MAX_BYTES: usize = 4 * 1024 * 1024;
/// What the disk cache of icons may weigh: the start prunes the least
/// recently used above it ([`prune`]; ~4 000 of the catalog's icons).
pub const DISK_MAX: u64 = 64 * 1024 * 1024;
/// A half-written download older than this is a crash's leftover.
const TMP_FOR: Duration = Duration::from_secs(3600);

/// An icon at a size: its address and the device pixels of its side.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Want {
    pub src: String,
    pub px: u32,
}

/// What a worker answered: the pixels and their bytes, or none.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub want: Want,
    pub icon: Option<(Handle, usize)>,
}

enum Entry {
    Loading,
    Ready {
        handle: Handle,
        bytes: usize,
        drawn: Cell<u64>,
    },
    Failed,
}

/// The app's icons.
pub struct Icons {
    entries: HashMap<Want, Entry>,
    bytes: usize,
    tick: Cell<u64>,
    /// The tick the latest pass started at: entries stamped at or above it
    /// are on screen.
    floor: Cell<u64>,
    /// Where downloads are kept; `None` = nowhere (tests).
    cache: Option<PathBuf>,
}

impl std::fmt::Debug for Icons {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Icons")
            .field("entries", &self.entries.len())
            .field("bytes", &self.bytes)
            .finish()
    }
}

impl Icons {
    pub fn new(cache: Option<PathBuf>) -> Icons {
        Icons {
            entries: HashMap::new(),
            bytes: 0,
            tick: Cell::new(1),
            floor: Cell::new(1),
            cache,
        }
    }

    /// A new view pass begins: what it draws is "on screen".
    pub fn begin_pass(&self) {
        let t = self.tick.get() + 1;
        self.tick.set(t);
        self.floor.set(t);
    }

    /// The icon `src` at `px` device pixels, if it is ready; asks for it when
    /// nobody has. `None` = draw the fallback (the initial, the glyph).
    pub fn show(&self, src: &str, px: u32) -> Option<Handle> {
        if src.is_empty() {
            return None;
        }
        let w = Want {
            src: src.to_string(),
            px,
        };
        match self.entries.get(&w) {
            Some(Entry::Ready { handle, drawn, .. }) => {
                drawn.set(self.tick.get());
                Some(handle.clone())
            }
            Some(Entry::Loading) | Some(Entry::Failed) => None,
            None => {
                want(w);
                None
            }
        }
    }

    /// Start the loads asked for that are not under way.
    pub fn wanted(&mut self, wants: Vec<Want>) -> Task<Loaded> {
        let mut tasks = Vec::new();
        for w in wants {
            if self.entries.contains_key(&w) {
                continue;
            }
            self.entries.insert(w.clone(), Entry::Loading);
            let cache = self.cache.clone();
            tasks.push(Task::perform(load(w.clone(), cache), move |icon| Loaded {
                want: w.clone(),
                icon,
            }));
        }
        Task::batch(tasks)
    }

    /// A worker answered.
    pub fn loaded(&mut self, l: Loaded) {
        match l.icon {
            Some((handle, bytes)) => {
                self.bytes += bytes;
                self.entries.insert(
                    l.want,
                    Entry::Ready {
                        handle,
                        bytes,
                        drawn: Cell::new(self.tick.get()),
                    },
                );
                self.trim();
            }
            None => {
                self.entries.insert(l.want, Entry::Failed);
            }
        }
    }

    /// Over the budget: let go of what was drawn longest ago, never of what the
    /// latest pass drew.
    fn trim(&mut self) {
        if self.bytes <= BUDGET {
            return;
        }
        let floor = self.floor.get();
        let mut old: Vec<(u64, Want, usize)> = self
            .entries
            .iter()
            .filter_map(|(w, e)| match e {
                Entry::Ready { drawn, bytes, .. } if drawn.get() < floor => {
                    Some((drawn.get(), w.clone(), *bytes))
                }
                _ => None,
            })
            .collect();
        old.sort();
        for (_, w, bytes) in old {
            if self.bytes <= BUDGET {
                break;
            }
            self.entries.remove(&w);
            self.bytes -= bytes;
        }
    }

    /// Decoded bytes held.
    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

// ---------------------------------------------------------------------------
// The asks channel
// ---------------------------------------------------------------------------

struct Chan {
    tx: mpsc::UnboundedSender<Want>,
    rx: Mutex<Option<mpsc::UnboundedReceiver<Want>>>,
}

fn chan() -> &'static Chan {
    static CHAN: OnceLock<Chan> = OnceLock::new();
    CHAN.get_or_init(|| {
        let (tx, rx) = mpsc::unbounded_channel();
        Chan {
            tx,
            rx: Mutex::new(Some(rx)),
        }
    })
}

fn want(w: Want) {
    let _ = chan().tx.send(w);
}

/// The icons asked for since the last batch, deduplicated.
pub fn subscription() -> Subscription<Vec<Want>> {
    Subscription::run(stream)
}

fn stream() -> impl Stream<Item = Vec<Want>> {
    ewe::iced::stream::channel(
        4,
        async |mut out: ewe::iced::futures::channel::mpsc::Sender<Vec<Want>>| {
            let rx = chan().rx.lock().ok().and_then(|mut g| g.take());
            let Some(mut rx) = rx else {
                return std::future::pending().await;
            };
            while let Some(first) = rx.recv().await {
                let mut batch = vec![first];
                while let Ok(w) = rx.try_recv() {
                    batch.push(w);
                }
                batch.sort();
                batch.dedup();
                if out.send(batch).await.is_err() {
                    break;
                }
            }
        },
    )
}

// ---------------------------------------------------------------------------
// Loading (workers)
// ---------------------------------------------------------------------------

fn fetches() -> &'static Semaphore {
    static S: OnceLock<Semaphore> = OnceLock::new();
    S.get_or_init(|| Semaphore::new(FETCHES))
}

/// A stable name for an address (FNV-1a, 64 bits): the file in the cache.
fn file_name(src: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in src.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn recent(path: &Path, within: Duration) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|d| d < within)
}

async fn load(w: Want, cache: Option<PathBuf>) -> Option<(Handle, usize)> {
    let bytes = bytes_of(&w.src, cache.as_deref()).await?;
    let px = w.px.max(1);
    tokio::task::spawn_blocking(move || decode(&bytes, px))
        .await
        .ok()
        .flatten()
}

/// The icon's file bytes: a `data:` URL decoded, a file read, or a download
/// (from the disk cache when it has it).
async fn bytes_of(src: &str, cache: Option<&Path>) -> Option<Vec<u8>> {
    if let Some(rest) = src.strip_prefix("data:") {
        let (meta, data) = rest.split_once(',')?;
        return if meta.ends_with(";base64") {
            base64::engine::general_purpose::STANDARD
                .decode(data.trim())
                .ok()
        } else {
            Some(data.as_bytes().to_vec())
        };
    }
    if src.starts_with('/') || src.starts_with("file://") {
        let path = PathBuf::from(src.strip_prefix("file://").unwrap_or(src));
        return tokio::task::spawn_blocking(move || std::fs::read(path).ok())
            .await
            .ok()
            .flatten();
    }
    if !src.starts_with("https://") && !src.starts_with("http://") {
        return None;
    }
    let dir = cache.map(|c| c.join("icons"));
    let (hit, miss) = match &dir {
        Some(d) => {
            let n = file_name(src);
            (Some(d.join(&n)), Some(d.join(format!("{n}.miss"))))
        }
        None => (None, None),
    };
    if let Some(hit) = hit.clone() {
        let read = tokio::task::spawn_blocking(move || {
            let b = std::fs::read(&hit).ok()?;
            // used now: the prune keeps the icons people look at
            if let Ok(f) = std::fs::File::options().write(true).open(&hit) {
                let _ = f.set_modified(SystemTime::now());
            }
            Some(b)
        })
        .await
        .ok()
        .flatten();
        if let Some(b) = read {
            return Some(b);
        }
    }
    if let Some(m) = &miss
        && recent(m, MISS_FOR)
    {
        return None;
    }
    let _permit = fetches().acquire().await.ok()?;
    let got = async {
        let r = komble_core::util::client().get(src).send().await.ok()?;
        if !r.status().is_success() {
            return None;
        }
        let b = r.bytes().await.ok()?;
        (b.len() <= MAX_BYTES).then(|| b.to_vec())
    }
    .await;
    if let (Some(d), Some(hit), Some(miss)) = (dir, hit, miss) {
        let keep = got.clone();
        let _ = tokio::task::spawn_blocking(move || keep_on_disk(&d, &hit, &miss, keep.as_deref()))
            .await;
    }
    got
}

/// A download's outcome in the disk cache: the bytes under the address's
/// name (written aside, then renamed into place), or a miss marker.
fn keep_on_disk(dir: &Path, hit: &Path, miss: &Path, got: Option<&[u8]>) {
    let _ = std::fs::create_dir_all(dir);
    match got {
        Some(b) => {
            let tmp = dir.join(tmp_name());
            if std::fs::write(&tmp, b).is_ok() {
                let _ = std::fs::rename(&tmp, hit);
            }
            let _ = std::fs::remove_file(miss);
        }
        None => {
            let _ = std::fs::write(miss, b"");
        }
    }
}

/// A half-written download's name, its own for every download: with one
/// `.{pid}.tmp` for all of them, two finishing at once renamed one's bytes
/// into the other's place, and the cache kept Spotify's icon as LM Studio's.
/// Starts with `.` and ends in `.tmp`, as [`prune`] looks for.
fn tmp_name() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    format!(".{}.{n}.tmp", std::process::id())
}

/// Keep the disk cache (`<cache>/icons`) in bounds: `.miss` markers older
/// than a day and half-written downloads older than an hour go, then the
/// least recently used icons (a hit renews a file's time) until the rest
/// weigh at most `max` bytes. Blocking: the start runs it on a worker.
/// Returns how many files went.
pub fn prune(dir: &Path, max: u64, now: SystemTime) -> usize {
    let Ok(read) = std::fs::read_dir(dir) else {
        return 0;
    };
    let age = |m: &std::fs::Metadata| {
        m.modified()
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .unwrap_or_default()
    };
    let mut gone = 0;
    let mut icons: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    for e in read.flatten() {
        let Ok(m) = e.metadata() else { continue };
        if !m.is_file() {
            continue;
        }
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        let stale = if name.ends_with(".miss") {
            Some(age(&m) > MISS_FOR)
        } else if name.starts_with('.') && name.ends_with(".tmp") {
            Some(age(&m) > TMP_FOR)
        } else {
            None
        };
        match stale {
            Some(true) => {
                if std::fs::remove_file(&path).is_ok() {
                    gone += 1;
                }
            }
            Some(false) => {}
            None => icons.push((m.modified().unwrap_or(now), m.len(), path)),
        }
    }
    let mut total: u64 = icons.iter().map(|(_, n, _)| n).sum();
    if total > max {
        icons.sort_by_key(|(t, _, _)| *t);
        for (_, n, path) in icons {
            if total <= max {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                total -= n;
                gone += 1;
            }
        }
    }
    gone
}

/// Decode `bytes` (PNG, JPEG, WebP, GIF, BMP, ICO or SVG) into a square of
/// `px` device pixels, the picture contained (`object-fit: contain`).
pub fn decode(bytes: &[u8], px: u32) -> Option<(Handle, usize)> {
    let rgba = if looks_like_svg(bytes) {
        svg(bytes, px)?
    } else {
        raster(bytes, px)?
    };
    let len = rgba.len();
    Some((Handle::from_rgba(px, px, rgba), len))
}

fn looks_like_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(512)];
    let s = String::from_utf8_lossy(head);
    s.contains("<svg") || s.trim_start().starts_with("<?xml")
}

fn raster(bytes: &[u8], px: u32) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    // contain: the longer side fills the square, centred
    let scale = px as f32 / w.max(h) as f32;
    let (nw, nh) = (
        ((w as f32 * scale).round() as u32).max(1),
        ((h as f32 * scale).round() as u32).max(1),
    );
    let small = image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Lanczos3);
    let mut out = image::RgbaImage::new(px, px);
    image::imageops::overlay(
        &mut out,
        &small,
        i64::from((px - nw) / 2),
        i64::from((px - nh) / 2),
    );
    Some(out.into_raw())
}

fn svg(bytes: &[u8], px: u32) -> Option<Vec<u8>> {
    use resvg::{tiny_skia, usvg};
    // no system fonts: an icon's text is not worth a font scan on any thread
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let scale = px as f32 / size.width().max(size.height());
    let mut pixmap = tiny_skia::Pixmap::new(px, px)?;
    let dx = (px as f32 - size.width() * scale) / 2.0;
    let dy = (px as f32 - size.height() * scale) / 2.0;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, dx, dy),
        &mut pixmap.as_mut(),
    );
    // tiny-skia keeps premultiplied alpha; iced takes straight RGBA
    let mut data = pixmap.take();
    for p in data.as_chunks_mut::<4>().0 {
        let a = p[3];
        if a != 0 && a != 255 {
            for c in &mut p[..3] {
                *c = ((u16::from(*c) * 255 + u16::from(a) / 2) / u16::from(a)) as u8;
            }
        }
    }
    Some(data)
}

/// Icons asked for during a test (the channel has no reader there).
#[cfg(test)]
pub fn drain() -> HashSet<Want> {
    let mut got = HashSet::new();
    if let Ok(mut g) = chan().rx.lock()
        && let Some(rx) = g.as_mut()
    {
        while let Ok(w) = rx.try_recv() {
            got.insert(w);
        }
    }
    got
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([10, 20, 30, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn the_disk_cache_keeps_its_bounds_and_its_newest_icons() {
        let dir = tempfile::tempdir().unwrap();
        let now = SystemTime::now();
        let file = |name: &str, bytes: usize, age_s: u64| {
            let p = dir.path().join(name);
            std::fs::write(&p, vec![0u8; bytes]).unwrap();
            let f = std::fs::File::options().write(true).open(&p).unwrap();
            f.set_modified(now - Duration::from_secs(age_s)).unwrap();
        };
        // four icons of 100 bytes, oldest first; misses and leftovers
        file("aaaaaaaaaaaaaaaa", 100, 400);
        file("bbbbbbbbbbbbbbbb", 100, 300);
        file("cccccccccccccccc", 100, 200);
        file("dddddddddddddddd", 100, 100);
        file("eeeeeeeeeeeeeeee.miss", 0, 2 * 24 * 3600);
        file("ffffffffffffffff.miss", 0, 60);
        file(".1234.tmp", 50, 2 * 3600);
        let gone = prune(dir.path(), 250, now);
        let left: HashSet<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(gone, 4, "two old icons, an old miss, a leftover");
        assert_eq!(
            left,
            HashSet::from([
                "cccccccccccccccc".to_string(),
                "dddddddddddddddd".to_string(),
                "ffffffffffffffff.miss".to_string(),
            ])
        );
        // within bounds: nothing more goes; a missing folder is no error
        assert_eq!(prune(dir.path(), 250, now), 0);
        assert_eq!(prune(&dir.path().join("none"), 0, now), 0);
    }

    #[test]
    fn downloads_finishing_at_once_each_keep_their_own_bytes() {
        let (a, b) = (tmp_name(), tmp_name());
        assert_ne!(a, b);
        assert!(a.starts_with('.') && a.ends_with(".tmp"));
        let dir = tempfile::tempdir().unwrap();
        for round in 0..20 {
            let barrier = std::sync::Arc::new(std::sync::Barrier::new(FETCHES));
            let hands: Vec<_> = (0..FETCHES)
                .map(|i| {
                    let (d, barrier) = (dir.path().to_path_buf(), barrier.clone());
                    std::thread::spawn(move || {
                        let name = format!("{round}-{i}");
                        let bytes = vec![i as u8; 64 * 1024];
                        barrier.wait();
                        keep_on_disk(
                            &d,
                            &d.join(&name),
                            &d.join(format!("{name}.miss")),
                            Some(&bytes),
                        );
                    })
                })
                .collect();
            for h in hands {
                h.join().unwrap();
            }
            for i in 0..FETCHES {
                let got = std::fs::read(dir.path().join(format!("{round}-{i}"))).unwrap();
                assert!(
                    got.iter().all(|b| *b == i as u8),
                    "round {round}: icon {i} holds another's bytes"
                );
            }
        }
    }

    #[test]
    fn a_picture_is_contained_in_its_square() {
        let (_, bytes) = decode(&png(100, 50), 48).unwrap();
        assert_eq!(bytes, 48 * 48 * 4);
    }

    #[test]
    fn an_svg_is_drawn_at_the_size_asked() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect width="24" height="24" fill="#3c8"/></svg>"##;
        let (_, bytes) = decode(svg, 32).unwrap();
        assert_eq!(bytes, 32 * 32 * 4);
    }

    #[test]
    fn data_urls_decode() {
        let b = png(4, 4);
        let url = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&b)
        );
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        assert_eq!(rt.block_on(bytes_of(&url, None)).unwrap(), b);
    }

    #[test]
    fn the_cache_keeps_what_is_on_screen() {
        let mut icons = Icons::new(None);
        let big = BUDGET / 2 + 1;
        // two icons drawn in this pass, each over half the budget: both stay
        icons.begin_pass();
        for src in ["a", "b"] {
            icons.loaded(Loaded {
                want: Want {
                    src: src.into(),
                    px: 48,
                },
                icon: Some((Handle::from_rgba(1, 1, vec![0; 4]), big)),
            });
            assert!(icons.show(src, 48).is_some());
        }
        assert_eq!(icons.bytes(), 2 * big);
        // a new pass that draws only "b": "a" goes when the next one lands
        icons.begin_pass();
        assert!(icons.show("b", 48).is_some());
        icons.loaded(Loaded {
            want: Want {
                src: "c".into(),
                px: 48,
            },
            icon: Some((Handle::from_rgba(1, 1, vec![0; 4]), 4)),
        });
        assert!(
            icons.show("a", 48).is_none(),
            "the icon off screen was let go"
        );
        assert!(icons.show("b", 48).is_some());
    }
}
