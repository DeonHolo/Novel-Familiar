import fs from 'node:fs/promises';
import {createHash} from 'node:crypto';
import path from 'node:path';
const hex=/^[0-9a-f]{64}$/;
const h=v=>createHash('sha256').update(v).digest('hex');
export const chapterCacheDir=(base,id,ch)=>path.join(base,id,h(ch));
let version;
export async function readerAnalysisVersion(root){
 // Exact analyzed JS/native bytes change when grammar/prompt/acceptance changes.
 // A fresh process is required after a server-side software update.
 if(!version)version=(async()=>{
  const native=path.join(root,'.tools','reader-evidence-target','release',process.platform==='win32'?'reader-evidence.exe':'reader-evidence');
  const [exe,logic,provider]=await Promise.all([native,path.join(root,'local-engine','analysis.mjs'),path.join(root,'local-engine','provider.mjs')].map(x=>fs.readFile(x)));
  return 'reader-evidence-v1:'+h(Buffer.concat([exe,logic,provider]));
 })().catch(()=>{version=undefined;return ''});
 const [host,validator]=await Promise.all([version,import('./analysis.mjs').then(m=>m.analysisVersion()).catch(()=>'')]);
 return host&&validator?host+':'+validator:'';
}
export async function readScopedNotes({book,cache,id,request,model,fingerprint,version}){
 const invalid=()=>{throw Object.assign(new Error('Choose passages that belong to this book.'),{status:400,code:'invalid_scope'})};
 if(!request||!Array.isArray(request.chapters)||request.chapters.length>200)invalid();
 const scopes=new Map();let n=0;
 for(const s of request.chapters){
  if(!s||typeof s.chapter_id!=='string'||!Array.isArray(s.paragraph_ids)||s.paragraph_ids.length>8192||scopes.has(s.chapter_id))invalid();
  n+=s.paragraph_ids.length;if(n>8192)invalid();
  const chapter=book.chapters.find(c=>c.id===s.chapter_id);if(!chapter)invalid();
  const chosen=new Set(s.paragraph_ids);if(chosen.size!==s.paragraph_ids.length||Array.from(chosen).some(p=>typeof p!=='string'||p.length>1024))invalid();
  const passages=new Map(chapter.paragraphs.filter(p=>chosen.has(p.id)).map(p=>[p.id,p.text]));
  if(passages.size!==chosen.size)invalid();scopes.set(chapter.id,passages);
 }
 if(!version||!fingerprint)return {facts:[],coverage:[],model,fingerprint,version,cached:true};
 const result=new Map(),coverage=[];
 for(const [ch,allowed] of scopes){
  if(!allowed.size)continue;const dir=chapterCacheDir(cache,id,ch);
  let files;try{files=await fs.readdir(dir,{withFileTypes:true})}catch(e){if(e.code==='ENOENT')continue;throw e}
  for(const file of files){
   if(!file.isFile()||file.isSymbolicLink()||!file.name.endsWith('.json')||!hex.test(file.name.slice(0,-5)))continue;
   const full=path.join(dir,file.name),st=await fs.lstat(full);
   if(st.isSymbolicLink()||!st.isFile()||st.size>4*1024*1024)continue;
   let rec;try{rec=JSON.parse(await fs.readFile(full,'utf8'))}catch{continue}
   if(rec.version!==version||rec.edition!==book.edition||rec.chapter_id!==ch||rec.payload?.fingerprint!==fingerprint||!Array.isArray(rec.ids)||!rec.ids.length||!rec.ids.every(p=>allowed.has(p)))continue;
   const rows=rec.payload?.facts,validRows=Array.isArray(rows)&&rows.every(f=>f?.chapter_id===ch&&rec.ids.includes(f.paragraph_id)&&typeof f.quote==='string'&&f.quote.trim()&&allowed.get(f.paragraph_id)?.includes(f.quote)&&typeof f.id==='string');
   if(validRows&&['complete','empty','partial','inconclusive'].includes(rec.coverage)&&(rec.coverage==='complete'?rows.length>0:(rec.coverage==='empty'||rec.coverage==='inconclusive')?rows.length===0:true))coverage.push({chapter_id:ch,paragraph_ids:rec.ids,status:rec.coverage});
   for(const f of Array.isArray(rows)?rows:[]){
    if(f?.chapter_id!==ch||!rec.ids.includes(f.paragraph_id)||typeof f.quote!=='string'||!f.quote.trim()||!allowed.get(f.paragraph_id)?.includes(f.quote)||typeof f.id!=='string')continue;
    result.set(ch+'\u0000'+f.paragraph_id+'\u0000'+f.id,{...f,required_paragraph_ids:rec.ids});
   }
  }
 }
 return {facts:[...result.values()],coverage,model,fingerprint,version,cached:true};
}
