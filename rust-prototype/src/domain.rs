//! Local-only, hand-authored fixtures. Hashing prepared chapters never marks them read.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paragraph { pub id: &'static str, pub text: &'static str }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chapter { pub id: &'static str, pub title: &'static str, pub paragraphs: &'static [Paragraph] }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Book { pub id: &'static str, pub edition: &'static str, pub title: &'static str, pub author: &'static str, pub format: &'static str, pub cover: &'static str, pub chapters: &'static [Chapter], pub facts: &'static [Fact] }
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FactKind { Character, Place, Visit, Relationship, Kinship, Stat, Event }
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProfileRank { None, FirstMention, Identity }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fact { pub id: &'static str, pub kind: FactKind, pub profile: ProfileRank, pub subject: &'static str, pub object: &'static str, pub text: &'static str, pub chapter_id: &'static str, pub paragraph_id: &'static str, pub quote: &'static str }
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Anchor { pub chapter_id: String, pub paragraph_id: String }

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ReadingProgress {
    pub anchor: Option<Anchor>,
    // Keep membership per chapter; a high-water mark alone leaks skipped pages.
    seen: BTreeMap<String, BTreeSet<String>>,
    scope: Option<(String, String)>,
}
// Avoid considering a shorter name embedded in a different (longer) name as known.
// This is a conservative text check for authored fixtures, not general entity resolution.
fn names_text(text:&str, name:&str)->bool {
    !name.is_empty() && text.match_indices(name).any(|(at,found)| {
        let is_token=|ch:char| ch.is_alphanumeric() || ch=='_';
        !text[..at].chars().next_back().is_some_and(is_token)
            && !text[at+found.len()..].chars().next().is_some_and(is_token)
    })
}
impl Book {
    pub fn locate(&self, ch: &str, p: &str) -> Option<(usize, usize)> {
        let i = self.chapters.iter().position(|c| c.id == ch)?;
        let j = self.chapters[i].paragraphs.iter().position(|x| x.id == p)?;
        Some((i,j))
    }
    pub fn visible_facts<'a>(&'a self, r: &ReadingProgress) -> Vec<&'a Fact> {
        if !r.matches(self) { return vec![]; }
        let Some((last_ch, last_p)) = r.anchor.as_ref().and_then(|a| self.locate(&a.chapter_id,&a.paragraph_id)) else { return vec![] };
        // A skipped introduction must not be "helpfully" completed by a cache.
        // Canonical full character/place labels are safe only when that explicit
        // name appears in an acknowledged paragraph no later than this fact's source.
        let labels:BTreeSet<_>=self.facts.iter()
            .filter(|f|matches!(f.kind,FactKind::Character|FactKind::Place))
            .map(|f|f.subject).filter(|s|!s.is_empty()).collect();
        let mut first_mention:BTreeMap<&str,(usize,usize)>=BTreeMap::new();
        for (ch,c) in self.chapters.iter().enumerate().take(last_ch+1) {
            for (p,pa) in c.paragraphs.iter().enumerate() {
                if (ch,p)>(last_ch,last_p) || !r.is_read(c.id,pa.id) {continue}
                for &label in &labels {
                    if !first_mention.contains_key(label) && names_text(pa.text,label) {
                        first_mention.insert(label,(ch,p));
                    }
                }
            }
        }
        self.facts.iter().filter(|f| {
            let Some((ch,p)) = self.locate(f.chapter_id, f.paragraph_id) else { return false };
            if (ch,p) > (last_ch,last_p) || !r.is_read(f.chapter_id,f.paragraph_id)
                || f.quote.is_empty() || !self.chapters[ch].paragraphs[p].text.contains(f.quote) {return false}
            let known=|label:&str|first_mention.get(label).is_some_and(|&at|at<=(ch,p));
            let direct=match f.kind {
                FactKind::Character | FactKind::Stat => known(f.subject),
                FactKind::Place => known(f.subject) && (f.object.is_empty() || known(f.object)),
                FactKind::Visit | FactKind::Relationship | FactKind::Kinship => known(f.subject) && known(f.object),
                FactKind::Event => true,
            };
            direct && labels.iter().all(|&label| {
                !(names_text(f.subject,label)||names_text(f.object,label)||names_text(f.text,label))
                    || known(label)
            })
        }).collect()
    }
}


