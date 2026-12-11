//! The Video lessons tab (Y): everything the author uploads to the YouTube channel.
//!
//! The list comes from the channel's public feed (RSS), so no keys or sign-in are needed.
//! A request is sent only when the tab is open, at most once every 5 minutes.
//! The feed returns the 15 latest videos, so everything seen is accumulated in
//! `videos.tsv` next to the program; it is also shown when there is no internet.

use std::collections::HashMap;
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy_egui::egui;

use super::theme::{ACCENT, spaced_title};
use crate::i18n::tr;

/// YouTube channel id.
const CHANNEL: &str = "UC5ls1I4IozIQKrnDg8M5qYA";
/// File with the videos already seen.
const CACHE: &str = "videos.tsv";
/// How often the feed may be requested.
const REFRESH: Duration = Duration::from_secs(300);

/// One video from the feed.
#[derive(Clone, PartialEq, Debug)]
struct Video {
    id: String,
    /// YYYY-MM-DDThh:mm:ss…, sortable as text.
    published: String,
    title: String,
}

/// What the worker thread sends: the list (or an error) and covers one by one.
enum Msg {
    List(Result<Vec<Video>, String>),
    Cover(String, egui::ColorImage),
}

/// State of the tab.
#[derive(Resource, Default)]
pub struct Videos {
    list: Vec<Video>,
    covers: HashMap<String, egui::TextureHandle>,
    /// The file with the saved list has already been read.
    loaded_cache: bool,
    /// When the feed was last requested.
    asked: Option<Instant>,
    /// A request is still running.
    busy: bool,
    /// The last request failed.
    offline: bool,
    /// Messages from the worker thread.
    inbox: Option<Mutex<mpsc::Receiver<Msg>>>,
}

impl Videos {
    /// Add videos to the list (new ones on top). true - the list changed.
    fn add(&mut self, new: Vec<Video>) -> bool {
        let before = self.list.clone();
        for v in new {
            match self.list.iter_mut().find(|x| x.id == v.id) {
                Some(old) => *old = v, // the title may have been edited
                None => self.list.push(v),
            }
        }
        self.list.sort_by(|a, b| b.published.cmp(&a.published));
        for v in &self.list {
            super::theme::need_glyphs(&v.title);
        }
        self.list != before
    }

    /// Request the feed and missing covers in a separate thread.
    fn ask(&mut self) {
        if self.busy {
            return;
        }
        (self.busy, self.asked) = (true, Some(Instant::now()));
        let (tx, rx) = mpsc::channel();
        self.inbox = Some(Mutex::new(rx));
        let mut known: Vec<String> = self.list.iter().map(|v| v.id.clone()).collect();
        let have: Vec<String> = self.covers.keys().cloned().collect();
        std::thread::spawn(move || {
            let list = fetch();
            if let Ok(list) = &list {
                for v in list.iter().rev().filter(|v| !known.contains(&v.id)).collect::<Vec<_>>() {
                    known.insert(0, v.id.clone());
                }
            }
            if tx.send(Msg::List(list)).is_err() {
                return;
            }
            for id in known.into_iter().filter(|id| !have.contains(id)) {
                if let Some(img) = cover(&id)
                    && tx.send(Msg::Cover(id, img)).is_err()
                {
                    return;
                }
            }
        });
    }

