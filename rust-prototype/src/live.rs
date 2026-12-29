//! Owned runtime book data. The demo's static fixtures never participate in a live edition.
use super::App;
use crate::domain::{self,FactKind};
use leptos::prelude::*;
use serde::{Deserialize,Serialize,de::DeserializeOwned};
use std::{collections::{BTreeMap,BTreeSet},sync::Arc};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace=window,js_name=readerLocal,catch)]
    async fn fetch_local(method:&str,path:&str,payload:JsValue)->Result<JsValue,JsValue>;
    #[wasm_bindgen(js_namespace=window,js_name=readerStopAnalysis)]
    fn stop_inference();
}
fn error_text(e:JsValue)->String{
    js_sys::Reflect::get(&e,&JsValue::from_str("message")).ok().and_then(|v|v.as_string()).unwrap_or_else(||"Couldn't complete that action. Try again.".into())
}
async fn request<T:DeserializeOwned>(method:&str,path:&str,payload:JsValue)->Result<T,String>{
    let data=fetch_local(method,path,payload).await.map_err(error_text)?.as_string().ok_or("Nothing was returned. Try again.")?;
    serde_json::from_str(&data).map_err(|_|"Couldn't read the result. Try again.".into())
}
#[derive(Clone,Default,Deserialize,PartialEq,Eq)]
pub struct Meta {pub id:String,pub edition:String,pub title:String,#[serde(default)]pub author:String,pub format:String,#[serde(default)]pub cover:String,#[serde(default)]pub chapter_count:usize,#[serde(default)]pub source_url:Option<String>}
impl Meta{
    pub fn key(&self)->String{format!("{}:{}",self.id,self.edition)}
    pub fn cover_url(&self)->Option<String>{let p=format!("/api/books/{}/cover",self.id);(self.cover==p).then_some(p)}
    pub fn pdf_url(&self,page:usize)->Option<String>{let p=format!("/api/books/{}/source",self.id);(self.format.eq_ignore_ascii_case("pdf")&&self.source_url.as_deref()==Some(p.as_str())).then(||format!("{p}#page={}",page+1))}
}
#[derive(Clone,Default,Deserialize)]pub struct Paragraph{pub id:String,pub text:String}
#[derive(Clone,Default,Deserialize)]pub struct Chapter{pub id:String,pub title:String,pub paragraphs:Vec<Paragraph>}
#[derive(Clone,Default,Deserialize)]pub struct Doc{#[serde(default)]pub start_chapter_id:Option<String>,#[serde(flatten)]pub meta:Meta,pub chapters:Vec<Chapter>,#[serde(default)]pub warnings:Vec<String>}
impl Doc{pub fn locate(&self,ch:&str,pa:&str)->Option<(usize,usize)>{let c=self.chapters.iter().position(|x|x.id==ch)?;Some((c,self.chapters[c].paragraphs.iter().position(|x|x.id==pa)?))}}
fn fixture_doc(b:&domain::Book)->Arc<Doc>{Arc::new(Doc{start_chapter_id:None,meta:Meta{id:b.id.into(),edition:b.edition.into(),title:b.title.into(),author:b.author.into(),format:b.format.into(),cover:b.cover.into(),chapter_count:b.chapters.len(),source_url:None},warnings:vec![],chapters:b.chapters.iter().map(|c|Chapter{id:c.id.into(),title:c.title.into(),paragraphs:c.paragraphs.iter().map(|p|Paragraph{id:p.id.into(),text:p.text.into()}).collect()}).collect()})}
thread_local!{static FIXTURES:BTreeMap<String,Arc<Doc>>=domain::books().iter().map(|b|(b.id.to_string(),fixture_doc(b))).collect();}
#[derive(Clone,Debug,Default,Deserialize,PartialEq,Eq)]pub struct Evidence{#[serde(default)]pub provenance:String,#[serde(default)]pub required_paragraph_ids:Vec<String>,pub id:String,pub kind:String,#[serde(default)]pub profile:String,pub subject:String,#[serde(default)]pub object:String,pub text:String,pub quote:String,pub chapter_id:String,pub paragraph_id:String}
#[derive(Clone,Default,Deserialize)]pub struct Model{pub available:bool,#[serde(default)]pub fingerprint:String,#[serde(default)]pub model:Option<String>,#[serde(default)]pub reason:Option<String>}
#[derive(Clone,Default,Serialize,Deserialize)]pub struct BookProgress{pub anchor:Option<(String,String)>,pub seen:BTreeMap<String,BTreeSet<String>>,pub enabled:bool}
#[derive(Clone,Default,Serialize,Deserialize)]pub struct LiveSaved{pub recent:String,pub books:BTreeMap<String,BookProgress>}
#[derive(Deserialize)]struct Shelf{books:Vec<Meta>}
#[derive(Deserialize)]struct Imported{book:Meta,#[serde(default)]duplicate:bool}
#[derive(Deserialize)]struct Whole{book:Doc}
#[derive(Deserialize)]struct Batch{facts:Vec<Evidence>,cached:bool,model:String,#[serde(default)]fingerprint:String,#[serde(default)]no_evidence:bool}
#[derive(Clone,Copy)]pub struct Live{
    pub shelf:RwSignal<Vec<Meta>>,pub active:RwSignal<Option<Arc<Doc>>>,pub saved:RwSignal<LiveSaved>,pub model:RwSignal<Option<Model>>,pub shelf_message:RwSignal<String>,pub busy:RwSignal<bool>,
    /// Reader-independent cache of accepted facts for this browser session and one edition only.
    pub facts:RwSignal<Arc<BTreeMap<String,Evidence>>>, pub done:RwSignal<BTreeSet<(String,String)>>, pub status:RwSignal<String>,pub working:RwSignal<bool>,pub stalled:RwSignal<bool>,pub available:RwSignal<bool>, pub hydrate_ticket:RwSignal<u32>, pub hydrated:RwSignal<bool>,pub fetched:RwSignal<BTreeMap<String,u64>>,pub epoch:RwSignal<u32>
}
const STORE:&str="iggy.reader.import.progress.v1";
impl Live{
    pub fn new()->Self{
        let saved=super::storage().and_then(|s|s.get_item(STORE).ok().flatten()).filter(|s|s.len()<8*1024*1024).and_then(|s|serde_json::from_str(&s).ok()).unwrap_or_default();
        Self{shelf:RwSignal::new(vec![]),active:RwSignal::new(None),saved:RwSignal::new(saved),model:RwSignal::new(None),shelf_message:RwSignal::new(String::new()),busy:RwSignal::new(false),facts:RwSignal::new(Arc::new(BTreeMap::new())),done:RwSignal::new(BTreeSet::new()),status:RwSignal::new(String::new()),working:RwSignal::new(false),stalled:RwSignal::new(false),available:RwSignal::new(false),hydrate_ticket:RwSignal::new(0),hydrated:RwSignal::new(false),fetched:RwSignal::new(BTreeMap::new()),epoch:RwSignal::new(0)}
    }
}
fn id_ok(s:&str)->bool{!s.is_empty() && s.len()<=180 && s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-')}
fn valid_meta(m:&Meta)->bool{id_ok(&m.id)&&!m.edition.is_empty()&&matches!(m.format.as_str(),"EPUB"|"PDF")}
impl App{
    pub fn doc(self)->Arc<Doc>{
        if let Some(b)=self.live.active.get(){return b;}
        let id=self.book_id.get(); FIXTURES.with(|s|s.get(&id).or_else(||s.values().next()).cloned().unwrap_or_else(||Arc::new(Doc::default())))
    }
    pub fn is_import(self)->bool{self.live.active.with(|v|v.is_some())}
    pub fn setup_live(self){
        self.watch_notes();
        Effect::new(move |_|{
            self.live.saved.with(|s|if let (Some(st),Ok(raw))=(super::storage(),serde_json::to_string(s)){if st.set_item(STORE,&raw).is_err(){self.live.shelf_message.set("Couldn't save your place.".into());}});
        });
        leptos::task::spawn_local(async move{
            let auto=window().location().hash().unwrap_or_default()=="#reader";
            match request::<Shelf>("GET","/api/books",JsValue::UNDEFINED).await{
                Ok(s)=>{self.live.available.set(true);let books=s.books.into_iter().filter(valid_meta).collect::<Vec<_>>();
                    let target=self.live.saved.with_untracked(|s|s.recent.clone()); let can=books.iter().any(|b|b.id==target);
                    self.live.shelf.set(books); if auto&&can&&self.screen.get_untracked()=="opening"{self.load_book(&target).await;}else if self.screen.get_untracked()=="opening"{self.library();}
                }, Err(_)=>{self.live.shelf_message.set("Couldn't load your library.".into());if self.screen.get_untracked()=="opening"{self.library();}}
            }
            self.refresh_model();
        });
        // React to user opt-in, exact reading position and successful previous batches.
        // Only one bounded local request runs at a time; pause invalidates its result.
        Effect::new(move |_|{
            let screen=self.screen.get();let active=self.live.active.get();let _=(self.chapter.get(),self.paragraph.get(),self.live.done.with(|s|s.len()));
            let enabled=active.as_ref().map(|b|self.live.saved.with(|s|s.books.get(&b.meta.key()).is_some_and(|x|x.enabled))).unwrap_or(false);
            let ready=self.live.model.with(|m|m.as_ref().is_some_and(|x|x.available));
            if screen!="reader"||!enabled||!ready||!self.live.hydrated.get()||self.live.working.get()||self.live.stalled.get(){return;}
            if let Some(book)=active{let current=(self.chapter.get_untracked(),self.paragraph.get_untracked());
                let found=self.live.saved.with_untracked(|s|self.live.done.with_untracked(|done|s.books.get(&book.meta.key()).and_then(|progress|{
                    // Reader's current chapter first; earlier chapters only when they were actually read.
                    let mut order=std::iter::once(current.0).chain(0..current.0);
                    order.find_map(|ci|{let ch=book.chapters.get(ci)?;let seen=progress.seen.get(&ch.id)?;let mut ids=Vec::new();
                        for (pi,p) in ch.paragraphs.iter().enumerate(){if ci==current.0&&pi>current.1{break;}
                            let eligible=seen.contains(&p.id)&&!done.contains(&(ch.id.clone(),p.id.clone()));
                            if !eligible {if !ids.is_empty(){break;}continue;} ids.push(p.id.clone());if ids.len()>=8{break;}}
                        (!ids.is_empty()).then(||(ci,ids))
                    })
                })));
                if let Some((ci,ids))=found{self.analyze(book,ci,ids);}
            }
        });
    }
    pub fn refresh_model(self){leptos::task::spawn_local(async move{let m=request::<Model>("GET","/api/model",JsValue::UNDEFINED).await.unwrap_or(Model{available:false,fingerprint:String::new(),model:None,reason:Some("AI model unavailable.".into())});let previous=self.live.model.with_untracked(|old|old.as_ref().map(|v|v.fingerprint.clone()).unwrap_or_default());if !previous.is_empty()&&m.fingerprint!=previous{self.stop_local();self.live.done.set(BTreeSet::new());self.live.fetched.set(BTreeMap::new());self.live.facts.set(Arc::new(BTreeMap::new()));self.live.stalled.set(false);}self.live.model.set(Some(m));});}
    pub fn stop_local(self){stop_inference();self.live.epoch.update(|x|*x=x.wrapping_add(1));self.live.working.set(false);}
    pub fn toggle_local(self){if let Some(b)=self.live.active.get_untracked(){
        self.stop_local();self.live.stalled.set(false);self.live.status.set(String::new());self.live.saved.update(|s|{let entry=s.books.entry(b.meta.key()).or_default();entry.enabled=!entry.enabled;});
    }}
    fn analyze(self,b:Arc<Doc>,ci:usize,ids:Vec<String>){
        let Some(ch)=b.chapters.get(ci) else{return};let cid=ch.id.clone();let version=self.live.epoch.get_untracked();
        self.live.working.set(true);self.live.status.set(format!("Making notes for {}…",ch.title));
        let body=serde_json::json!({"chapter_id":cid,"paragraph_ids":ids}).to_string();
        leptos::task::spawn_local(async move{
            let result=request::<Batch>("POST",&format!("/api/books/{}/analyze",b.meta.id),JsValue::from_str(&body)).await;
            if self.live.epoch.get_untracked()!=version{return;}
            match result{Ok(r)=>{
                if !r.no_evidence && self.live.model.with_untracked(|m|m.as_ref().is_some_and(|m|!m.fingerprint.is_empty()&&m.fingerprint!=r.fingerprint)){self.live.stalled.set(true);self.live.working.set(false);self.live.status.set("AI model changed. Try again.".into());self.refresh_model();return;}
                let ch=&b.chapters[ci];let facts=r.facts.into_iter().map(|mut f|{f.required_paragraph_ids=ids.clone();f}).filter(|f|f.chapter_id==cid&&ids.contains(&f.paragraph_id)&&!f.quote.is_empty()&&ch.paragraphs.iter().any(|p|p.id==f.paragraph_id&&p.text.contains(&f.quote))).collect::<Vec<_>>();
                self.live.facts.update(|a|{let m=Arc::make_mut(a);for f in facts{m.insert(format!("{}:{}:{}",f.chapter_id,f.paragraph_id,f.id),f);}});
                self.live.done.update(|s|for id in ids{s.insert((cid.clone(),id));});
                self.live.status.set(if r.no_evidence{"No reliable notes here yet.".into()}else if r.cached{format!("Saved notes · {}",r.model)}else{format!("Updated notes · {}",r.model)});
            },Err(e)=>{self.live.status.set(e);self.live.stalled.set(true);}}
            self.live.working.set(false);
        });
    }
    pub fn names(self)->Vec<(String,(usize,usize))>{
        if let Some(b)=self.live.active.get(){
            let mut seen=BTreeMap::<String,(usize,usize)>::new();for f in self.visible_live(){if matches!(f.kind.as_str(),"character"|"place")&&!f.subject.is_empty(){if let Some(at)=b.locate(&f.chapter_id,&f.paragraph_id){seen.entry(f.subject).and_modify(|old|*old=(*old).min(at)).or_insert(at);}}}return seen.into_iter().collect();
        }
        let b=self.current_book();self.visible_facts().into_iter().filter(|f|matches!(f.kind,FactKind::Character|FactKind::Place)&&!f.subject.is_empty()).filter_map(|f|b.locate(f.chapter_id,f.paragraph_id).map(|at|(f.subject.to_string(),at))).collect()
    }
    pub fn quick_note(self,name:&str)->Option<String>{
        if self.is_import(){let rows=self.visible_live();let f=rows.iter().filter(|f|f.subject==name&&matches!(f.kind.as_str(),"character"|"place")).max_by_key(|f|(f.profile=="identity",f.provenance=="local_model_constrained_summary"))?;return Some(if f.profile=="identity" {f.text.clone()}else if f.kind=="place"{"Not enough is known about this place yet.".into()}else{"Their role isn't clear yet.".into()});}
        let rows=self.visible_facts();rows.iter().any(|f|f.subject==name&&matches!(f.kind,FactKind::Character|FactKind::Place)).then(||crate::companion::reminder_text(self.current_book(),&rows,name))
    }
    pub fn visible_live(self)->Vec<Evidence>{
        let Some(b)=self.live.active.get()else{return vec![]};let cur=(self.chapter.get(),self.paragraph.get());
        self.live.saved.with(|s|self.live.facts.with(|m|{
            let Some(prog)=s.books.get(&b.meta.key())else{return vec![]};let mut items:Vec<_>=m.values().filter_map(|f|{
                let at=b.locate(&f.chapter_id,&f.paragraph_id)?;if at>cur||!prog.seen.get(&f.chapter_id).is_some_and(|read|read.contains(&f.paragraph_id)&&f.required_paragraph_ids.iter().all(|p|read.contains(p)&&b.locate(&f.chapter_id,p).is_some_and(|a|a<=cur))){return None}
                Some((at,f.clone()))
            }).collect();items.sort_by_key(|(at,_)|*at);items.into_iter().map(|(_,f)|f).collect()
        }))
    }
    pub async fn import_local(self,file:web_sys::File)->Result<bool,String>{
        if self.live.busy.get_untracked(){return Err("A book is already opening.".into());}
        let name=file.name();let ext=name.rsplit_once('.').map(|(_,ext)|ext.to_ascii_lowercase()).unwrap_or_default();
        if !matches!(ext.as_str(),"epub"|"pdf"){return Err("Choose an EPUB or PDF file.".into());}
        if file.size()==0.0{return Err("This file is empty.".into());}
        self.live.busy.set(true);
        let result=request::<Imported>("POST",&format!("/api/import?format={ext}"),file.into()).await;
        self.live.busy.set(false);
        let imported=result?;let m=imported.book;if !valid_meta(&m){return Err("Couldn't open this book.".into());}
        self.live.available.set(true);self.live.shelf.update(|bs|{bs.retain(|b|b.id!=m.id);bs.insert(0,m.clone());});
        self.load_book(&m.id).await;if self.live.active.with_untracked(|b|b.as_ref().is_some_and(|b|b.meta.id==m.id)){Ok(imported.duplicate)}else{Err(self.live.shelf_message.get_untracked())}
    }
    pub async fn load_book(self,id:&str){
        if !id_ok(id)||self.live.busy.get_untracked(){return;}self.live.busy.set(true);self.live.shelf_message.set("Opening book…".into());
        let r=request::<Whole>("GET",&format!("/api/books/{id}"),JsValue::UNDEFINED).await;
        self.live.busy.set(false);
        match r{Ok(Whole{book})if book.meta.id==id&&valid_meta(&book.meta)&&!book.chapters.is_empty()=>{
            self.stop_local();let b=Arc::new(book);let (c,p)=self.live.saved.with_untracked(|s|s.books.get(&b.meta.key()).and_then(|r|r.anchor.as_ref()).and_then(|(c,p)|{let ix=b.chapters.iter().position(|ch|ch.id==*c)?;Some((ix,b.chapters[ix].paragraphs.iter().position(|pa|pa.id==*p).unwrap_or(0)))}).unwrap_or_else(||(b.start_chapter_id.as_ref().and_then(|id|b.chapters.iter().position(|c|&c.id==id)).unwrap_or(0),0)));
            let bid=b.meta.id.clone();self.live.saved.update(|s|s.recent=bid.clone());self.live.stalled.set(false);self.live.hydrated.set(false);self.live.fetched.set(BTreeMap::new());self.live.facts.set(Arc::new(BTreeMap::new()));self.live.done.set(BTreeSet::new());self.live.status.set(String::new());
            self.chapter.set(c);self.paragraph.set(p);self.live.active.set(Some(b));self.book_id.set(bid);self.live.shelf_message.set(String::new());self.remember(c,p);self.close_panel();self.screen.set("reader");self.navigation.update(|n|*n=n.wrapping_add(1));let _=window().location().set_hash("reader");self.refresh_model();
        },other=>{self.live.shelf_message.set(other.err().unwrap_or("No readable pages were found.".into()));if self.screen.get_untracked()=="opening"{self.library();}}}
    }
    pub fn remember_live(self,b:&Doc,c:usize,p:usize){
        let Some(ch)=b.chapters.get(c) else{return};let pa=ch.paragraphs.get(p);let pid=pa.map(|p|p.id.as_str()).unwrap_or("");
        if self.chapter.get_untracked()!=c{self.chapter.set(c);}if self.paragraph.get_untracked()!=p{self.paragraph.set(p);}
        if self.live.saved.with_untracked(|s|s.books.get(&b.meta.key()).is_some_and(|r|r.anchor.as_ref().is_some_and(|(cid,id)|cid==&ch.id&&id==pid))){return;}
        self.live.saved.update(|s|{let r=s.books.entry(b.meta.key()).or_default();r.anchor=Some((ch.id.clone(),pid.to_string()));if pa.is_some(){r.seen.entry(ch.id.clone()).or_default().insert(pid.to_string());}});
    }
    pub fn mark_live(self,b:&Doc,ci:usize,pi:usize){if ci>=b.chapters.len(){return;}self.live.saved.update(|s|{let r=s.books.entry(b.meta.key()).or_default();for (i,c) in b.chapters.iter().enumerate().take(ci+1){let seen=r.seen.entry(c.id.clone()).or_default();for p in c.paragraphs.iter().take(if i==ci{pi.saturating_add(1)}else{usize::MAX}){seen.insert(p.id.clone());}}});self.go_to(ci,pi);}
}
#[derive(Clone,Serialize)]struct ReadScope{chapter_id:String,paragraph_ids:Vec<String>}
#[derive(Deserialize)]struct SavedNotes{facts:Vec<Evidence>}
impl App{
    fn watch_notes(self){
        Effect::new(move |_|{
            let screen=self.screen.get();let b=self.live.active.get();
            let cursor=(self.chapter.get(),self.paragraph.get());self.live.saved.track();
            // A later page, book or model invalidates a scheduled read; this never starts a model.
            self.live.model.track();
            let t=self.live.hydrate_ticket.get_untracked().wrapping_add(1);self.live.hydrate_ticket.set(t);
            if screen!="reader"{return;}let Some(book)=b else{return};
            set_timeout(move||{if self.live.hydrate_ticket.get_untracked()!=t{return;}
                leptos::task::spawn_local(async move{self.restore_notes(book,cursor,t).await;});
            },std::time::Duration::from_millis(260));
        });
    }
    async fn restore_notes(self,b:Arc<Doc>,cursor:(usize,usize),ticket:u32){
        use std::hash::{Hash,Hasher,DefaultHasher};
        let (scopes,signatures)=self.live.saved.with_untracked(|s|{
            let mut list:Vec<ReadScope>=vec![];let mut signs=BTreeMap::new();
            if let Some(prog)=s.books.get(&b.meta.key()){
                for (ci,ch) in b.chapters.iter().enumerate().take(cursor.0+1){
                    let Some(already)=prog.seen.get(&ch.id)else{continue;};
                    let ids:Vec<String>=ch.paragraphs.iter().enumerate().take(if ci==cursor.0{cursor.1+1}else{usize::MAX}).filter(|(_,p)|already.contains(&p.id)).map(|(_,p)|p.id.clone()).collect();
                    if ids.is_empty(){continue;}let mut hasher=DefaultHasher::new();ids.hash(&mut hasher);let sign=hasher.finish();
                    if self.live.fetched.with_untracked(|m|m.get(&ch.id)==Some(&sign)){continue;} signs.insert(ch.id.clone(),sign);
                    let mut i=0;while i<ids.len(){let mut end=i;let mut chars=0usize;while end<ids.len()&&end-i<4096&&chars<120_000{chars+=ids[end].len()+4;end+=1;}
                        list.push(ReadScope{chapter_id:ch.id.clone(),paragraph_ids:ids[i..end].to_vec()});if end==ids.len(){break;}i=end-end.saturating_sub(i+1).min(31);}
                }
            }(list,signs)
        });
        let mut off=0;let mut ok=true;
        while off<scopes.len(){if self.live.hydrate_ticket.get_untracked()!=ticket{return;}let mut end=off;let mut ids=0;let mut bytes=0;
            while end<scopes.len()&&end-off<160{let ch=&scopes[end];let n=ch.paragraph_ids.len();let size=ch.paragraph_ids.iter().map(|p|p.len()+4).sum::<usize>()+ch.chapter_id.len()+40;
                if end>off&&(ids+n>7500||bytes+size>360_000||scopes[off..end].iter().any(|x|x.chapter_id==ch.chapter_id)){break;}ids+=n;bytes+=size;end+=1;}
            let r=request::<SavedNotes>("POST",&format!("/api/books/{}/notes",b.meta.id),JsValue::from_str(&serde_json::json!({"chapters":&scopes[off..end]}).to_string())).await;
            if self.live.hydrate_ticket.get_untracked()!=ticket{return;}
            match r{
                Ok(notes)=>{let mut incoming=vec![];for mut f in notes.facts{
                    let Some(scope)=scopes[off..end].iter().find(|s|s.chapter_id==f.chapter_id&&s.paragraph_ids.contains(&f.paragraph_id))else{continue};
                    let Some((ci,pi))=b.locate(&f.chapter_id,&f.paragraph_id)else{continue};
                    if f.quote.is_empty()||!b.chapters[ci].paragraphs[pi].text.contains(&f.quote){continue;}
                    if f.required_paragraph_ids.is_empty(){f.required_paragraph_ids=scope.paragraph_ids.clone();}
                    if !f.required_paragraph_ids.iter().all(|p|scope.paragraph_ids.contains(p)){continue;}
                    incoming.push(f);
                }
                if !incoming.is_empty(){self.live.done.update(|d|for f in &incoming{for p in &f.required_paragraph_ids{d.insert((f.chapter_id.clone(),p.clone()));}});self.live.facts.update(|a|{let m=Arc::make_mut(a);for f in incoming{m.insert(format!("{}:{}:{}",f.chapter_id,f.paragraph_id,f.id),f);}});}
                },Err(_)=>{ok=false;break;}
            }
            off=end;
        }
        if self.live.hydrate_ticket.get_untracked()==ticket{if ok{self.live.fetched.update(|m|m.extend(signatures));}self.live.hydrated.set(true);}
    }
}
