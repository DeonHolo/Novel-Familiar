use crate::state::{App,live::Doc};
use crate::appearance::settings_panel;
use std::sync::Arc;
use leptos::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use wasm_bindgen::JsCast;
use web_sys::Element;

type Position = (usize, usize);
type Reminder = Option<(String, String, String)>;
fn el(id: &str) -> Option<Element> { document().get_element_by_id(id) }
fn focus_without_scroll(node: &web_sys::HtmlElement) {
    let options = web_sys::FocusOptions::new();
    options.set_prevent_scroll(true);
    let _ = node.focus_with_options(&options);
}
fn focus(id: &str) {
    let id = id.to_owned();
    request_animation_frame(move || {
        if let Some(node) = el(&id).and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok()) {
            focus_without_scroll(&node);
        }
    });
}
fn anchor_id(c: usize, p: usize) -> String { format!("passage-{c}-{p}") }
fn excerpt(book: &Doc) -> bool {book.meta.format.contains("excerpt preview")}
fn section_name(book: &Doc, c:usize)->String {
    if excerpt(&book) {
        let title=book.chapters[c].title.as_str();
        title.split_once('·').map(|(head,_)|head.trim()).unwrap_or(title).to_owned()
    } else if book.meta.format=="PDF"{format!("Page {}",c+1)}else if book.meta.format=="EPUB"{book.chapters[c].title.clone()}else {format!("Chapter {}",c+1)}
}
fn section_indicator(book: &Doc,c:usize)->String {
    if excerpt(&book){section_name(&book,c)}else if book.meta.format=="PDF"{format!("Page {} of {}",c+1,book.chapters.len())}else{format!("{} of {}",c+1,book.chapters.len())}
}
fn page_count() -> Position {
    let Some(cols) = el("reader-columns") else { return (0, 1) };
    let width = cols.client_width().max(1) as f64;
    let total = ((cols.scroll_width() as f64 / width).round() as usize).max(1);
    let n = ((cols.scroll_left() as f64 / width).round() as usize).min(total - 1);
    (n, total)
}
fn was_user_scroll(armed: RwSignal<bool>) { armed.set(true); }

fn restore(app: App, pager: RwSignal<Position>, armed: RwSignal<bool>) {
    if armed.try_set(false).is_some() { return; }
    request_animation_frame(move || {
        if armed.try_get_untracked().is_none() { return; }
        let Some(viewport) = el("reader-viewport") else { return };
        let c = app.chapter.get_untracked();
        let p = app.paragraph.get_untracked();
        let Some(target) = el(&anchor_id(c,p)) else { return };
        if app.prefs.current.get_untracked().paginated {
            if let Some(cols) = el("reader-columns") {
                let w = cols.client_width().max(1) as f64;
                let left = cols.scroll_left() as f64 + target.get_bounding_client_rect().left() -
                    cols.get_bounding_client_rect().left();
                cols.set_scroll_left(((left / w).floor().max(0.) * w).round() as i32);
                pager.set(page_count());
            }
        } else if p == 0 {
            viewport.set_scroll_top(0); // Keep the chapter heading in view when starting it.
        } else {
            let r=target.get_bounding_client_rect();
            let height=viewport.client_height() as f64;
            let top=viewport.scroll_top() as f64+r.top()-viewport.get_bounding_client_rect().top();
            let y=(top-24.).max(0.);
            let max=(viewport.scroll_height()-viewport.client_height()).max(0) as f64;
            // When the whole passage already fits from chapter start, do not half-clip its heading
            // trying to align a short chapter that physically has too little scroll range.
            let show_heading=y>max && top>=0. && top+r.height()<=height-6.;
            viewport.set_scroll_top(if show_heading{0}else{y.min(max).round() as i32});
        }
    });
}