/// Select a useful, source-anchored identity only from the caller's already
/// spoiler-gated passage facts. An authored identity outranks an incidental
/// introduction; source order breaks ties. Never pass the ungated book.facts.
pub fn profile_fact<'a>(book:&Book, visible:&[&'a Fact], name:&str)->Option<&'a Fact> {
    visible.iter().copied().filter_map(|fact| {
        if !matches!(fact.kind,FactKind::Character|FactKind::Place)
            || fact.subject!=name || fact.profile==ProfileRank::None {return None}
        let at=book.locate(fact.chapter_id,fact.paragraph_id)?;
        Some(((fact.profile,at),fact))
    }).max_by_key(|(rank,_)|*rank).map(|(_,fact)|fact)
}

impl ReadingProgress {
    fn matches(&self, b:&Book) -> bool { self.scope.as_ref().is_some_and(|(id,e)| id == b.id && e == b.edition) }
    pub fn visit(&mut self,b:&Book,ch:&str,p:&str)->bool {
        if b.locate(ch,p).is_none() || (self.scope.is_some() && !self.matches(b)) { return false }
        self.scope.get_or_insert_with(||(b.id.into(), b.edition.into()));
        self.seen.entry(ch.into()).or_default().insert(p.into());
        self.anchor = Some(Anchor {chapter_id:ch.into(), paragraph_id:p.into()});
        true
    }
    pub fn finish_through(&mut self,b:&Book,ch:&str,p:&str)->bool {
        let Some((c_idx,p_idx)) = b.locate(ch,p) else {return false};
        if !self.visit(b,ch,p) { return false }
        for (i,c) in b.chapters[..=c_idx].iter().enumerate() {
            let upto = if i==c_idx { p_idx+1 } else { c.paragraphs.len() };
            self.seen.entry(c.id.into()).or_default().extend(c.paragraphs[..upto].iter().map(|x|x.id.to_owned()));
        }
        true
    }
    pub fn is_read(&self,ch:&str,p:&str)->bool { self.seen.get(ch).is_some_and(|set|set.contains(p)) }
    pub fn finished_chapters(&self,b:&Book)->usize {
        if !self.matches(b) {return 0}
        b.chapters.iter().filter(|c| !c.paragraphs.is_empty() && c.paragraphs.iter().all(|p|self.is_read(c.id,p.id))).count()
    }
    pub fn resume<'a>(&self,b:&'a Book)->Option<(&'a Chapter,&'a Paragraph)> {
        if !self.matches(b) {return None}
        let a=self.anchor.as_ref()?;
        let (i,j)=b.locate(&a.chapter_id,&a.paragraph_id)?;
        Some((&b.chapters[i], &b.chapters[i].paragraphs[j]))
    }
}
#[cfg(has_private_review)]
#[path="../private-review/fixture.rs"]
mod private_local;

pub fn demo_progress(book:&Book) -> ReadingProgress {
    let mut r=ReadingProgress::default();
    if book.id == "lantern-register" {r.finish_through(book,"ch1","p03");}
    // Separate private browser review: an explicitly identified excerpt fixture,
    // with demo progress, not an imported book or the owner's real read history.
    #[cfg(has_private_review)]
    if private_local::BOOKS.iter().any(|b|b.id==book.id && b.edition==book.edition) {
        r.finish_through(book,"ch1","p04");
    }
    r
}

