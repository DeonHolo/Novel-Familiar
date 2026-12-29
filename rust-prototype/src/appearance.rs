//! All appearance preferences and named color presets are local to this reader.
use leptos::prelude::*;
use serde::{Deserialize,Serialize};
use wasm_bindgen::JsCast;

const STORE:&str="iggy.reader.appearance.v2";
const OLD_COLORS:&str="iggy.reader.appearance.colors.v1";
const MAX_UNDO:usize=20;
const MAX_PRESETS:usize=12;

#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub struct Palette{pub text:String,pub paper:String}
impl Palette{
    pub fn valid(&self)->bool{valid_color(&self.text)&&valid_color(&self.paper)}
}
fn valid_color(s:&str)->bool{s.len()==7&&s.starts_with('#')&&s[1..].bytes().all(|b|b.is_ascii_hexdigit())}
pub fn theme_colors(theme:&str)->Palette{
    let (text,paper)=match theme{"night"=>("#eceee5","#202421"),"sepia"=>("#3b3224","#f2e7d0"),_=>("#202521","#faf9f5")};
    Palette{text:text.into(),paper:paper.into()}
}
fn theme(theme:&str)->&str{match theme{"sepia"|"night"=>theme,_=>"paper"}}
fn size_step(n:u16,min:u16,max:u16,step:u16)->u16{let n=n.clamp(min,max); min+((n-min+step/2)/step)*step}

