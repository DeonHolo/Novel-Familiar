//! The companion is a view over the reader's current, individually read passages.
use crate::{domain::{Book, Fact, FactKind, ProfileRank, profile_fact}, state::App};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

type Facts = Vec<&'static Fact>;

fn source_index(book: &Book, f: &Fact) -> Option<(usize, usize)> {
    book.chapters.iter().enumerate().find_map(|(c, ch)| {
        if ch.id != f.chapter_id { return None; }
        ch.paragraphs.iter().position(|p| p.id == f.paragraph_id).map(|p| (c, p))
    })
}
fn current(app: App) -> Facts {
    let book = app.current_book();
    let mut facts = app.visible_facts();
    facts.sort_by_key(|f| source_index(book, f).unwrap_or((usize::MAX, usize::MAX)));
    facts
}
fn open(app: App, route: impl Into<String>) {
    let continuation = document().active_element().map(|e| e.id()).unwrap_or_default();
    app.panel.set(Some(route.into()));
    request_animation_frame(move || {
        let doc = document();
        // A section change rebuilds its content. Keep the keyboard on its control
        // when possible; otherwise read the newly selected section heading.
        let target = doc.get_element_by_id(&continuation).filter(|el| !el.has_attribute("disabled"))
            .or_else(|| doc.get_element_by_id("companion-title"));
        if let Some(el) = target.and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok()) { let _=el.focus(); }
    });
}
// Both inline name lookup and full profile use the same selector.
// The domain classifies the evidence; importance is never inferred from wording.
pub fn reminder_text(book: &Book, facts: &[&Fact], name: &str) -> String {
    let fact=profile_fact(book, facts, name).or_else(|| {
        facts.iter().copied()
            .filter(|f| f.kind == FactKind::Place && f.subject == name)
            .max_by_key(|f| source_index(book, f))
    });
    fact.map(|f|f.text).unwrap_or("Not enough is known yet.").to_owned()
}
fn tidy_section(name:&str)->&str{name.split_once(" · opening excerpt").map(|(s,_)|s).unwrap_or(name)}
fn source(app: App, f: &'static Fact) -> impl IntoView {
    let Some((c,p)) = source_index(app.current_book(), f) else { return ().into_any() };
    view! { <details class="companion-source">
        <summary>{format!("Source · {}", tidy_section(app.current_book().chapters[c].title))}</summary>
        <blockquote>{f.quote}</blockquote>
        <button class="companion-link" type="button" on:click=move |_| {
            app.go_to(c,p); app.close_panel();
        }>"Go to text"</button>
    </details> }.into_any()
}
fn action(app: App, title: &'static str, route: String) -> impl IntoView {
    view! { <button class="companion-link" type="button" on:click=move |_| open(app, route.clone())>{title}</button> }
}
fn empty(text: &'static str) -> AnyView {
    view! { <p class="companion-empty">{text}</p> }.into_any()
}
fn unique<'a>(items: impl Iterator<Item=&'a str>) -> Vec<&'a str> {
    let mut out = Vec::new();
    for name in items { if !name.is_empty() && !out.contains(&name) { out.push(name); } }
    out
}
fn narrow() -> bool {
    web_sys::window().and_then(|w| w.match_media("(max-width: 760px)").ok().flatten())
        .map(|m| m.matches()).unwrap_or(false)
}
fn focus_close() {
    if let Some(el) = document().get_element_by_id("companion-close").and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok()) { let _ = el.focus(); }
}