pub const ANALYSIS_VERSION:&str = "hand-authored/2";
const CACHE_SCHEMA: &str = "reading-cache/1";
// Owner-scoped local storage only. These keys are not authorization tokens.
pub fn cache_key(edition:&str, chapter:&Chapter, analysis_version:&str)->String {
    fn field(d:&mut Sha256, v:&str) { d.update((v.len() as u64).to_be_bytes()); d.update(v.as_bytes()); }
    let mut d = Sha256::new();
    for s in [CACHE_SCHEMA, edition, analysis_version, chapter.id,chapter.title] {field(&mut d,s);}
    for p in chapter.paragraphs {
        field(&mut d,p.id);
        let normalized = p.text.replace("\r\n","\n").replace('\r',"\n");
        field(&mut d,&normalized);
    }
    format!("{:x}", d.finalize())
}
/// Persist separately from reading progress. The cache stores IDs of prepared fixture
/// facts only. Rendering still calls visible_facts; preparation is never a read event.
#[derive(Clone,Debug,Default,Serialize,Deserialize,PartialEq,Eq)]
pub struct LocalAnalysisCache { entries: BTreeMap<String, Vec<String>> }
impl LocalAnalysisCache {
    fn candidate_key(book:&Book, chapter:&Chapter) -> Option<String> {
        let owned = book.chapters.iter().find(|c|c.id==chapter.id && *c==chapter)?;
        // The length prefix prevents delimiter ambiguity for user-assigned IDs.
        let edition = format!("{}:{}{}",book.id.len(),book.id,book.edition);
        Some(cache_key(&edition,owned,ANALYSIS_VERSION))
    }
    pub fn cached_ids(&self, book:&Book, chapter:&Chapter)->Option<&[String]> {
        let key=Self::candidate_key(book,chapter)?;
        self.entries.get(&key).map(Vec::as_slice)
    }
    pub fn prepare(&mut self, book:&Book, chapter:&Chapter) -> bool {
        let Some(owned)=book.chapters.iter().find(|c|c.id==chapter.id && *c==chapter) else {return false};
        let Some(key)=Self::candidate_key(book,owned) else {return false};
        if self.entries.contains_key(&key) {return false}
        let ids=book.facts.iter().filter(|f|f.chapter_id==owned.id).map(|f|f.id.to_owned()).collect();
        self.entries.insert(key,ids); true
    }
    pub fn prepared(&self,book:&Book,chapter:&Chapter)->bool {
        self.cached_ids(book,chapter).is_some()
    }
    pub fn count_for(&self,book:&Book)->usize { book.chapters.iter().filter(|c|self.prepared(book,c)).count() }
}

/// Internal empty value for shared reader layout. Never an edition or a shelf entry.
pub const EMPTY_BOOK: Book=Book{id:"",edition:"",title:"",author:"",format:"",cover:"",chapters:&[],facts:&[]};

pub fn books() -> &'static [Book] {
    #[cfg(has_private_review)]
    { private_local::BOOKS }
    #[cfg(all(not(has_private_review),any(feature="review-fixtures",test)))]
    { BOOKS }
    #[cfg(not(any(feature="review-fixtures",test)))]
    { &[] }
}