#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(default)]
pub struct ReaderStyle{
    pub theme:String,pub font:String,pub size:u16,pub line_height:u16,
    pub paragraph_gap:u16,pub width:u16,pub align:String,pub paginated:bool,
    pub highlight:bool,pub colors:Option<Palette>,
}
impl Default for ReaderStyle{
    fn default()->Self{Self{theme:"paper".into(),font:"serif".into(),size:20,line_height:170,paragraph_gap:100,width:736,align:"left".into(),paginated:false,highlight:true,colors:None}}
}
impl ReaderStyle{
    fn normalize(&mut self){
        self.theme=theme(&self.theme).into();
        if !matches!(self.font.as_str(),"serif"|"sans"|"book"){self.font="serif".into();}
        if !matches!(self.align.as_str(),"left"|"center"|"right"|"justify"){self.align="left".into();}
        self.size=size_step(self.size,14,40,2);
        self.line_height=size_step(self.line_height,140,220,10);
        self.paragraph_gap=size_step(self.paragraph_gap,0,150,25);
        self.width=size_step(self.width,480,960,32);
        if self.colors.as_ref().is_some_and(|c|!c.valid()){self.colors=None;}
    }
    pub fn palette(&self)->Palette{self.colors.clone().unwrap_or_else(||theme_colors(&self.theme))}
    pub fn legacy_leading(&self)->String{if self.line_height<160{"tight"}else if self.line_height>=190{"relaxed"}else{"standard"}.into()}
    pub fn css(&self)->String{
        let family=match self.font.as_str(){"sans"=>"system-ui, sans-serif","book"=>"Cambria, 'Palatino Linotype', serif",_=>"Georgia, 'Times New Roman', serif"};
        format!("--reader-size:{}px;--reader-family:{};--reader-leading:{:.2};--reader-gap:{:.2}em;--reader-width:{}px;--reader-align:{}",self.size,family,self.line_height as f64/100.0,self.paragraph_gap as f64/100.0,self.width,self.align)
    }
}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
struct NamedColors{name:String,theme:String,palette:Palette}
#[derive(Clone,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
#[serde(default)]
struct Snapshot{style:ReaderStyle,presets:Vec<NamedColors>}
fn preset_name(s:&str)->Option<String>{
    let name=s.trim();(!name.is_empty()&&name.chars().count()<=40&&!name.chars().any(char::is_control)).then(||name.to_string())
}
impl Snapshot{
    fn normalize(&mut self){
        self.style.normalize();
        let mut names=std::collections::BTreeSet::new();
        self.presets.retain_mut(|p|{
            let Some(name)=preset_name(&p.name)else{return false};
            if !p.palette.valid()||!names.insert(name.to_lowercase()){return false;}
            p.name=name;p.theme=theme(&p.theme).into();true
        });
        self.presets.truncate(MAX_PRESETS);
    }
}
#[derive(Clone,Debug,Default,Serialize,Deserialize)]
#[serde(default)]
struct Stored{current:Snapshot,undo:Vec<Snapshot>}
impl Stored{
    fn normalize(&mut self){self.current.normalize();self.undo.truncate(MAX_UNDO);for p in &mut self.undo{p.normalize();}}
    fn record(&mut self,before:Snapshot){self.undo.push(before);if self.undo.len()>MAX_UNDO{self.undo.remove(0);}}
}
fn storage()->Option<web_sys::Storage>{window().local_storage().ok().flatten()}
#[derive(Clone,Copy)]
pub struct Preferences{
    data:RwSignal<Stored>,pub current:Memo<ReaderStyle>,group:RwSignal<Option<&'static str>>,
}
impl Preferences{
    pub fn new(old_theme:String,old_font:String,old_leading:String,old_size:u16,old_pages:bool)->Self{
        let mut saved=storage().and_then(|s|s.get_item(STORE).ok().flatten()).filter(|s|s.len()<128*1024).and_then(|s|serde_json::from_str::<Stored>(&s).ok()).unwrap_or_else(||{
            let colors=storage().and_then(|s|s.get_item(OLD_COLORS).ok().flatten()).and_then(|s|s.split_once('/').map(|(text,paper)|Palette{text:text.into(),paper:paper.into()})).filter(Palette::valid);
            let style=ReaderStyle{theme:old_theme,font:old_font,size:if old_size==0{20}else{old_size},line_height:match old_leading.as_str(){"tight"=>150,"relaxed"=>200,_=>170},paginated:old_pages,colors,..ReaderStyle::default()};
            Stored{current:Snapshot{style,presets:vec![]},undo:vec![]}
        });
        saved.normalize();
        let data=RwSignal::new(saved);let current=Memo::new(move |_|data.with(|d|d.current.style.clone()));
        Self{data,current,group:RwSignal::new(None)}
    }
    pub fn watch(self){
        Effect::new(move |_|{let json=self.data.with(|d|serde_json::to_string(d));if let (Some(s),Ok(raw))=(storage(),json){let _=s.set_item(STORE,&raw);}});
    }
    pub fn finish(self){self.group.set(None);}
    fn edit(self,key:&'static str,continuous:bool,f:impl FnOnce(&mut Snapshot)){
        let merge=continuous&&self.group.get_untracked()==Some(key);
        let mut changed=false;
        self.data.update(|d|{let before=d.current.clone();let mut after=before.clone();f(&mut after);after.normalize();if before!=after{changed=true;if !merge{d.record(before);}d.current=after;}});
        self.group.set(if continuous&&(merge||changed){Some(key)}else{None});
    }
    pub fn style(self,f:impl FnOnce(&mut ReaderStyle)){self.edit("",false,move |d|f(&mut d.style));}
    fn style_continuous(self,key:&'static str,f:impl FnOnce(&mut ReaderStyle)){self.edit(key,true,move |d|f(&mut d.style));}
    pub fn undo(self){self.finish();self.data.update(|d|if let Some(prior)=d.undo.pop(){d.current=prior;});}
    fn reset(self){self.style(|s|*s=ReaderStyle::default());}
    fn can_undo(self)->bool{self.data.with(|d|!d.undo.is_empty())}
    fn is_default(self)->bool{self.current.get()==ReaderStyle::default()}
    fn presets(self)->Vec<NamedColors>{self.data.with(|d|d.current.presets.clone())}
    fn save(self,name:&str)->bool{
        let Some(name)=preset_name(name)else{return false};
        let existing=self.data.with_untracked(|d|d.current.presets.iter().any(|p|p.name.to_lowercase()==name.to_lowercase()));
        if !existing&&self.data.with_untracked(|d|d.current.presets.len()>=MAX_PRESETS){return false;}
        self.edit("",false,move |d|{
            let p=NamedColors{name:name.clone(),theme:d.style.theme.clone(),palette:d.style.palette()};
            if let Some(old)=d.presets.iter_mut().find(|p|p.name.to_lowercase()==name.to_lowercase()){*old=p;}else{d.presets.push(p);}
        });true
    }
    fn apply(self,name:&str){
        let p=self.data.with_untracked(|d|d.current.presets.iter().find(|p|p.name==name).cloned());
        if let Some(p)=p{self.style(move |s|{s.theme=p.theme;s.colors=Some(p.palette);});}
    }
    fn delete(self,name:&str){let name=name.to_owned();self.edit("",false,move |d|d.presets.retain(|p|p.name!=name));}
    fn matching_preset(self)->String{
        let s=self.current.get();let palette=s.palette();self.presets().into_iter().find(|p|p.theme==s.theme&&p.palette==palette).map(|p|p.name).unwrap_or_default()
    }
}
fn contrast(c:&Palette)->f64{
    fn light(s:&str)->f64{let chan=|i|{let v=u8::from_str_radix(&s[i..i+2],16).unwrap_or(0) as f64/255.;if v<=0.04045{v/12.92}else{((v+0.055)/1.055).powf(2.4)}};chan(1)*0.2126+chan(3)*0.7152+chan(5)*0.0722}
    let a=light(&c.text);let b=light(&c.paper);(a.max(b)+0.05)/(a.min(b)+0.05)
}
#[derive(Clone,Copy,PartialEq,Eq)]
enum Range{Size,Line,Gap,Width}
impl Range{
    fn config(self)->(&'static str,&'static str,u16,u16,u16){match self{Self::Size=>("reader-text-size","Text size",14,40,2),Self::Line=>("reader-line-height","Line height",140,220,10),Self::Gap=>("reader-paragraph-gap","Paragraph spacing",0,150,25),Self::Width=>("reader-page-width","Page width",480,960,32)}}
    fn get(self,s:&ReaderStyle)->u16{match self{Self::Size=>s.size,Self::Line=>s.line_height,Self::Gap=>s.paragraph_gap,Self::Width=>s.width}}
    fn set(self,s:&mut ReaderStyle,v:u16){match self{Self::Size=>s.size=v,Self::Line=>s.line_height=v,Self::Gap=>s.paragraph_gap=v,Self::Width=>s.width=v}}
    fn label(self,v:u16)->String{match self{Self::Line|Self::Gap=>format!("{:.2}×",v as f64/100.),_=>format!("{v} px")}}
}
fn range(p:Preferences,k:Range)->impl IntoView{
    let (id,label,min,max,step)=k.config();
    let value=move||k.get(&p.current.get());
    let apply=move|raw:String|{if let Ok(v)=raw.parse::<u16>(){p.style_continuous(id,move |s|k.set(s,v));}};
    view!{<div class="reader-range">
      <div class="reader-range-heading"><label for=id>{label}</label><output for=id>{move||k.label(value())}</output></div>
      <div class="reader-range-track">
        {(k==Range::Size).then(||view!{<button class="reader-size-button" type="button" aria-label="Decrease text size" disabled=move||{value()<=min} on:click=move |_|p.style(|s|k.set(s,k.get(s).saturating_sub(step).max(min)))>"A−"</button>})}
        <input id=id type="range" min=min max=max step=step list=if k==Range::Size{Some("reader-size-ticks")}else{None} aria-valuetext=move||k.label(value()) prop:value=move||value().to_string()
          on:input=move|e|apply(event_target_value(&e)) on:change=move|e|{apply(event_target_value(&e));p.finish();}/>
        {(k==Range::Size).then(||view!{<button class="reader-size-button" type="button" aria-label="Increase text size" disabled=move||{value()>=max} on:click=move |_|p.style(|s|k.set(s,(k.get(s)+step).min(max)))>"A+"</button>})}
      </div>
      {(k==Range::Size).then(||view!{<datalist id="reader-size-ticks">{(14..=40).step_by(2).map(|n|view!{<option value=n/>}).collect_view()}</datalist>})}
    </div>}
}
fn color_input(p:Preferences,text:bool)->impl IntoView{
    let title=if text{"Text color"}else{"Paper color"};
    let change=move |v:String|if valid_color(&v){p.style_continuous(title,move |s|{let mut colors=s.palette();if text{colors.text=v}else{colors.paper=v};s.colors=Some(colors);})};
    view!{<label>{if text{"Text"}else{"Background"}}<input type="color" aria-label=title prop:value=move||{let q=p.current.get().palette();if text{q.text}else{q.paper}}
        on:input=move|e|change(event_target_value(&e)) on:change=move|e|{change(event_target_value(&e));p.finish();}/></label>}
}
pub fn settings_panel(p:Preferences,dismiss:impl Fn()+Copy+'static)->impl IntoView{
    on_cleanup(move||p.finish());
    let name=RwSignal::new(String::new());let feedback=RwSignal::new(String::new());
    let can_save=move||preset_name(&name.get()).is_some();
    let submit=move||{p.finish();if p.save(&name.get_untracked()){feedback.set("Saved.".into());name.set(String::new());}else{feedback.set("Choose a name, or remove an old preset.".into());}};
    let undo=move||{feedback.set(String::new());p.undo();};
    view!{<section class="reader-popover reader-settings" aria-label="Reading appearance"
        on:keydown=move |e:web_sys::KeyboardEvent| {
            if e.ctrl_key()&&!e.shift_key()&&!e.alt_key()&&!e.meta_key()&&e.key().eq_ignore_ascii_case("z") {
                let editing=e.target().and_then(|v|v.dyn_into::<web_sys::Element>().ok()).is_some_and(|el|el.matches("input[type=text],input:not([type]),textarea,[contenteditable=true]").unwrap_or(false));
                if !editing&&p.can_undo(){e.prevent_default();e.stop_propagation();undo();}
            }
        }>
      <header><h2>"Appearance"</h2><button id="reader-appearance-close" type="button" aria-label="Close appearance" on:click=move |_|{p.finish();dismiss();}>"×"</button></header>
      <fieldset><legend>"Theme"</legend><div class="reader-themes">{[("paper","Paper"),("sepia","Sepia"),("night","Night")].into_iter().map(|(key,label)|{
        let c=theme_colors(key);view!{<button type="button" class="reader-choice reader-theme" aria-label=label aria-pressed=move||{let s=p.current.get();(s.theme==key&&s.colors.is_none()).to_string()}
            on:click=move |_|p.style(|s|{s.theme=key.into();s.colors=None;})><span class="reader-theme-swatch" aria-hidden="true" style=format!("background:{};color:{}",c.paper,c.text)>"Aa"</span>{label}</button>}
      }).collect_view()}</div></fieldset>
      <Show when=move||!p.presets().is_empty()><div class="reader-presets"><label for="reader-color-preset">"Saved colors"</label><div class="reader-preset-row">
        <select id="reader-color-preset" prop:value=move||p.matching_preset() on:change=move|e|{let n=event_target_value(&e);if !n.is_empty(){p.apply(&n);feedback.set(String::new());}}>
          <option value="">"Choose…"</option>{move||{let selected=p.matching_preset();p.presets().into_iter().map(|c|{let value=c.name.clone();let active=value==selected;view!{<option value=value selected=active>{c.name}</option>}}).collect_view()}}
        </select><button id="reader-remove-preset" type="button" disabled=move||p.matching_preset().is_empty() on:click=move |_|{let n=p.matching_preset();if !n.is_empty(){p.delete(&n);feedback.set("Preset removed.".into());}}>"Remove"</button></div></div></Show>
      <details class="reader-custom-colors"><summary>"Custom colors"</summary>
        {color_input(p,true)}{color_input(p,false)}
        <span aria-live="polite">{move||if contrast(&p.current.get().palette())<4.5{"Low contrast"}else{"Good contrast"}}</span>
        <button type="button" disabled=move||p.current.get().colors.is_none() on:click=move |_|p.style(|s|s.colors=None)>"Use theme colors"</button>
        <div class="reader-save-preset"><input type="text" maxlength="40" aria-label="Preset name" placeholder="Preset name" prop:value=move||name.get()
            on:input=move|e|{name.set(event_target_value(&e));feedback.set(String::new());}
            on:keydown=move|e:web_sys::KeyboardEvent|if e.key()=="Enter"&&can_save(){e.prevent_default();submit();}/><button id="reader-save-preset" type="button" disabled=move||!can_save() on:click=move |_|submit()>"Save"</button></div>
        <p class="reader-preset-feedback" role="status">{move||feedback.get()}</p>
      </details>
      <fieldset class="reader-font-options"><legend>"Font"</legend>{[("serif","Georgia"),("sans","Sans"),("book","Book serif")].into_iter().map(|(key,label)|view!{
        <button type="button" class="reader-choice" aria-pressed=move||(p.current.get().font==key).to_string() on:click=move |_|p.style(|s|s.font=key.into())>{label}</button>
      }).collect_view()}</fieldset>
      {range(p,Range::Size)}
      <fieldset><legend>"Alignment"</legend><div class="reader-align">{[("left","Left"),("center","Center"),("right","Right"),("justify","Justify")].into_iter().map(|(key,label)|view!{
        <button type="button" class="reader-choice" aria-pressed=move||(p.current.get().align==key).to_string() on:click=move |_|p.style(|s|s.align=key.into())>{label}</button>
      }).collect_view()}</div></fieldset>
      {range(p,Range::Line)}{range(p,Range::Gap)}{range(p,Range::Width)}
      <fieldset><legend>"Reading mode"</legend>{[(false,"Scroll"),(true,"Pages")].into_iter().map(|(on,label)|view!{
        <button type="button" class="reader-choice" aria-pressed=move||(p.current.get().paginated==on).to_string() on:click=move |_|p.style(|s|s.paginated=on)>{label}</button>
      }).collect_view()}</fieldset>
      <label class="reader-highlight"><input type="checkbox" id="reader-highlight" prop:checked=move||p.current.get().highlight on:change=move|e|{let checked=event_target_checked(&e);p.style(|s|s.highlight=checked);}/>"Highlight names & terms"</label>
      <div class="reader-appearance-actions"><button id="reader-appearance-undo" type="button" disabled=move||!p.can_undo() on:click=move |_|undo() title="Ctrl+Z in Appearance">"Undo"</button>
        <button id="reader-appearance-reset" type="button" disabled=move||p.is_default() on:click=move |_|{feedback.set(String::new());p.reset();}>"Reset to default"</button></div>
    </section>}
}