// Only the passage at the reading line is credited. A jump over ten paragraphs does not read ten.
fn remember_in_view(app: App, pager: RwSignal<Position>, armed: RwSignal<bool>) {
    let paged = app.prefs.current.get_untracked().paginated;
    if paged { pager.set(page_count()); }
    if !armed.get_untracked() || app.panel.get_untracked().is_some() || app.appearance.get_untracked() { return; }
    let id = if paged { "reader-columns" } else { "reader-viewport" };
    let Some(viewport) = el(id) else { return };
    let rect = viewport.get_bounding_client_rect();
    let line = rect.top() + (viewport.client_height() as f64 * 0.15).clamp(24., 80.);
    let ch = app.chapter.get_untracked();
    let book = app.doc();
    let Some(chapter) = book.chapters.get(ch) else { return };
    let mut candidate = None;
    for p in 0..chapter.paragraphs.len() {
        let Some(row) = el(&anchor_id(ch,p)) else { continue };
        let r = row.get_bounding_client_rect();
        if r.bottom() <= rect.top() || r.top() >= rect.bottom() ||
            r.right() <= rect.left() + 1. || r.left() >= rect.right() - 1. { continue; }
        if paged { candidate = Some(p); break; }
        if candidate.is_none() || r.top() <= line { candidate = Some(p); }
        if r.top() > line { break; }
    }
    if let Some(p) = candidate {
        if app.paragraph.get_untracked() != p || !app.seen(ch,p) { app.remember(ch,p); }
    }
}

fn turn(app: App, next: bool, pager: RwSignal<Position>, armed: RwSignal<bool>) {
    let ch = app.chapter.get_untracked();
    if app.prefs.current.get_untracked().paginated {
        let (n, total) = page_count();
        let to = if next && n + 1 < total { Some(n+1) } else if !next && n>0 {Some(n-1)} else {None};
        if let (Some(n), Some(cols)) = (to, el("reader-columns")) {
            armed.set(true);
            cols.set_scroll_left(cols.client_width().saturating_mul(n as i32));
            remember_in_view(app, pager, armed);
            return;
        }
    }
    let count = app.doc().chapters.len();
    if next && ch+1 < count { app.go_to(ch+1,0); }
    if !next && ch>0 { app.go_to(ch-1,0); }
}

fn name_start(text: &str, term: &str) -> Option<usize> {
    let bound=|ch: Option<char>| ch.is_none_or(|ch| !ch.is_alphanumeric() && ch!='_');
    text.match_indices(term).find_map(|(i,_)|
        (bound(text[..i].chars().next_back()) && bound(text[i+term.len()..].chars().next())).then_some(i))
}
fn paragraph(app: App, c:usize,p:usize,text:String, reminder:RwSignal<Reminder>, index:Memo<Arc<Vec<(String,(usize,usize))>>>,highlight:Memo<bool>) -> impl IntoView {
    let names=Memo::new(move |_|{
        let mut m:BTreeMap<String,BTreeSet<String>>=BTreeMap::new();
        for (name,at) in index.get().iter(){if *at>(c,p){continue;}m.entry(name.clone()).or_default().insert(name.clone());if let Some(first)=name.split_whitespace().next(){m.entry(first.into()).or_default().insert(name.clone());}}
        m.into_iter().filter_map(|(s,n)|(n.len()==1).then(||(s,n.into_iter().next().unwrap()))).collect::<Vec<_>>()
    });
    view!{ <p id=anchor_id(c,p) class="reader-passage" data-passage=p.to_string() on:click=move |_|{if !app.seen(c,p)||app.paragraph.get_untracked()!=p{app.remember(c,p);}}>{
        move ||{if !highlight.get(){return text.clone().into_any();}let terms=names.get();let mut s=text.as_str();let mut out=Vec::new();let mut n=0usize;
            while !s.is_empty(){let best=terms.iter().filter_map(|(term,name)|name_start(s,term).map(|i|(i,term,name))).min_by_key(|(i,t,_)|(*i,std::cmp::Reverse(t.len())));
                let Some((i,t,name))=best else{out.push(s.to_owned().into_any());break};
                if i>0{out.push(s[..i].to_owned().into_any());}let name=name.clone();let trigger=format!("name-{c}-{p}-{n}");let tid=trigger.clone();
                out.push(view!{<button type="button" class="reader-name" id=tid data-companion-trigger="" on:click=move|e|{e.stop_propagation();if let Some(text)=app.quick_note(&name){reminder.set(Some((name.clone(),text,trigger.clone())));focus("reader-reminder-close");}}>{t.clone()}</button>}.into_any());
                s=&s[i+t.len()..];n+=1;
            }out.collect_view().into_any()
        }
    }</p>}
}