#[component]
pub fn Companion() -> impl IntoView {
    let app=expect_context::<App>();
    view! { <Show when=move || app.panel.get().is_some()><PanelShell/></Show> }
}
#[component]
fn PanelShell() -> impl IntoView {
    let app=expect_context::<App>();
    let previous = StoredValue::new_local(document().active_element().and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()));
    let close=move || {
        let target=previous.get_value();
        app.close_panel();
        request_animation_frame(move || if let Some(el)=target.filter(|el|el.is_connected()){let _=el.focus();});
    };
    let small=RwSignal::new(narrow());
    let resized=leptos::leptos_dom::helpers::window_event_listener(leptos::ev::resize,move |_|small.set(narrow()));
    on_cleanup(move || resized.remove());
    request_animation_frame(focus_close);
    view! {
        <aside class="companion" id="story-companion" aria-label="Book companion"
            role=move || if small.get() {"dialog"} else {"complementary"}
            aria-modal=move || if small.get() {Some("true")} else {None}
            on:keydown=move |e: web_sys::KeyboardEvent| {
                if e.key()=="Escape" { e.prevent_default(); e.stop_propagation(); close(); return; }
                if e.key()!="Tab" || !narrow() { return; }
                let Some(panel)=document().get_element_by_id("story-companion") else {return};
                let Ok(nodes)=panel.query_selector_all("button:not([disabled]),select:not([disabled]),summary,[tabindex='0']") else {return};
                let active=document().active_element();
                let mut stops: Vec<web_sys::HtmlElement> = Vec::new();
                for i in 0..nodes.length() {
                    if let Some(el)=nodes.item(i).and_then(|el|el.dyn_into::<web_sys::HtmlElement>().ok()) {
                        if el.get_bounding_client_rect().height()>0.0 {stops.push(el);}
                    }
                }
                let (Some(first),Some(last),Some(active))=(stops.first(),stops.last(),active) else {return};
                let (from,to) = if e.shift_key() {(first,last)} else {(last,first)};
                if active.is_same_node(Some(from)) {e.prevent_default();let _=to.focus();}
            }>
            <header class="companion-head">
                <h2 class="companion-heading" id="companion-title" tabindex="-1">{move || {
                    let route=app.panel.get().unwrap_or_default();
                    if app.is_import(){return live_heading(app,&route);}
                    let facts=current(app);heading(&route,&facts)
                }}</h2>
                <button class="companion-close" id="companion-close" type="button" aria-label="Close companion" on:click=move |_| close()>"×"</button>
            </header>
            <div class="companion-body"><p class="companion-position">{move || tidy_section(&app.doc().chapters[app.chapter.get()].title).to_owned()}</p>{move || {
                let route=app.panel.get().unwrap_or_default();
                if app.is_import(){return imported_panel(app,&route);}
                let facts=current(app);
                let (kind,arg)=route.split_once(':').unwrap_or((&route,""));
                let content=match kind {
                    "profile"|"bio" => if facts.iter().any(|f|matches!(f.kind,FactKind::Place)&&f.subject==arg) {atlas(app,&facts,arg)}else{person(app, &facts, arg)},
                    "journey" => journey(app, &facts, arg),
                    "atlas"|"places" => atlas(app, &facts, arg),
                    "relationships" => relationships(app, &facts, arg),
                    "families" => families(app, &facts),
                    "stats" => stats(app, &facts),
                    "recap"|"events" => recap(app, &facts),
                    _ => people(app, &facts),
                };
                let section=if matches!(kind,"profile"|"bio") && facts.iter().any(|f|matches!(f.kind,FactKind::Place)&&f.subject==arg) {"atlas"}else{kind};
                let nav = navigation(app,&facts,section).into_any();
                view! { {nav}{content} }.into_any()
            }}</div>
        </aside>
    }
}
fn heading(route: &str, facts: &[&'static Fact]) -> String {
    let (kind,arg)=route.split_once(':').unwrap_or((route,""));
    match kind {
        "profile"|"bio" => if facts.iter().any(|f| matches!(f.kind,FactKind::Character|FactKind::Place) && f.subject==arg) {arg} else {"Character"},
        "journey" => "Journey", "atlas"|"places" => "Atlas", "relationships"=>"Relationships",
        "families"=>"Families", "stats"=>"Progression", "recap"|"events"=>"Story so far", _=>"People",
    }.to_string()
}
fn navigation(app: App, facts: &[&'static Fact], route: &str) -> impl IntoView {
    let mut sections=vec![("people","People"),("recap","Story so far"),("journey","Journey"),("atlas","Atlas"),("relationships","Relationships")];
    if facts.iter().any(|f| matches!(f.kind,FactKind::Kinship)) {sections.push(("families","Families"));}
    if facts.iter().any(|f| matches!(f.kind,FactKind::Stat)) {sections.push(("stats","Progression"));}
    let selected=match route {"bio"|"profile"=>"people","places"=>"atlas","events"=>"recap",r=>r}.to_string();
    view!{
        <nav class="companion-nav" aria-label="Companion sections">
            <label for="companion-sections">"Show"</label>
            <select id="companion-sections" on:change=move |e| open(app,event_target_value(&e))>
            {sections.into_iter().map(|(value,label)| {let active=value==selected; view!{<option value=value selected=active>{label}</option>}}).collect_view()}
            </select>
        </nav>
    }
}
fn people(app: App, facts: &[&'static Fact]) -> AnyView {
    let people=unique(facts.iter().filter(|f| matches!(f.kind,FactKind::Character)).map(|f| f.subject));
    if people.is_empty(){return empty("No people recorded yet.")}
    let book=app.current_book();
    view!{<ul class="companion-list">{people.into_iter().map(|name|{
        let description=profile_fact(book,facts,name)
            .filter(|f|f.profile==ProfileRank::Identity)
            .map(|f|view!{<small class="companion-person-summary" style="display:block;line-height:1.4;margin-top:3px">{f.text}</small>});
        view!{<li><button class="companion-entry" type="button" on:click=move |_|open(app,format!("profile:{name}"))>
          <span>{name}{description}</span><span aria-hidden="true">" ›"</span>
        </button></li>}
    }).collect_view()}</ul>}.into_any()
}
fn person(app: App, facts: &[&'static Fact], name: &str) -> AnyView {
    let Some(identity)=profile_fact(app.current_book(),facts,name) else {return empty("No notes for this person yet.")};
    let subject=identity.subject;
    // Group identically evidenced relationships in a profile, never strip the names
    // or direction. A group kneeling in a single passage is one useful note.
    let mut notes:Vec<(&'static Fact,Vec<&'static str>)>=Vec::new();
    for f in facts.iter().copied().filter(|f|f.id!=identity.id &&
        matches!(f.kind,FactKind::Relationship|FactKind::Kinship|FactKind::Stat)
        && (f.subject==subject || f.object==subject)) {
        let other=if f.subject==subject {f.object} else {f.subject};
        if let Some((_,names))=notes.iter_mut().find(|(prior,_)|
            prior.kind==f.kind && prior.chapter_id==f.chapter_id &&
            prior.paragraph_id==f.paragraph_id && prior.quote==f.quote &&
            prior.text==f.text && (prior.subject==subject)==(f.subject==subject)) {
            if !names.contains(&other){names.push(other);}
        } else {notes.push((f,vec![other]));}
    }
    view!{<div class="companion-detail"><p>{identity.text}</p>{source(app,identity)}
      <ul class="companion-list">{notes.into_iter().map(|(f,names)|view!{
        <li><p>{names.join(", ")}</p><p>{f.text}</p>{source(app,f)}</li>
      }).collect_view()}</ul>
      {action(app,"All people","people".into())}</div>}.into_any()
}
fn recap(app:App,facts:&[&'static Fact])->AnyView{
    let events:Vec<_>=facts.iter().copied().filter(|f|matches!(f.kind,FactKind::Event)).collect();
    if events.is_empty(){return empty("No events recorded yet.")}
    view!{<ol class="companion-list recap-list">{events.into_iter().map(|f|view!{<li><p>{f.text}</p>{source(app,f)}</li>}).collect_view()}</ol>}.into_any()
}
fn journey(app:App, facts:&[&'static Fact], arg:&str)->AnyView{
    let mut visits:Facts=Vec::new();
    for &f in facts.iter().filter(|f|matches!(f.kind,FactKind::Visit)) {
        if !visits.iter().any(|v|v.object==f.object && v.chapter_id==f.chapter_id && v.paragraph_id==f.paragraph_id) {visits.push(f);}
    }
    if visits.is_empty(){return empty("No visits recorded yet.")}
    let ix=visits.iter().position(|f|f.id==arg).unwrap_or(visits.len()-1);
    let stop=visits[ix];
    let prev=ix.checked_sub(1).map(|n|visits[n].id);
    let next=visits.get(ix+1).map(|f|f.id);
    let total=visits.len();
    view!{
      <figure class="journey-map"><figcaption>"In reading order"</figcaption>
        <ol class="journey-stops">{visits.into_iter().enumerate().map(|(i,f)|view!{
          <li><button type="button" aria-current=if i==ix{Some("step")}else{None}
            on:click=move |_|open(app,format!("journey:{}",f.id))><span>{i+1}</span>" "{f.object}</button></li>
        }).collect_view()}</ol>
      </figure>
      <section class="companion-detail" aria-label="Selected stop"><h3>{stop.object}</h3><p>{stop.text}</p>{source(app,stop)}</section>
      <div class="companion-actions">
        <button id="previous-journey-stop" type="button" disabled=prev.is_none() on:click=move |_| if let Some(id)=prev{open(app,format!("journey:{id}"))}>"Previous stop"</button>
        <span>{format!("{} of {total}",ix+1)}</span>
        <button id="next-journey-stop" type="button" disabled=next.is_none() on:click=move |_| if let Some(id)=next{open(app,format!("journey:{id}"))}>"Next stop"</button>
      </div>
    }.into_any()
}
fn atlas(app:App, facts:&[&'static Fact], arg:&str)->AnyView{
    let places = unique(facts.iter().filter_map(|f|match f.kind{FactKind::Place=>Some(f.subject), FactKind::Visit=>Some(f.object), _=>None}));
    if places.is_empty(){return empty("No places recorded yet.")}
    let name=places.iter().copied().find(|&n|n==arg).unwrap_or(places[0]);
    let was_visited=|n:&str|facts.iter().any(|f|matches!(f.kind,FactKind::Visit)&&f.object==n);
    let points:Vec<_>=places.iter().map(|n|(*n,was_visited(n))).collect();
    let links:Facts=facts.iter().copied().filter(|f| matches!(f.kind,FactKind::Place) && !f.object.is_empty() && places.contains(&f.object) && places.contains(&f.subject) && (f.subject==name||f.object==name)).collect();
    let location_evidence:Facts=facts.iter().copied().filter(|f|match f.kind {FactKind::Place=>f.subject==name,FactKind::Visit=>f.object==name,_=>false}).collect();
    let notes=if links.is_empty() { view!{<p class="atlas-unplaced">"No map location yet."</p>}.into_any() } else {
      view!{<div class="atlas-map"><p class="atlas-caption">"Relative locations · not to scale"</p>{links.into_iter().map(|f|{
        let a=f.subject;let b=f.object;
        view!{<figure class="atlas-link"><div class="atlas-pair">
          <button class="atlas-place" type="button" aria-pressed=(a==name).to_string() on:click=move |_| open(app,format!("atlas:{a}"))>{a}</button>
          <span class="atlas-line" aria-hidden="true">" ··· "</span>
          <button class="atlas-place" type="button" aria-pressed=(b==name).to_string() on:click=move |_| open(app,format!("atlas:{b}"))>{b}</button>
        </div><figcaption>{f.text}</figcaption></figure>}
      }).collect_view()}</div>}.into_any()
    };
    view!{
      <ul class="companion-list atlas-places">{points.into_iter().map(|(place,visited)|view!{
          <li><button class="companion-entry" type="button" aria-pressed=(place==name).to_string() on:click=move |_|open(app,format!("atlas:{place}"))>
            <span>{place}</span><small>{if visited{"Visited"}else{"Mentioned"}}</small>
          </button></li>
      }).collect_view()}</ul>
      <section class="companion-detail"><h3>{name}</h3>{notes}
        {location_evidence.into_iter().map(|f|view!{
            <div class="atlas-evidence">{if f.object.is_empty() || !matches!(f.kind,FactKind::Place) {Some(view!{<p>{f.text}</p>})}else{None}}{source(app,f)}</div>
        }).collect_view()}
      </section>
    }.into_any()
}
fn relationships(app:App, facts:&[&'static Fact], arg:&str)->AnyView{
    let edges:Facts=facts.iter().copied().filter(|f|matches!(f.kind,FactKind::Relationship|FactKind::Kinship)&&!f.subject.is_empty()&&!f.object.is_empty()).collect();
    if edges.is_empty(){return empty("No relationships recorded yet.")}
    let nodes=unique(edges.iter().flat_map(|f|[f.subject,f.object]));
    let (want,pair)=arg.split_once('|').unwrap_or((arg,""));
    let center=nodes.iter().copied().find(|&n|n==want).unwrap_or(nodes[0]);
    let neighbors=unique(edges.iter().filter_map(|f|if f.subject==center{Some(f.object)}else if f.object==center{Some(f.subject)}else{None}));
    let peer=neighbors.iter().copied().find(|&n|n==pair);
    let neighbor_labels:Vec<_>=neighbors.iter().filter_map(|&n|edges.iter().rev()
        .find(|f| (f.subject==n && f.object==center) || (f.object==n && f.subject==center))
        .map(|f|(n,f.text))).collect();
    let pair_details=peer.map(|other|{
        let evidence:Facts=edges.iter().copied().filter(|f|(f.subject==center&&f.object==other)||(f.object==center&&f.subject==other)).collect();
        view!{<section class="companion-detail" aria-label="Connection"><h3>{format!("{center} & {other}")}</h3>
          {evidence.into_iter().map(|f|view!{<div><p>{f.text}</p>{source(app,f)}</div>}).collect_view()}
          {action(app,"Show their connections",format!("relationships:{other}"))}
        </section>}
    });
    view!{
      <label for="relationship-center">"Connections for"</label>
      <select id="relationship-center" on:change=move |e|open(app,format!("relationships:{}",event_target_value(&e)))>
        {nodes.into_iter().map(|n|view!{<option value=n selected=(n==center)>{n}</option>}).collect_view()}
      </select>
      <figure class="relationship-map"><figcaption>{center}</figcaption>
        <ul class="relationship-links">{neighbor_labels.into_iter().map(|(n,label)|view!{
          <li><button class="relationship-node" type="button" aria-pressed=(peer==Some(n)).to_string()
            on:click=move |_|open(app,format!("relationships:{center}|{n}"))>{n}</button><small class="relationship-caption">{label}</small></li>
        }).collect_view()}</ul>
      </figure>
      {pair_details}
    }.into_any()
}
fn families(app:App,facts:&[&'static Fact])->AnyView{
    let edges:Facts=facts.iter().copied().filter(|f|matches!(f.kind,FactKind::Kinship)).collect();
    if edges.is_empty(){return empty("No family ties recorded yet.")}
    view!{<ul class="companion-list family-list">{edges.into_iter().map(|f|view!{
      <li><h3>{format!("{} & {}",f.subject,f.object)}</h3><p>{f.text}</p>{source(app,f)}</li>
    }).collect_view()}</ul>}.into_any()
}
fn stats(app:App,facts:&[&'static Fact])->AnyView{
    let mut measurements:Facts=Vec::new();
    for &f in facts.iter().filter(|f|matches!(f.kind,FactKind::Stat)) {
      if let Some(previous)=measurements.iter_mut().find(|earlier|earlier.subject==f.subject&&earlier.object==f.object){*previous=f;}else{measurements.push(f);}
    }
    if measurements.is_empty(){return empty("No levels or stats recorded yet.")}
    view!{<ul class="companion-list progression-list">{measurements.into_iter().map(|f|view!{
      <li><h3>{f.subject}" · "{f.object}</h3><p>{f.text}</p>{source(app,f)}</li>
    }).collect_view()}</ul>}.into_any()
}


fn live_heading(app:App,route:&str)->String{
    let (kind,who)=route.split_once(':').unwrap_or((route,""));
    if kind=="profile"&&app.visible_live().iter().any(|f|f.subject==who){who.to_owned()}else{match kind{"recap"=>"Story so far","places"=>"Places",_=>"People"}.into()}
}
fn imported_panel(app:App,route:&str)->AnyView{
    let doc=app.doc();let key=doc.meta.key();let prefs=app.live.saved.with(|s|s.books.get(&key).map(|b|b.enabled).unwrap_or(false));
    let model=app.live.model.get();let ready=model.as_ref().is_some_and(|m|m.available);let busy=app.live.working.get();let stalled=app.live.stalled.get();
    let rows=app.visible_live();let (kind,arg)=route.split_once(':').unwrap_or((route,""));let section=if kind=="profile"{"people"}else{kind}.to_owned();
    let content=if kind=="profile"{
        let fs:Vec<_>=rows.iter().filter(|f|f.subject==arg&&matches!(f.kind.as_str(),"character"|"place")).cloned().collect();
        if fs.is_empty(){empty("No notes for this name yet.")}else{
            let line=app.quick_note(arg).unwrap_or_else(||"Their role isn't clear yet.".into());
            view!{<section class="companion-detail"><p>{line}</p><h3>"Mentions"</h3>{fs.into_iter().map(|f|live_source(app,f)).collect_view()}{action(app,"All people","people".into())}</section>}.into_any()}
    }else if kind=="recap"{
        let fs:Vec<_>=rows.iter().filter(|f|f.kind=="event").cloned().collect();if fs.is_empty(){empty("No events recorded here yet.")}else{view!{<ol class="companion-list">{fs.into_iter().map(|f|view!{<li><p>{f.text.clone()}</p>{live_source(app,f)}</li>}).collect_view()}</ol>}.into_any()}
    }else{
        let ty=if kind=="places"{"place"}else{"character"};let mut labels=std::collections::BTreeSet::new();let mut entries=vec![];
        for f in rows.iter().filter(|f|f.kind==ty){if !f.subject.is_empty()&&labels.insert(f.subject.clone()){
            let title=f.subject.clone();let path=format!("profile:{}",f.subject);entries.push(view!{<li><button class="companion-entry" on:click=move |_|open(app,path.clone())><span>{title}</span><span aria-hidden="true">" ›"</span></button></li>});}}
        if entries.is_empty(){empty(if kind=="places"{"No places recorded here yet."}else{"No people recorded here yet."})}else{view!{<ul class="companion-list">{entries.collect_view()}</ul>}.into_any()}
    };
    let status=app.live.status.get();let text=if busy||stalled{status}else if prefs&&ready{
        let n=app.live.done.with(|d|d.len());if n==0{"Waiting for text…".into()}else{"Up to date with your reading.".to_string()}
    }else if let Some(m)=&model{if !m.available{match m.reason.as_deref(){Some("Reading is ready. Local analysis is still being checked.")=>"You can read now. AI notes are still being tested.".into(),Some("Local analysis is not installed.")=>"The AI model isn’t installed.".into(),Some("The local model is not ready yet."|"No local model is ready.")=>"The AI model isn’t ready yet.".into(),Some(s)=>s.to_owned(),None=>"AI model unavailable.".into()}}else{"AI notes are off.".into()}}else{"Checking AI model…".into()};
    view!{<nav class="companion-nav" aria-label="Companion sections"><label for="companion-sections">"Show"</label><select id="companion-sections" on:change=move |e|open(app,event_target_value(&e))>{[("people","People"),("places","Places"),("recap","Story so far")].into_iter().map(|(k,t)|view!{<option value=k selected=(k==section)>{t}</option>}).collect_view()}</select></nav>
      {content}<section class="local-analysis" aria-label="AI notes"><h3>"AI notes"</h3><p class="analysis-status" role="status" aria-live="polite">{text}</p>
      {(ready||prefs).then(||view!{<button type="button" class="companion-link analysis-toggle" aria-pressed=prefs.to_string() on:click=move |_|app.toggle_local()>{if prefs{"Pause AI notes"}else{"Start AI notes"}}</button>})}
      {(!ready).then(||view!{<button class="companion-link" on:click=move |_|app.refresh_model()>"Check again"</button>})}
      {(stalled&&prefs&&ready).then(||view!{<button class="companion-link" on:click=move |_|{app.live.stalled.set(false);app.refresh_model();}>"Retry"</button>})}
      {model.and_then(|m|m.model).filter(|s|!s.is_empty()).map(|name|view!{<small>{name}</small>})}</section>}.into_any()
}
fn live_source(app:App,f:crate::state::live::Evidence)->AnyView{
    let doc=app.doc();let Some((c,p))=doc.locate(&f.chapter_id,&f.paragraph_id)else{return ().into_any()};
    view!{<details class="companion-source"><summary>{format!("Source · {}",doc.chapters[c].title)}</summary><small>{if f.provenance=="local_model_constrained_summary"{"Source for AI summary"}else{"Original text"}}</small><blockquote>{f.quote}</blockquote><button class="companion-link" on:click=move |_|{app.go_to(c,p);app.close_panel();}>"Go to text"</button></details>}.into_any()
}