    /// Once per frame while the tab is open: read the file, request the feed if it is time,
    /// handle what has arrived. Never waits for the network.
    fn update(&mut self, ctx: &egui::Context) {
        if !self.loaded_cache {
            self.loaded_cache = true;
            let cached = std::fs::read_to_string(CACHE).map(|t| from_tsv(&t)).unwrap_or_default();
            self.add(cached);
        }
        if self.asked.is_none_or(|t| t.elapsed() > REFRESH) {
            self.ask();
        }
        let (msgs, closed) = match &self.inbox {
            Some(rx) => {
                let rx = rx.lock().unwrap();
                let mut msgs = Vec::new();
                let closed = loop {
                    match rx.try_recv() {
                        Ok(m) => msgs.push(m),
                        Err(e) => break e == mpsc::TryRecvError::Disconnected,
                    }
                };
                (msgs, closed)
            }
            None => return,
        };
        for m in msgs {
            match m {
                Msg::List(Ok(list)) => {
                    self.offline = false;
                    if self.add(list)
                        && test_channel().is_none()
                        && let Err(e) = std::fs::write(CACHE, to_tsv(&self.list))
                    {
                        warn!("список видео не сохранён: {e}");
                    }
                }
                Msg::List(Err(e)) => {
                    warn!("лента канала недоступна: {e}");
                    self.offline = true;
                }
                Msg::Cover(id, img) => {
                    let tex = ctx.load_texture(format!("cover-{id}"), img, egui::TextureOptions::LINEAR);
                    self.covers.insert(id, tex);
                }
            }
        }
        if closed {
            self.busy = false;
            self.inbox = None;
        }
    }
}

/// Request to an address; no reply within 15 s is an error.
fn get(url: &str) -> Result<ureq::Response, String> {
    ureq::get(url).timeout(Duration::from_secs(15)).call().map_err(|e| e.to_string())
}

/// For the self-test: another channel that already has videos (the list is not saved).
fn test_channel() -> Option<String> {
    std::env::var("PHYS_CHANNEL").ok()
}

/// Download the channel feed and parse it.
fn fetch() -> Result<Vec<Video>, String> {
    let channel = test_channel().unwrap_or(CHANNEL.into());
    let url = format!("https://www.youtube.com/feeds/videos.xml?channel_id={channel}");
    Ok(parse(&get(&url)?.into_string().map_err(|e| e.to_string())?))
}

/// Cover, 320×180.
fn cover(id: &str) -> Option<egui::ColorImage> {
    use std::io::Read;
    let mut bytes = Vec::new();
    get(&format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg")).ok()?.into_reader().take(2_000_000).read_to_end(&mut bytes).ok()?;
    let mut jpg = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(bytes));
    let rgb = jpg.decode().ok()?;
    let info = jpg.info()?;
    let size = [info.width as usize, info.height as usize];
    (rgb.len() == size[0] * size[1] * 3).then(|| egui::ColorImage::from_rgb(size, &rgb))
}

/// The video id goes into a link address, so nothing unexpected is let through.
fn valid_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Atom feed: only the id, date and title of each `<entry>` are needed.
fn parse(xml: &str) -> Vec<Video> {
    let field = |e: &str, tag: &str| {
        let a = e.find(&format!("<{tag}>"))? + tag.len() + 2;
        let b = a + e[a..].find(&format!("</{tag}>"))?;
        Some(unescape(e[a..b].trim()))
    };
    xml.split("<entry>")
        .skip(1)
        .filter_map(|e| Some(Video { id: field(e, "yt:videoId")?, published: field(e, "published")?, title: field(e, "title")? }))
        .filter(|v| valid_id(&v.id))
        .collect()
}

/// Restore characters escaped in XML. &amp; goes last, otherwise
/// "&amp;lt;" would turn into "<".
fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

/// List -> file: id, date and title separated by tabs.
fn to_tsv(list: &[Video]) -> String {
    list.iter().map(|v| format!("{}\t{}\t{}\n", v.id, v.published, v.title.replace(['\t', '\n', '\r'], " "))).collect()
}

/// File -> list; broken lines are skipped.
fn from_tsv(text: &str) -> Vec<Video> {
    text.lines()
        .filter_map(|l| {
            let mut p = l.splitn(3, '\t');
            Some(Video { id: p.next()?.into(), published: p.next()?.into(), title: p.next()?.into() })
        })
        .filter(|v| valid_id(&v.id))
        .collect()
}