#[cfg(any(test,all(feature="review-fixtures",not(has_private_review))))]
static BOOKS: &[Book] = &[
Book { id:"lantern-register", edition:"iggy-original/lantern-register/en-1", title:"The Lantern Register", author:"Ada Lorn", format:"EPUB", cover:"assets/books/lantern-register.svg", chapters:&[
Chapter { id:"ch1", title:"The Night Column", paragraphs:&[
Paragraph { id:"p01", text:"Nell Vey reached Bell Quay at dusk with a dry ledger inside her coat. The bell was an old saucepan, polished down to brass where the children knocked it with their knuckles. Nobody had rung it for a boat in three days." },
Paragraph { id:"p02", text:"Ivo Renn mended ferry lamps at the foot of the quay. He held a cracked globe to the last of the daylight, turned it once and set it on the pile marked good. “A scratch,” he said when he saw her looking. “Not a crack.”" },
Paragraph { id:"p03", text:"Nell hired Ivo to chart a safe crossing. His fee was a line in the register for every working lamp he found. It sounded cheaper than a coin until Nell saw how little space remained on the page." },
Paragraph { id:"p04", text:"Reed House stood upriver from Bell Quay, according to a pencilled note on the flyleaf. Someone had drawn the roof with three strokes and forgotten the door. Nell traced the route without touching the paper." },
Paragraph { id:"p05", text:"The night column had room for one more entry. Nell sharpened her pencil over the side so the shavings would not get between the pages. On the far bank a light moved, stopped, and moved again." },
] },
Chapter { id:"ch2", title:"The Paper Shade", paragraphs:&[
Paragraph { id:"p01", text:"Nell and Ivo landed at Reed House before sunrise. Nobody answered the knock. Through the paper shade Nell could see a kettle rocking on a hook above the stove, keeping time with the wake of their boat." },
Paragraph { id:"p02", text:"Mara Vey kept the lamp room at Reed House. Her apron was lined with pockets the size of matchboxes. She took out three keys and tried the lightest one first, as if a lock might feel the weight of her intentions." },
Paragraph { id:"p03", text:"Mara was Nell’s aunt. Nell knew her by the habit of cutting a slice from both ends of the loaf before serving anyone, a trick her father had copied badly for years. They ate the two end pieces leaning against the stove." },
Paragraph { id:"p04", text:"Mara gave Nell two brass lamp keys. One opened the lamp room, the other its outside shutter. Nell threaded them on opposite ends of a string so she could tell them apart in the dark." },
Paragraph { id:"p05", text:"Ivo set the cracked globe on the table. In the kitchen light the line turned blue. Mara wrapped it in the clean end of her apron and asked him to leave the receipt unsigned." },
] },
Chapter { id:"ch3", title:"A Name in Chalk", paragraphs:&[
Paragraph { id:"p01", text:"The Silt Steps lay below the weir. Nell had heard the name at least a dozen times before she saw it chalked on a plank above the steps. In the rain the last letter ran down over the grain like a loose thread." },
Paragraph { id:"p02", text:"Nell reached the Silt Steps alone. A rope hung low over the water; on its far end a child’s wool cap kept the knot from slipping through a ring. She worked the rope loose and the ferry came round like a slow page." },
Paragraph { id:"p03", text:"Under the ferry seat she found a lamp with a blue seam across its globe. The lamp was warm. Nell put her pencil away and cupped the glass in both hands, waiting until she could see whose letters were scratched into the brass." },
Paragraph { id:"p04", text:"The scratched letters spelled Ivo Renn. She copied them into the night column, then closed the ledger on a sheet of blotting paper. When she opened it again the name had left a second, fainter signature facing the first." },
] },
Chapter { id:"ch4", title:"First Light", paragraphs:&[
Paragraph { id:"p01", text:"Ivo waited for Nell at Bell Quay under a spare coat too small for him. His hands were stained with the blue paste the lamp menders used. Across the river, breakfast steam lifted from the low houses." },
Paragraph { id:"p02", text:"Nell returned the shutter key to Mara. Now she carried one brass lamp key. She unwound half the string from her wrist and tied it to the register, where the place of the missing key made a good bookmark." },
Paragraph { id:"p03", text:"The first ferry left when the saucepan rang. Nell entered only the time; the names were already on the facing page. For once she let the ink dry before she turned it." },
] },
], facts:&[
Fact { id:"nell", kind:FactKind::Character, profile:ProfileRank::Identity, subject:"Nell Vey", object:"", text:"Keeps the register and brings it to Bell Quay.", chapter_id:"ch1", paragraph_id:"p01", quote:"Nell Vey reached Bell Quay at dusk with a dry ledger inside her coat." },
Fact { id:"quay", kind:FactKind::Place, profile:ProfileRank::Identity, subject:"Bell Quay", object:"", text:"A ferry landing with an old saucepan for a bell.", chapter_id:"ch1", paragraph_id:"p01", quote:"The bell was an old saucepan" },
Fact { id:"quay-nell", kind:FactKind::Visit, profile:ProfileRank::None, subject:"Nell Vey", object:"Bell Quay", text:"Arrives at Bell Quay at dusk.", chapter_id:"ch1", paragraph_id:"p01", quote:"Nell Vey reached Bell Quay at dusk" },
Fact { id:"ivo", kind:FactKind::Character, profile:ProfileRank::Identity, subject:"Ivo Renn", object:"", text:"A ferry-lamp mender working by the water.", chapter_id:"ch1", paragraph_id:"p02", quote:"Ivo Renn mended ferry lamps at the foot of the quay." },
Fact { id:"contract", kind:FactKind::Relationship, profile:ProfileRank::None, subject:"Nell Vey", object:"Ivo Renn", text:"Nell hires Ivo to chart the crossing.", chapter_id:"ch1", paragraph_id:"p03", quote:"Nell hired Ivo to chart a safe crossing." },
Fact { id:"crossing", kind:FactKind::Event, profile:ProfileRank::None, subject:"The crossing", object:"", text:"Ivo agrees to work for a line in the register.", chapter_id:"ch1", paragraph_id:"p03", quote:"His fee was a line in the register for every working lamp he found." },
Fact { id:"reed", kind:FactKind::Place, profile:ProfileRank::Identity, subject:"Reed House", object:"Bell Quay", text:"Reed House stands upriver from Bell Quay.", chapter_id:"ch1", paragraph_id:"p04", quote:"Reed House stood upriver from Bell Quay" },
Fact { id:"reed-nell", kind:FactKind::Visit, profile:ProfileRank::None, subject:"Nell Vey", object:"Reed House", text:"Lands at Reed House with Ivo before sunrise.", chapter_id:"ch2", paragraph_id:"p01", quote:"Nell and Ivo landed at Reed House before sunrise." },
Fact { id:"reed-ivo", kind:FactKind::Visit, profile:ProfileRank::None, subject:"Ivo Renn", object:"Reed House", text:"Arrives at Reed House with Nell.", chapter_id:"ch2", paragraph_id:"p01", quote:"Nell and Ivo landed at Reed House before sunrise." },
Fact { id:"mara", kind:FactKind::Character, profile:ProfileRank::Identity, subject:"Mara Vey", object:"", text:"Keeper of the lamp room at Reed House.", chapter_id:"ch2", paragraph_id:"p02", quote:"Mara Vey kept the lamp room at Reed House." },
Fact { id:"aunt", kind:FactKind::Kinship, profile:ProfileRank::None, subject:"Mara Vey", object:"Nell Vey", text:"Mara is Nell’s aunt.", chapter_id:"ch2", paragraph_id:"p03", quote:"Mara was Nell’s aunt." },
Fact { id:"keys-two", kind:FactKind::Stat, profile:ProfileRank::None, subject:"Nell Vey", object:"Lamp keys", text:"Nell carries two brass lamp keys.", chapter_id:"ch2", paragraph_id:"p04", quote:"Mara gave Nell two brass lamp keys." },
Fact { id:"silt", kind:FactKind::Place, profile:ProfileRank::Identity, subject:"Silt Steps", object:"", text:"A landing below the weir.", chapter_id:"ch3", paragraph_id:"p01", quote:"The Silt Steps lay below the weir." },
Fact { id:"silt-nell", kind:FactKind::Visit, profile:ProfileRank::None, subject:"Nell Vey", object:"Silt Steps", text:"Reaches the Silt Steps alone.", chapter_id:"ch3", paragraph_id:"p02", quote:"Nell reached the Silt Steps alone." },
Fact { id:"lamp", kind:FactKind::Event, profile:ProfileRank::None, subject:"Blue-seamed lamp", object:"", text:"Nell finds a warm lamp under the ferry seat.", chapter_id:"ch3", paragraph_id:"p03", quote:"Under the ferry seat she found a lamp with a blue seam across its globe. The lamp was warm." },
Fact { id:"signature", kind:FactKind::Event, profile:ProfileRank::None, subject:"The signature", object:"", text:"The lamp bears Ivo’s name.", chapter_id:"ch3", paragraph_id:"p04", quote:"The scratched letters spelled Ivo Renn." },
Fact { id:"quay-ivo", kind:FactKind::Visit, profile:ProfileRank::None, subject:"Ivo Renn", object:"Bell Quay", text:"Waits for Nell at the quay.", chapter_id:"ch4", paragraph_id:"p01", quote:"Ivo waited for Nell at Bell Quay" },
Fact { id:"keys-one", kind:FactKind::Stat, profile:ProfileRank::None, subject:"Nell Vey", object:"Lamp keys", text:"Nell carries one brass lamp key.", chapter_id:"ch4", paragraph_id:"p02", quote:"Now she carried one brass lamp key." },
Fact { id:"ferry", kind:FactKind::Event, profile:ProfileRank::None, subject:"First ferry", object:"", text:"The first ferry leaves to the sound of the saucepan bell.", chapter_id:"ch4", paragraph_id:"p03", quote:"The first ferry left when the saucepan rang." },
] },
Book { id:"cartographer-rain", edition:"iggy-original/cartographer-rain/en-1", title:"A Cartographer of Rain", author:"S. Vale", format:"PDF", cover:"assets/books/cartographer-rain.svg", chapters:&[
Chapter { id:"ch1", title:"Dry Street", paragraphs:&[
Paragraph { id:"p01", text:"Tala Sen drew a blue line down Dry Street in the morning dust. Children came from their doorways to watch. Each time a bicycle crossed she put the line back with one pass of her chalk." },
Paragraph { id:"p02", text:"At the turn in the road a cool draft came out between the stones. Tala took off her shoes and listened through the soles of her feet. There was a stream under there, still following the shape of a street that nobody remembered." },
] },
Chapter { id:"ch2", title:"The Tin Roof", paragraphs:&[
Paragraph { id:"p01", text:"Tala reached Tin Court ahead of the storm. Each house had a different piece of metal over its door, and rain announced its arrival in a descending scale across the roofs." },
Paragraph { id:"p02", text:"She drew the river they had buried. In the morning a little boy gave her back the blue stump of her chalk. He had kept it dry in a folded scrap of the town plan." },
] },
], facts:&[
Fact { id:"tala", kind:FactKind::Character, profile:ProfileRank::FirstMention, subject:"Tala Sen", object:"", text:"Identity not established yet.", chapter_id:"ch1", paragraph_id:"p01", quote:"Tala Sen drew a blue line down Dry Street" },
Fact { id:"dry", kind:FactKind::Place, profile:ProfileRank::Identity, subject:"Dry Street", object:"", text:"A street where children gather to watch the map take shape.", chapter_id:"ch1", paragraph_id:"p01", quote:"Children came from their doorways to watch." },
Fact { id:"dry-visit", kind:FactKind::Visit, profile:ProfileRank::None, subject:"Tala Sen", object:"Dry Street", text:"Draws the first line in the dust.", chapter_id:"ch1", paragraph_id:"p01", quote:"Tala Sen drew a blue line down Dry Street" },
Fact { id:"tin", kind:FactKind::Place, profile:ProfileRank::Identity, subject:"Tin Court", object:"", text:"A court with metal roofs that sound different in the rain.", chapter_id:"ch2", paragraph_id:"p01", quote:"Each house had a different piece of metal over its door" },
Fact { id:"tin-visit", kind:FactKind::Visit, profile:ProfileRank::None, subject:"Tala Sen", object:"Tin Court", text:"Arrives before the storm.", chapter_id:"ch2", paragraph_id:"p01", quote:"Tala reached Tin Court ahead of the storm." },
] },
Book { id:"orchard-clock", edition:"iggy-original/orchard-clock/en-1", title:"The Orchard Clock", author:"Eren Moss", format:"TXT", cover:"assets/books/orchard-clock.svg", chapters:&[
Chapter { id:"ch1", title:"Windfalls", paragraphs:&[
Paragraph { id:"p01", text:"Oren Pike counted the windfalls in Wren Orchard before counting the trees. His mother had taught him that the ground gave an answer sooner than the branches. On this morning he counted an apple that ticked." },
Paragraph { id:"p02", text:"He set the ticking apple inside an empty flour tin. The tin made it louder. His neighbor heard it through the wall and began winding the clock she had forgotten to wind all winter." },
] },
Chapter { id:"ch2", title:"A Quiet Minute", paragraphs:&[
Paragraph { id:"p01", text:"The watchmaker arrived at Wren Orchard carrying only a teaspoon. She dug into the soil directly under the ticking branch. Packed in the roots was a tin box, and in that box somebody had kept eight small watches running." },
Paragraph { id:"p02", text:"Oren laid the watches along the kitchen sill. None of them gave the right time, but each was exactly a minute ahead of the next. They watched the hands travel down the row while the tea cooled." },
] },
], facts:&[
Fact { id:"oren", kind:FactKind::Character, profile:ProfileRank::FirstMention, subject:"Oren Pike", object:"", text:"Identity not established yet.", chapter_id:"ch1", paragraph_id:"p01", quote:"Oren Pike counted the windfalls in Wren Orchard before counting the trees." },
Fact { id:"wren", kind:FactKind::Place, profile:ProfileRank::Identity, subject:"Wren Orchard", object:"", text:"An orchard where one of the windfalls ticks.", chapter_id:"ch1", paragraph_id:"p01", quote:"On this morning he counted an apple that ticked." },
Fact { id:"wren-visit", kind:FactKind::Visit, profile:ProfileRank::None, subject:"Oren Pike", object:"Wren Orchard", text:"Starts the morning counting windfalls.", chapter_id:"ch1", paragraph_id:"p01", quote:"Oren Pike counted the windfalls in Wren Orchard" },
Fact { id:"watches", kind:FactKind::Event, profile:ProfileRank::None, subject:"Eight watches", object:"", text:"A tin box in the roots holds eight running watches.", chapter_id:"ch2", paragraph_id:"p01", quote:"in that box somebody had kept eight small watches running." },
] },
];

