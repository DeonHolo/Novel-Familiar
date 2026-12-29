#[path="live.rs"] pub mod live;
use crate::domain::{books, demo_progress, Book, Fact, ReadingProgress, LocalAnalysisCache};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use crate::appearance::Preferences;
use std::collections::BTreeMap;

const CACHE: &str = "iggy.reader.local.analysis.v1";
const STORE: &str = "iggy.reader.local.prototype.v1";
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Session {
    last_book: String,
    progress: BTreeMap<String, ReadingProgress>,
    theme: String,
    typeface: String,
    leading: String,
    size: u16,
    paginated: bool,
}

#[derive(Clone, Copy)]
pub struct App {
    pub live:live::Live,
    pub screen: RwSignal<&'static str>,
    pub book_id: RwSignal<String>,
    pub chapter: RwSignal<usize>,
    pub paragraph: RwSignal<usize>,
    pub navigation: RwSignal<u32>,
    pub panel: RwSignal<Option<String>>,
    pub appearance: RwSignal<bool>,
    pub prefs: Preferences,
    cache: RwSignal<LocalAnalysisCache>,
    saved: RwSignal<BTreeMap<String, ReadingProgress>>,
}

fn edition_key(b: &Book) -> String { format!("{}:{}", b.id, b.edition) }
fn storage() -> Option<web_sys::Storage> { web_sys::window()?.local_storage().ok().flatten() }
fn restore() -> Session {
    storage().and_then(|s| s.get_item(STORE).ok().flatten())
        .filter(|s| s.len() < 2 * 1024 * 1024)
        .and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
impl App {
    pub fn new() -> Self {
        let mut old=restore();
        let mut cache: LocalAnalysisCache = storage().and_then(|s| s.get_item(CACHE).ok().flatten()).filter(|s|s.len()<2*1024*1024).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let first=books().first().unwrap_or(&crate::domain::EMPTY_BOOK);

        let book=books().iter().find(|b| b.id == old.last_book).unwrap_or(first);
        // The demo shelf contains a partly read book. Explicit fresh reading progress
        // for a book always wins over the seeded fixture.
        if cfg!(feature="review-fixtures") { old.progress.entry(edition_key(first)).or_insert_with(||demo_progress(first)); }
        for b in books() {
            if let Some(progress)=old.progress.get(&edition_key(b)) {
                for ch in b.chapters {
                    if ch.paragraphs.iter().any(|p|progress.is_read(ch.id,p.id)) {cache.prepare(b,ch);}
                }
            }
        }
        let resume=old.progress.get(&edition_key(book)).and_then(|p| Self::indices(book,p)).unwrap_or((0,0));
        let live=live::Live::new();
        let requested_live=live.saved.with_untracked(|s|!s.recent.is_empty());
        Self {
            live,
            screen: RwSignal::new(if web_sys::window().and_then(|w|w.location().hash().ok()).as_deref()==Some("#reader"){ if requested_live || !cfg!(feature="review-fixtures") {"opening"}else{"reader"} } else {"library"}),
            cache: RwSignal::new(cache),
            book_id: RwSignal::new(book.id.to_owned()),
            chapter: RwSignal::new(resume.0), paragraph: RwSignal::new(resume.1),
            navigation: RwSignal::new(0), panel: RwSignal::new(None), appearance: RwSignal::new(false),
            prefs: Preferences::new(old.theme,old.typeface,old.leading,old.size,old.paginated), saved: RwSignal::new(old.progress),
        }
    }
    pub fn watch_storage(self) {
        self.setup_live();
        self.prefs.watch();
        Effect::new(move |_| {
            let value=self.cache.get();
            if let (Some(s),Ok(data))=(storage(),serde_json::to_string(&value)){let _=s.set_item(CACHE,&data);}
        });
        let listener=window_event_listener(leptos::ev::hashchange,move |_|{
            let hash=web_sys::window().and_then(|w|w.location().hash().ok());
            if hash.as_deref()==Some("#reader") && self.live.active.get_untracked().is_none(){let target=self.live.saved.with_untracked(|s|s.recent.clone());if !target.is_empty(){self.screen.set("opening");leptos::task::spawn_local(async move{self.load_book(&target).await;});return;}}
            let screen=if hash.as_deref()==Some("#reader") && (self.live.active.get_untracked().is_some() || cfg!(feature="review-fixtures")) {"reader"}else{"library"};
            if screen=="library"{self.stop_local();}
            self.screen.set(screen); self.close_panel(); self.appearance.set(false);
        });
        on_cleanup(move||listener.remove());
        Effect::new(move |_| {
            let prefs=self.prefs.current.get();let leading=prefs.legacy_leading();
            let record=Session { last_book:self.book_id.get(),progress:self.saved.get(),theme:prefs.theme,
                typeface:prefs.font,leading,size:prefs.size,paginated:prefs.paginated };
            if let (Some(s), Ok(data))=(storage(),serde_json::to_string(&record)) {
                if s.set_item(STORE,&data).is_err() { web_sys::console::warn_1(&"Reading progress could not be saved in this browser.".into()); }
            }
        });
    }
    fn indices(book:&Book,p:&ReadingProgress)->Option<(usize,usize)> {
        let (ch,para)=p.resume(book)?;
        let c=book.chapters.iter().position(|x| x.id==ch.id)?;
        let i=ch.paragraphs.iter().position(|x| x.id==para.id)?;
        Some((c,i))
    }
    pub fn resume_for(self,id:&str)->Option<(usize,usize)> {
        let book=books().iter().find(|b| b.id==id)?;
        self.saved.with(|m| m.get(&edition_key(book)).and_then(|p| Self::indices(book,p)))
    }
    pub fn current_book(self) -> &'static Book {
        self.book_id.with(|id| books().iter().find(|b| b.id==id).unwrap_or(&crate::domain::EMPTY_BOOK))
    }
    pub fn open_book(self,id:&str) {
        if self.live.shelf.with_untracked(|s|s.iter().any(|m|m.id==id)){let id=id.to_owned();leptos::task::spawn_local(async move{self.load_book(&id).await;});return;}
        if !cfg!(feature="review-fixtures"){return;}
        self.stop_local();self.live.active.set(None);self.live.saved.update(|s|s.recent.clear());
        let Some(book)=books().iter().find(|b| b.id==id) else {return};
        let (c,p)=self.resume_for(id).unwrap_or((0,0));
        self.book_id.set(book.id.to_owned()); self.go_to(c,p); self.screen.set("reader");
        if let Some(w)=web_sys::window(){if w.location().hash().ok().as_deref()!=Some("#reader"){let _=w.location().set_hash("reader");}}
    }
    pub fn go_to(self,c:usize,p:usize) {
        if let Some(b)=self.live.active.get_untracked(){if b.chapters.get(c).is_some_and(|ch|ch.paragraphs.get(p).is_some()||(p==0&&ch.paragraphs.is_empty())){self.close_panel();self.appearance.set(false);self.remember_live(&b,c,p);self.navigation.update(|n|*n=n.wrapping_add(1));}return;}
        let book=self.current_book();
        if book.chapters.get(c).and_then(|ch|ch.paragraphs.get(p)).is_none() {return}
        if !self.cache.with_untracked(|ca|ca.prepared(book,&book.chapters[c])) { self.cache.update(|ca|{ca.prepare(book,&book.chapters[c]);}); }
        self.close_panel(); self.appearance.set(false);
        self.remember(c,p);
        self.navigation.update(|n|*n=n.wrapping_add(1));
    }
    pub fn remember(self,c:usize,p:usize) {
        if let Some(b)=self.live.active.get_untracked(){self.remember_live(&b,c,p);return;}
        let book=self.current_book();
        let Some(ch)=book.chapters.get(c) else {return}; let Some(para)=ch.paragraphs.get(p) else {return};
        if self.chapter.get_untracked()!=c {self.chapter.set(c)}
        if self.paragraph.get_untracked()!=p {self.paragraph.set(p)}
        let key=edition_key(book);
        if self.saved.with_untracked(|m|m.get(&key).is_some_and(|s|s.anchor.as_ref().is_some_and(|a|a.chapter_id==ch.id && a.paragraph_id==para.id) && s.is_read(ch.id,para.id))) {return;}
        self.saved.update(|m|{m.entry(key).or_default().visit(book,ch.id,para.id);});
    }
    pub fn mark_through(self,c:usize) {
        if let Some(b)=self.live.active.get_untracked(){if let Some(ch)=b.chapters.get(c){self.mark_live(&b,c,ch.paragraphs.len().saturating_sub(1));}return;}
        let b=self.current_book();
        if let Some(last)=b.chapters.get(c).and_then(|ch|ch.paragraphs.len().checked_sub(1)) {self.mark_through_passage(c,last);}
    }
    pub fn mark_through_passage(self,c:usize,p:usize) {
        if let Some(b)=self.live.active.get_untracked(){self.mark_live(&b,c,p);return;}
        let book=self.current_book(); let Some(ch)=book.chapters.get(c) else {return}; let Some(para)=ch.paragraphs.get(p) else {return};
        self.cache.update(|cache|{for c in &book.chapters[..=c]{cache.prepare(book,c);}});
        self.saved.update(|m|{m.entry(edition_key(book)).or_default().finish_through(book,ch.id,para.id);});
        self.go_to(c,p);
    }
    pub fn seen(self,c:usize,p:usize)->bool {
        if let Some(b)=self.live.active.get(){if (c,p)>(self.chapter.get(),self.paragraph.get()){return false;}let Some((ch,pa))=b.chapters.get(c).and_then(|ch|Some((ch,ch.paragraphs.get(p)?)))else{return false};return self.live.saved.with(|s|s.books.get(&b.meta.key()).and_then(|r|r.seen.get(&ch.id)).is_some_and(|s|s.contains(&pa.id)));}
        let b=self.current_book(); let Some(ch)=b.chapters.get(c) else {return false}; let Some(pa)=ch.paragraphs.get(p) else {return false};
        if (c,p)>(self.chapter.get(),self.paragraph.get()){return false}
        self.saved.with(|m|m.get(&edition_key(b)).is_some_and(|s|s.is_read(ch.id,pa.id)))
    }
    pub fn visible_facts(self) -> Vec<&'static Fact> {
        let b=self.current_book();
        self.saved.with(|m|m.get(&edition_key(b)).map(|s|b.visible_facts(s)).unwrap_or_default()).into_iter().filter(|f| {
            let Some(ch)=b.chapters.iter().find(|ch|ch.id==f.chapter_id) else{return false};
            self.cache.with(|ca|ca.cached_ids(b,ch).is_some_and(|ids|ids.iter().any(|id|id==f.id)))
        }).collect()
    }
    pub fn library(self) { self.stop_local();self.close_panel(); self.appearance.set(false); self.screen.set("library"); if let Some(w)=web_sys::window(){if w.location().hash().ok().as_deref()==Some("#reader"){let _=w.location().set_hash("library");}} }
    pub fn close_panel(self) {self.panel.set(None);}
}