#[component]
pub fn Reader() -> impl IntoView {
    let app=expect_context::<App>();
    let toc=RwSignal::new(false);
    let names=Memo::new(move |_|Arc::new(app.names()));
    let highlight=Memo::new(move |_|app.prefs.current.with(|s|s.highlight));
    let confirm=RwSignal::new(false);
    let reminder=RwSignal::new(None::<(String,String,String)>);
    let pager=RwSignal::new((0usize,1usize));
    let armed=RwSignal::new(false);
    let pending=RwSignal::new(false);

    let dismiss=move || {
        if let Some((_,_,trigger))=reminder.get_untracked() { reminder.set(None); focus(&trigger); }
        else if confirm.get_untracked() {confirm.set(false);focus("reader-mark");}
        else if toc.get_untracked() {toc.set(false);focus("reader-contents");}
        else if app.appearance.get_untracked() {app.prefs.finish();app.appearance.set(false);focus("reader-aa");}
    };
    // Do not rerender or scroll the chapter when a passive progress anchor changes.
    Effect::new(move |_| {
        let _=(app.navigation.get(),app.chapter.get(),app.book_id.get());
        toc.set(false); confirm.set(false); reminder.set(None);
        restore(app,pager,armed);
        focus("reader-viewport");
    });
    let layout=Memo::new(move |_|app.prefs.current.with(|s|(s.paginated,s.size,s.font.clone(),s.line_height,s.paragraph_gap,s.width,s.align.clone(),s.highlight)));
    Effect::new(move |_| {let _=layout.get();restore(app,pager,armed);});
    let resize=window_event_listener(leptos::ev::resize, move |_| restore(app,pager,armed));
    on_cleanup(move || resize.remove());
    let on_scroll=move || {
        if pending.get_untracked() { return; }
        pending.set(true);
        request_animation_frame(move || {
            if pending.try_set(false).is_some() {return;}
            if el("reader-viewport").is_some() { remember_in_view(app,pager,armed); }
        });
    };
    let toolbar_mode=move || if app.prefs.current.get().paginated {"pages"} else {"scroll"};
    let styling=move || app.prefs.current.get().css();
    let nav_disabled=move |next:bool| {
        let (n,total)=pager.get(); let c=app.chapter.get(); let chapters=app.doc().chapters.len();
        if next { c+1>=chapters && (!app.prefs.current.get().paginated || n+1>=total) }
        else { c==0 && (!app.prefs.current.get().paginated || n==0) }
    };
    view! {
        <section class="reader" aria-label="Book reader" data-mode=toolbar_mode
          data-theme=move || app.prefs.current.get().theme style=styling
          on:keydown=move |e| {
             if e.key()=="Escape" {dismiss(); return;}
             if !app.prefs.current.get_untracked().paginated || toc.get_untracked() || confirm.get_untracked()
                   || reminder.get_untracked().is_some() || app.panel.get_untracked().is_some()
                   || app.appearance.get_untracked() {return;}
             if e.ctrl_key() || e.alt_key() || e.meta_key() {return;}
             if e.target().and_then(|t| t.dyn_into::<Element>().ok()).is_some_and(|t|
                 t.closest("button,input,select,textarea,a,[contenteditable=true]").ok().flatten().is_some()) {return;}
             if matches!(e.key().as_str(),"ArrowLeft"|"ArrowRight") {
                 e.prevent_default();turn(app,e.key()=="ArrowRight",pager,armed);
             }
          }>
          <header class="reader-bar">
            <button class="reader-back" aria-label="Back to library" type="button" on:click=move |_| app.library()>
                <span aria-hidden="true">"←"</span><span>"Library"</span>
            </button>
            <button id="reader-contents" class="reader-crumb" type="button" aria-label="Chapter contents"
                aria-expanded=move || toc.get().to_string() on:click=move |_| {
                   let open=!toc.get_untracked(); toc.set(open); app.appearance.set(false);confirm.set(false);reminder.set(None);
                   if open { focus("reader-current-chapter"); }
                }>
              <span class="reader-book-label">{move || app.doc().meta.title.clone()}</span>
              <span class="reader-crumb-chapter">{move || section_name(&app.doc(),app.chapter.get())}" ▾"</span>
            </button>
            <div class="reader-tools">
                {move || app.doc().meta.pdf_url(app.chapter.get()).map(|url|view!{<a class="reader-original" href=url target="_blank" rel="noopener noreferrer" aria-label="Open original PDF"><span class="reader-original-full">"Original PDF"</span><span class="reader-original-short" aria-hidden="true">"PDF"</span></a>})}
                <button id="reader-aa" type="button" class="reader-tool reader-aa" aria-label="Reading appearance"
                  title="Reading appearance" aria-expanded=move || app.appearance.get().to_string()
                  on:click=move |_| { let open=!app.appearance.get_untracked();app.appearance.set(open);
                    toc.set(false);confirm.set(false);reminder.set(None);app.close_panel();
                    if open {focus("reader-appearance-close");} }>"Aa"</button>
                <button type="button" class="reader-tool reader-companion" aria-label="Reading companion"
                  data-companion-trigger="" aria-expanded=move || app.panel.get().is_some().to_string()
                  on:click=move |_| {toc.set(false);app.appearance.set(false);confirm.set(false);reminder.set(None);
                    if app.panel.get_untracked().is_some(){app.close_panel()}else{app.panel.set(Some("people".into()))}
                   }>
                    <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true"><path d="M3 4.5c3-1 6-1 9 1.2 3-2.2 6-2.2 9-1.2v14c-3-1-6-1-9 1.2-3-2.2-6-2.2-9-1.2zM12 6v13"/></svg>
                    <span>"Companion"</span>
                </button>
            </div>
          </header>
          {move || toc.get().then(|| {
              let book=app.doc(); let active=app.chapter.get();
              view!{ <section class="reader-popover" aria-label="Chapter contents">
                  <header><h2>"Contents"</h2><button type="button" aria-label="Close contents" on:click=move |_| dismiss()>"×"</button></header>
                  <ol class="reader-chapter-list">{book.chapters.iter().enumerate().map(|(i,ch)|view!{
                    <li><button type="button" id=if i==active{"reader-current-chapter".to_owned()}else{format!("reader-toc-{i}")}
                      aria-current=if i==active{"location"}else{"false"} on:click=move |_| {toc.set(false);app.go_to(i,0);}>
                      <span>{if excerpt(&book){String::new()}else{format!("{:02}",i+1)}}</span>{if excerpt(&book){ch.title.split_once(" · ").map(|(a,_)|a).unwrap_or(ch.title.as_str()).to_owned()}else{ch.title.clone()}}</button></li>
                  }).collect_view()}</ol>
              </section> }
          })}
          <Show when=move || app.appearance.get()>{move ||settings_panel(app.prefs,dismiss)}</Show>

          {move || reminder.get().map(|(name,text,trigger)| {
              let panel=format!("profile:{name}");
              view!{ <aside class="reader-popover reader-reminder" aria-label="Name reminder">
                  <header><h2>{name}</h2><button type="button" id="reader-reminder-close" aria-label="Close reminder" on:click=move |_| dismiss()>"×"</button></header>
                  <p>{text}</p><button class="reader-details" type="button" data-companion-trigger=""
                  on:click=move |_| {
                    if let Some(n)=el(&trigger).and_then(|n|n.dyn_into::<web_sys::HtmlElement>().ok()) {focus_without_scroll(&n);}
                    reminder.set(None);app.panel.set(Some(panel.clone())); }>"Details →"</button>
              </aside>}
          })}
          <div class="reader-scroll" id="reader-viewport" tabindex="0" aria-label="Chapter text"
             style=move || app.prefs.current.get().colors.map(|c|format!("--paper:{};--ink:{};--soft:{};background-color:{};color:{}",c.paper,c.text,c.text,c.paper,c.text)).unwrap_or_default()
             on:wheel=move |_| was_user_scroll(armed) on:touchstart=move |_| was_user_scroll(armed)
             on:pointerdown=move |_| was_user_scroll(armed) on:keydown=move |_| was_user_scroll(armed)
             on:scroll=move |_| {if !app.prefs.current.get_untracked().paginated{on_scroll();}}>
            {move || {
                let book=app.doc();let c=app.chapter.get();let chapter=&book.chapters[c];
                view!{
                    <article class="reader-page" aria-labelledby="reader-title">
                      <div id="reader-columns" on:scroll=move |_| {if app.prefs.current.get_untracked().paginated{on_scroll();}}>
                        <header class="reader-heading">
                            <p class="reader-kicker">{if excerpt(&book){"Sample".to_owned()}else if book.meta.format=="EPUB"{format!("Section {} of {}",c+1,book.chapters.len())}else{section_name(&book,c)}}</p>
                            <h1 class="reader-title" id="reader-title">{if excerpt(&book){section_name(&book,c)}else{chapter.title.to_owned()}}</h1>
                        </header>
                        {(chapter.paragraphs.is_empty()).then(||view!{<p class="reader-empty">{if book.meta.format=="PDF"{"No readable text. See Original PDF."}else{"No readable text here."}}</p>})}
                        <div class="reader-prose" style="font-family:var(--reader-family);font-size:var(--reader-size);line-height:var(--reader-leading)">
                            {chapter.paragraphs.iter().enumerate().map(|(p,par)|paragraph(app,c,p,par.text.clone(),reminder,names,highlight)).collect_view()}
                        </div>
                      </div>
                    </article>
                }
            }}
          </div>
          <footer class="reader-footer">
            <button id="reader-mark" type="button" class="reader-mark" on:click=move |_| {confirm.set(true);toc.set(false);reminder.set(None);app.appearance.set(false);focus("reader-keep-place");}>"Mark as read"</button>
            <nav class="reader-nav" aria-label="Reading navigation">
              <button type="button" aria-label="Previous" disabled=move || nav_disabled(false) on:click=move |_| turn(app,false,pager,armed)>"←"</button>
              <span>{move || if app.prefs.current.get().paginated{let(n,total)=pager.get();format!("Page {} of {}",n+1,total)}
                   else {section_indicator(&app.doc(),app.chapter.get())}}</span>
              <button type="button" aria-label="Next" disabled=move || nav_disabled(true) on:click=move |_| turn(app,true,pager,armed)>"→"</button>
            </nav>
          </footer>
          <Show when=move || confirm.get()>
            <section class="reader-popover reader-confirm" aria-label="Confirm reading progress">
               <h2>"Mark as read"</h2>
               <p>{move || if app.doc().meta.format=="PDF"{"Includes earlier pages too."}else{"Includes earlier chapters too."}}</p>
               <button type="button" on:click=move |_|{app.mark_through_passage(app.chapter.get_untracked(),app.paragraph.get_untracked());confirm.set(false);focus("reader-mark");}>"Up to here"</button>
               <button type="button" on:click=move |_|{app.mark_through(app.chapter.get_untracked());confirm.set(false);focus("reader-mark");}>{move || if app.doc().meta.format=="PDF"{"Entire page"}else{"Entire chapter"}}</button>
               <button id="reader-keep-place" type="button" on:click=move |_| dismiss()>"Cancel"</button>
            </section>
          </Show>
        </section>
    }
}