/// Contents of the tab: refresh, list of cards, link to the channel.
pub fn videos_panel(ui: &mut egui::Ui, st: &mut Videos) {
    st.update(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(spaced_title(tr("Видео-уроки", "Video lessons")).size(12.0).color(ACCENT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(!st.busy, egui::Button::new("⟳")).on_hover_text(tr("Обновить", "Refresh")).clicked() {
                st.ask();
            }
            if st.busy {
                ui.add(egui::Spinner::new().size(14.0));
            }
        });
    });
    if st.offline {
        ui.label(egui::RichText::new(tr("Нет связи с YouTube — показан сохранённый список.", "No connection to YouTube — showing the saved list.")).small().weak());
    }
    ui.add_space(4.0);
    if st.list.is_empty() && !st.busy {
        ui.label(tr("Здесь появятся уроки с канала Vectoria.", "Lessons from the Vectoria channel will appear here."));
    }
    for v in &st.list {
        card(ui, v, st.covers.get(&v.id));
    }
    ui.add_space(6.0);
    if ui.button(tr("Открыть канал на YouTube", "Open the channel on YouTube")).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(format!("https://www.youtube.com/channel/{CHANNEL}")));
    }
}

/// Video card: cover, title, date. A click opens it in the browser.
fn card(ui: &mut egui::Ui, v: &Video, cover: Option<&egui::TextureHandle>) {
    const COVER: egui::Vec2 = egui::vec2(128.0, 72.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), COVER.y + 12.0), egui::Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    let p = ui.painter();
    p.rect_filled(rect, 6.0, egui::Color32::from_white_alpha((10.0 + 18.0 * hover) as u8));
    let pic = egui::Rect::from_min_size(rect.min + egui::vec2(6.0, 6.0), COVER);
    match cover {
        Some(tex) => {
            let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            p.add(egui::epaint::RectShape::filled(pic, 4.0, egui::Color32::WHITE).with_texture(tex.id(), uv));
        }
        None => {
            p.rect_filled(pic, 4.0, egui::Color32::from_rgb(34, 28, 48));
        }
    }
    // Play button: always visible without a cover, on hover with a cover.
    let k = if cover.is_none() { 1.0 } else { hover };
    let c = pic.center();
    p.circle_filled(c, 15.0, egui::Color32::from_black_alpha((150.0 * k) as u8));
    p.add(egui::Shape::convex_polygon(
        vec![c + egui::vec2(-4.5, -7.0), c + egui::vec2(7.5, 0.0), c + egui::vec2(-4.5, 7.0)],
        ACCENT.gamma_multiply(k),
        egui::Stroke::NONE,
    ));
    let left = pic.right() + 12.0;
    let mut job = egui::text::LayoutJob::simple(
        v.title.clone(),
        egui::FontId::proportional(13.5),
        egui::Color32::WHITE,
        rect.right() - left - 8.0,
    );
    job.wrap.max_rows = 3;
    p.galley(egui::pos2(left, rect.top() + 8.0), p.layout_job(job), egui::Color32::WHITE);
    let date = v.published.get(..10).unwrap_or(&v.published);
    p.text(
        egui::pos2(left, rect.bottom() - 8.0),
        egui::Align2::LEFT_BOTTOM,
        date,
        egui::FontId::proportional(11.0),
        egui::Color32::from_gray(135),
    );
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(format!("https://www.youtube.com/watch?v={}", v.id)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feed_and_cache() {
        let xml = "<feed><title>Vectoria</title><entry><id>yt:video:abcdefghij1</id><yt:videoId>abcdefghij1</yt:videoId>\
                   <title>Сила &amp; масса</title><published>2026-12-20T10:00:00+00:00</published></entry>\
                   <entry><yt:videoId>bad&id</yt:videoId><title>x</title><published>2026</published></entry></feed>";
        let list = parse(xml);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "Сила & масса");
        assert_eq!(from_tsv(&to_tsv(&list)), list);
        // An old video that dropped out of the feed stays; a new one goes on top.
        let mut st = Videos::default();
        st.add(list);
        st.add(vec![Video { id: "abcdefghij2".into(), published: "2026-12-21".into(), title: "2".into() }]);
        assert_eq!(st.list.iter().map(|v| v.title.as_str()).collect::<Vec<_>>(), ["2", "Сила & масса"]);
    }
}