#[cfg(test)]
mod tests {
    use super::*;
    fn ids<'a>(book:&'a Book, progress:&ReadingProgress) -> Vec<&'a str> {
        book.visible_facts(progress).into_iter().map(|f|f.id).collect()
    }
    #[test]
    fn every_source_is_an_exact_nonempty_excerpt_of_its_paragraph() {
        let mut editions=BTreeSet::new();
        for b in BOOKS {
            assert!(editions.insert(b.edition));
            let mut anchors=BTreeSet::new(); let mut fact_ids=BTreeSet::new();
            for c in b.chapters { for p in c.paragraphs {assert!(anchors.insert((c.id,p.id)));}}
            for f in b.facts {
                assert!(fact_ids.insert(f.id));
                let (i,j)=b.locate(f.chapter_id,f.paragraph_id).expect("invalid evidence anchor");
                assert!(!f.quote.is_empty() && b.chapters[i].paragraphs[j].text.contains(f.quote),"bad quote: {}",f.id);
            }
        }
    }
    #[test]
    fn passage_cutoff_and_unread_gaps_apply_even_to_prepared_content() {
        let b=&BOOKS[0];let mut r=demo_progress(b);
        assert!(ids(b,&r).contains(&"contract")); assert!(!ids(b,&r).contains(&"reed"));
        let mut cache=LocalAnalysisCache::default();
        for c in b.chapters {assert!(cache.prepare(b,c));}
        assert_eq!(cache.count_for(b),b.chapters.len());
        assert_eq!(r.finished_chapters(b),0);
        assert!(r.visit(b,"ch4","p02"));
        assert!(!r.is_read("ch2","p03"));
        let facts=ids(b,&r);
        assert!(facts.contains(&"keys-one")); assert!(!facts.contains(&"aunt")); assert!(!facts.contains(&"keys-two"));
        assert_eq!(r.finished_chapters(b),0);
        assert!(r.visit(b,"ch1","p01"));
        assert!(!ids(b,&r).contains(&"contract")); assert!(!ids(b,&r).contains(&"keys-one"));
    }
    #[test]
    fn explicit_mark_through_stops_at_confirmed_paragraph() {
        let b=&BOOKS[0];let mut r=ReadingProgress::default();
        assert!(r.finish_through(b,"ch2","p03")); assert_eq!(r.finished_chapters(b),1);
        assert!(ids(b,&r).contains(&"aunt")); assert!(!ids(b,&r).contains(&"keys-two"));
        assert!(!r.is_read("ch2","p04"));
    }
    #[test]
    fn identity_outranks_first_mention_regardless_of_display_order() {
        let b=&BOOKS[0]; let r=demo_progress(b);
        let visible=b.visible_facts(&r);
        let role=profile_fact(b,&visible,"Ivo Renn").expect("lamp mender identity");
        assert_eq!(role.profile,ProfileRank::Identity);
        let later=Fact {profile:ProfileRank::FirstMention,chapter_id:"ch4",paragraph_id:"p01",..*role};
        let only_first=profile_fact(b,&[&later],"Ivo Renn").unwrap();
        assert_eq!(only_first.profile,ProfileRank::FirstMention);
        assert_eq!(profile_fact(b,&[&later,role],"Ivo Renn").unwrap().id,role.id);
        assert_eq!(profile_fact(b,&[role,&later],"Ivo Renn").unwrap().profile,ProfileRank::Identity);
        assert!(profile_fact(b,&visible,"Mara Vey").is_none());
    }
    #[test]
    fn skipped_introductions_do_not_reveal_full_canonical_names() {
        let b=&BOOKS[0];let mut r=ReadingProgress::default();
        assert!(r.visit(b,"ch1","p03"));
        assert!(!ids(b,&r).contains(&"contract"));
        assert!(r.visit(b,"ch1","p01"));
        assert!(r.visit(b,"ch1","p03"));
        assert!(!ids(b,&r).contains(&"contract")); // Ivo's surname is still unread.
        assert!(r.visit(b,"ch1","p02"));
        assert!(r.visit(b,"ch1","p03"));
        assert!(ids(b,&r).contains(&"contract"));
        assert!(r.visit(b,"ch2","p03"));
        assert!(!ids(b,&r).contains(&"aunt"));
        assert!(r.visit(b,"ch2","p02"));
        assert!(r.visit(b,"ch2","p03"));
        assert!(ids(b,&r).contains(&"aunt"));
        assert!(names_text("Ivo Renn’s ferry", "Ivo Renn"));
        assert!(!names_text("Ivo Renner", "Ivo Renn"));
    }
    #[test]
    fn cache_scope_changes_on_content_edition_and_analysis_version_but_not_crlf() {
        const STUB: Chapter=Chapter{id:"ch1",title:"First",paragraphs:&[Paragraph{id:"p01",text:"A\nB"}]};
        let key=cache_key("ed1",&STUB,"v1");
        assert_eq!(key,cache_key("ed1",&Chapter{paragraphs:&[Paragraph{id:"p01",text:"A\r\nB"}],..STUB},"v1"));
        assert_ne!(key,cache_key("ed1",&Chapter{paragraphs:&[Paragraph{id:"p01",text:"A B"}],..STUB},"v1"));
        assert_ne!(key,cache_key("ed2",&STUB,"v1"));
        assert_ne!(key,cache_key("ed1",&STUB,"v2"));
    }
    #[test]
    fn exact_resume_round_trips_separately_from_prepared_cache() {
        let b=&BOOKS[0]; let mut r=ReadingProgress::default(); let mut c=LocalAnalysisCache::default();
        assert!(r.visit(b,"ch2","p02")); assert!(!r.visit(b,"missing","p01"));
        let r2:ReadingProgress=serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        let (ch,p)=r2.resume(b).unwrap(); assert_eq!((ch.id,p.id),("ch2","p02"));
        assert!(r2.resume(&BOOKS[1]).is_none());assert!(BOOKS[1].visible_facts(&r2).is_empty());
        assert!(!r.visit(&BOOKS[1],"ch1","p01"));
        assert!(c.prepare(b,&b.chapters[0]));assert!(!c.prepare(b,&b.chapters[0]));
        assert!(c.cached_ids(b,&b.chapters[0]).unwrap().iter().any(|id|id=="contract"));
        let other=Book{id:"not-the-same-book",..*b};
        assert!(c.cached_ids(&other,&b.chapters[0]).is_none());
        assert!(c.cached_ids(b,&BOOKS[1].chapters[0]).is_none());
        let portable=serde_json::to_string(&c).unwrap();
        assert!(!portable.contains("Nell")); assert!(!portable.contains("anchor"));
        let c2:LocalAnalysisCache=serde_json::from_str(&portable).unwrap();assert_eq!(c,c2);
        assert_eq!(r2.finished_chapters(b),0);
    }
}
