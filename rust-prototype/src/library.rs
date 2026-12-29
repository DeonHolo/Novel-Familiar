use leptos::{html,prelude::*};
use wasm_bindgen::JsCast;
use crate::{domain::{self,Book},state::{App,live::Meta}};

fn cover(m:&Meta)->AnyView{if let Some(url)=m.cover_url(){view!{<img src=url alt="" loading="lazy" width="160" height="240"/>}.into_any()}else{view!{<div class="book-jacket"><span>{m.title.clone()}</span><small>{m.author.clone()}</small></div>}.into_any()}}
fn fixture_feature(app:App,book:&'static Book)->AnyView{
    let pos=app.resume_for(book.id).map(|(c,_)|c).unwrap_or(0);
    view!{<article class="library-feature" aria-labelledby="continue-title"><div class="feature-cover"><img src=book.cover alt="" width="180" height="270"/></div>
       <div class="feature-copy"><h2 id="continue-title">{book.title}</h2><p class="feature-byline">{book.author}</p>
       <p class="feature-position">{book.chapters.get(pos).map(|c|c.title.split_once(" · ").map(|(a,_)|a).unwrap_or(c.title)).unwrap_or("Opening").to_owned()}</p>
       <button id="library-continue" class="continue-label" type="button" on:click=move |_|app.open_book(book.id)>"Continue"</button></div></article>}.into_any()
}
fn imported_feature(app:App,m:Meta)->AnyView{
    let k=m.key();let (started,last)=app.live.saved.with_untracked(|s|s.books.get(&k).and_then(|r|r.anchor.clone()).map(|(c,_)|(true,c)).unwrap_or_default());
    let _=last;let info=if m.format=="PDF"{format!("PDF · {} pages",m.chapter_count)}else{m.format.clone()};
    view!{<article class="library-feature" aria-labelledby="continue-title"><div class="feature-cover">{cover(&m)}</div>
      <div class="feature-copy"><h2 id="continue-title">{m.title}</h2><p class="feature-byline">{m.author}</p><p class="feature-position">{info}</p>
      <button id="library-continue" class="continue-label" type="button" disabled=move||app.live.busy.get() on:click=move |_|app.open_book(&m.id)>{if started{"Continue"}else{"Read"}}</button></div></article>}.into_any()
}
fn shelf_book(app:App,m:Meta)->AnyView{let label=format!("Read {}",m.title);view!{<li><button type="button" class="shelf-book" aria-label=label disabled=move||app.live.busy.get() on:click=move |_|app.open_book(&m.id)>
    <span class="shelf-cover live-cover">{cover(&m)}</span><span class="shelf-copy"><span class="shelf-title">{m.title}</span><span class="shelf-author">{m.author}</span><span class="shelf-format">{m.format}</span></span></button></li>}.into_any()}
#[component]pub fn Library()->impl IntoView{
    let app=expect_context::<App>();let chooser=NodeRef::<html::Dialog>::new();let file=NodeRef::<html::Input>::new();let feedback=RwSignal::new(String::new());
    let list=RwSignal::new(window().local_storage().ok().flatten().and_then(|s|s.get_item("reader-prototype.library.layout.v1").ok().flatten()).as_deref()==Some("list"));
    let layout=move|val|{list.set(val);if let Ok(Some(s))=window().local_storage(){let _=s.set_item("reader-prototype.library.layout.v1",if val{"list"}else{"grid"});}};
    if app.navigation.get_untracked()>0{request_animation_frame(move||{if let Some(b)=document().get_element_by_id("library-continue").and_then(|e|e.dyn_into::<web_sys::HtmlElement>().ok()){let _=b.focus();}});}
    view!{<section class="library-page" aria-labelledby="library-title">
       <header class="library-heading"><div class="library-title-group"><h1 id="library-title">"Library"</h1>
         <p class="library-sample">{move||if app.live.shelf.with(|b|b.is_empty()){if !cfg!(feature="review-fixtures"){""}else if cfg!(has_private_review){"Sample book · prepared notes"}else{"Sample books"}}else{"On this computer"}}</p></div>
         <button class="add-book-button" type="button" aria-haspopup="dialog" on:click=move |_|{feedback.set(String::new());if let Some(f)=file.get(){f.set_value("");}if let Some(d)=chooser.get(){let _=d.show_modal();}}>{move||if !cfg!(feature="review-fixtures") && app.live.shelf.with(|s|s.is_empty()){"Add your first book"}else{"Add book"}}</button></header>
       {move||{let books=app.live.shelf.get();if books.is_empty(){
            if !cfg!(feature="review-fixtures"){return ().into_any();}
            let demo=domain::books();let first=app.book_id.with(|id|demo.iter().find(|b|b.id==id).unwrap_or(&demo[0]));
            return view!{{fixture_feature(app,first)}{(demo.len()>1).then(||view!{<section class="shelf-section"><h2>"On the shelf"</h2><ul class="book-shelf">{demo.iter().filter(|b|b.id!=first.id).map(|b|view!{<li><button class="shelf-book" on:click=move |_|app.open_book(b.id)><img class="shelf-cover" src=b.cover alt=""/><span class="shelf-title">{b.title}</span></button></li>}).collect_view()}</ul></section>})}}.into_any();
          }
          let recent=app.live.saved.with(|s|s.recent.clone());let first=books.iter().find(|b|b.id==recent).unwrap_or(&books[0]).clone();let rest=books.into_iter().filter(|b|b.id!=first.id).collect::<Vec<_>>();
          view!{{imported_feature(app,first)}{(!rest.is_empty()).then(||view!{<section class="shelf-section" aria-labelledby="shelf-title"><div class="shelf-heading"><h2 id="shelf-title">"On the shelf"</h2><div class="view-switch" role="group" aria-label="Shelf view"><button type="button" aria-label="Grid view" aria-pressed=move||(!list.get()).to_string() on:click=move |_|layout(false)>"Grid"</button><button type="button" aria-label="List view" aria-pressed=move||list.get().to_string() on:click=move |_|layout(true)>"List"</button></div></div><ul class="book-shelf" data-layout=move||if list.get(){"list"}else{"grid"}>{rest.into_iter().map(|b|shelf_book(app,b)).collect_view()}</ul></section>})}}.into_any()
       }}
       <p class="library-live-status" aria-live="polite">{move||app.live.shelf_message.get()}</p>
       <dialog class="library-import" node_ref=chooser aria-labelledby="add-book-title" aria-describedby="import-note"><div class="import-sheet">
         <div class="import-head"><h2 id="add-book-title">"Add a book"</h2></div><p class="import-note" id="import-note">"EPUB or PDF. Files stay on this computer."</p>
         <input type="file" class="file-picker" aria-label="Choose a book" accept=".epub,.pdf,application/epub+zip,application/pdf" node_ref=file disabled=move||app.live.busy.get() on:change=move |_|{
            let Some(f)=file.get().and_then(|f|f.files()).and_then(|fs|fs.item(0))else{return};feedback.set("Adding book…".into());
            leptos::task::spawn_local(async move{if let Err(e)=app.import_local(f).await{feedback.try_set(e);if let Some(x)=file.get(){x.set_value("");}}});
          }/><p class="file-feedback" role="status" aria-live="polite">{move||feedback.get()}</p><button class="sheet-close" type="button" on:click=move |_|{if let Some(d)=chooser.get(){d.close();}}>"Close"</button></div></dialog>
    </section>}
}