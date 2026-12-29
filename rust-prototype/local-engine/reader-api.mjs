/**
 * Private desktop adapter. Documents never leave this PC. The Rust importer and
 * local model use a bounded stdin/stdout or fixed loopback adapter. This module
 * does not serve directories, accept client file paths, or enable CORS.
 */
import fs from 'node:fs';
import {mkdir,readFile,writeFile,mkdtemp,rename,readdir,rm,lstat} from 'node:fs/promises';
import path from 'node:path';
import {chapterCacheDir,readScopedNotes,readerAnalysisVersion} from './note-cache.mjs';
import {createHash,randomUUID} from 'node:crypto';
import {spawn} from 'node:child_process';
const MiB=1024*1024, MAX_SOURCE=40*MiB,MAX_JSON=64*MiB,MAX_DOCS=512;
const idPattern=/^[0-9a-f]{64}$/;
const H=(status,code,message)=>Object.assign(new Error(message),{status,code});
const fail=(s,c,m)=>{throw H(s,c,m)};
const known=async p=>{try{return await lstat(p)}catch(e){if(e.code==='ENOENT')return null;throw e}};
const proper=async p=>{const f=await known(p);if(!f||f.isSymbolicLink()||!f.isFile())fail(404,'not_found','Not found.');return f};
const sec={'X-Content-Type-Options':'nosniff','Cache-Control':'no-store','Cross-Origin-Resource-Policy':'same-origin','Referrer-Policy':'no-referrer'};
const digest=b=>createHash('sha256').update(b).digest('hex');
const json=(res,status,obj,head=false)=>{if(res.destroyed||res.writableEnded)return;const data=Buffer.from(JSON.stringify(obj));res.writeHead(status,{...sec,'Content-Type':'application/json; charset=utf-8','Content-Length':data.length});res.end(head?undefined:data)};
const readJson=async p=>{const f=await proper(p);if(f.size>MAX_JSON)fail(422,'bad_data','Could not read the saved import.');return JSON.parse(await readFile(p,'utf8'))};
const readBody=async(req,max)=>{const len=req.headers['content-length'];if(len&&(!/^\d+$/.test(len)||Number(len)>max))fail(413,'too_large','This file or request is too large.');let size=0;const buf=[];for await(const part of req){size+=part.length;if(size>max)fail(413,'too_large','This file or request is too large.');buf.push(part)}return Buffer.concat(buf,size)};
const clips=(str,len=600)=>typeof str==='string'?str.slice(0,len):'';
function importProcess(binary,format,staged,displayName,root){
 return new Promise((resolve,reject)=>{
    const p=spawn(binary,[format,staged,...(displayName?[displayName]:[])],{cwd:root,shell:false,windowsHide:true,stdio:['ignore','pipe','pipe']});
    let timer,settled=false,n=0,stderrBytes=0,chunks=[];let diagnostic='';
    const done=(err,value)=>{if(settled)return;settled=true;clearTimeout(timer);err?reject(err):resolve(value)};
    const stop=(err)=>{p.kill();done(err)};
    timer=setTimeout(()=>stop(H(422,'import_timeout','Import took too long. Try a smaller file.')),120000);
    p.stdout.on('data',b=>{n+=b.length;if(n>MAX_JSON){stop(H(413,'too_large','The extracted document is too large.'));return}chunks.push(b)});
    p.stderr.on('data',b=>{stderrBytes+=b.length;if(stderrBytes<4096)diagnostic+=b.toString('utf8')});
    p.once('error',()=>done(H(503,'importer_unavailable','The local importer is not ready.')));
    p.once('close',code=>{if(settled)return;
      if(code!==0){const scan=/no.*text|scanned/i.test(diagnostic),protectedDoc=/encrypted|password|DRM/i.test(diagnostic);
        done(H(422,protectedDoc?'protected_file':'cannot_import',protectedDoc?'This file is protected and cannot be imported.':scan?'This file has no readable text. OCR is not available.':'Could not import this file. Verify that it is a supported EPUB or PDF.'));return}
      try{done(null,JSON.parse(Buffer.concat(chunks,n).toString('utf8')))}catch{done(H(422,'invalid_import','The local importer returned an unreadable result.'))}
    });
 });
}
function validateDoc(doc,id,format){
 if(!doc||doc.schema!==1||doc.edition!==id||doc.format!==format.toUpperCase()||!Array.isArray(doc.chapters)||!doc.chapters.length||doc.chapters.length>20000)fail(422,'invalid_import','The input did not produce a supported book.');
 let paragraphs=0;const chapters=new Set();
 for(const ch of doc.chapters){
  if(typeof ch.id!=='string'||!ch.id||ch.id.length>1024||chapters.has(ch.id)||typeof ch.title!=='string'||!Array.isArray(ch.paragraphs))fail(422,'invalid_import','The imported chapters are incomplete.');
  chapters.add(ch.id);paragraphs+=ch.paragraphs.length;const ids=new Set();
  for(const p of ch.paragraphs){if(typeof p.id!=='string'||!p.id||p.id.length>1024||ids.has(p.id)||typeof p.text!=='string')fail(422,'invalid_import','Invalid passage information.');ids.add(p.id)}
 }
 if(paragraphs>600000)fail(413,'too_large','The document contains too many passages for this version.');
}
function decodeCover(data){
 if(!data||typeof data!=='string'||data.length>16*MiB)return null;
 const match=/^data:image\/(jpeg|png);base64,([A-Za-z0-9+/=]+)$/i.exec(data);if(!match)return null;
 const buf=Buffer.from(match[2],'base64'),m=match[1].toLowerCase();
 if(m==='png'&&buf.subarray(0,8).toString('hex')==='89504e470d0a1a0a')return {buf,type:'image/png'};
 if(m==='jpeg'&&buf.subarray(0,3).toString('hex')==='ffd8ff')return {buf,type:'image/jpeg'};
 return null;
}
function streamLocal(req,res,p,info,type){
 let start=0,end=info.size-1,status=200;const headers={...sec,'Accept-Ranges':'bytes','Content-Type':type,'Content-Security-Policy':"default-src 'none'; frame-ancestors 'self'; sandbox"};
 if(req.headers.range){
  const r=/^bytes=(\d*)-(\d*)$/.exec(req.headers.range);if(!r||(!r[1]&&!r[2])){res.writeHead(416,{...sec,'Content-Range':'bytes */'+info.size}).end();return}
  if(!r[1]){const n=Number(r[2]);start=Math.max(0,info.size-n)}else{start=Number(r[1]);if(r[2])end=Math.min(end,Number(r[2]))}
  if(!Number.isSafeInteger(start)||!Number.isSafeInteger(end)||start<0||start>end||start>=info.size){res.writeHead(416,{...sec,'Content-Range':'bytes */'+info.size}).end();return}
  status=206;headers['Content-Range']='bytes '+start+'-'+end+'/'+info.size;
 }
 res.writeHead(status,{...headers,'Content-Length':end-start+1});if(req.method==='HEAD'){res.end();return}
 const file=fs.createReadStream(p,{start,end});file.on('error',()=>res.destroy());res.on('close',()=>file.destroy());file.pipe(res);
}
// The single local inference service can be shared by several tabs. Only the
// current lease may release it; a delayed unload must never kill a newer job.
const validLease=v=>typeof v==='string'&&/^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/i.test(v);
export class ReaderModelLease {
  owner='';controller=null;releasing=false;
  begin(token,controller){if(this.releasing)fail(409,'analysis_busy','AI notes are stopping. Try again.');this.owner=token||'';this.controller=controller;}
  finish(job){if(this.controller===job)this.controller=null;}
  async release(token,stop){if(!validLease(token)||!this.owner||this.owner!==token||this.releasing)return false;
    this.owner='';this.releasing=true;const job=this.controller;this.controller=null;job?.abort();
    try{await stop();return true;}finally{this.releasing=false;}
  }
}
export function makeReaderApi({root,port,dataRoot=path.join(root,'local-data','reader-v1'),disableGeneration=false}){
 const library=path.resolve(dataRoot,'books'),stage=path.resolve(dataRoot,'stage'),cache=path.resolve(dataRoot,'analysis');
 const binary=path.join(root,'target','release',process.platform==='win32'?'reader-import.exe':'reader-import');
 let importing=false,activeAnalysis=false,latestVersion='';const lease=new ReaderModelLease();
 const engineVersion=async()=>{latestVersion=await readerAnalysisVersion(root);return latestVersion;};
 // Books are immutable per content SHA. Keep at most two parsed books and a
 // 64 MiB encoded-size budget, rather than re-reading a long novel for every
 // small analysis batch. This cache never changes a user's reading scope.
 const loadedDocs=new Map(); let loadedBytes=0;
 async function loadBook(dir,id){
  if(loadedDocs.has(id)){const hit=loadedDocs.get(id);loadedDocs.delete(id);loadedDocs.set(id,hit);return hit.data}
  const file=path.join(dir,'book.json'),s=await proper(file),data=await readJson(file);
  if(s.size<=64*MiB){while(loadedDocs.size&&(loadedDocs.size>=2||loadedBytes+s.size>64*MiB)){const old=loadedDocs.keys().next().value;loadedBytes-=loadedDocs.get(old).bytes;loadedDocs.delete(old)}loadedDocs.set(id,{data,bytes:s.size});loadedBytes+=s.size}
  return data;
 }
 const safeDoc=async id=>{if(!idPattern.test(id))fail(404,'not_found','Book not found.');const dir=path.join(library,id),s=await known(dir);if(!s||!s.isDirectory()||s.isSymbolicLink())fail(404,'not_found','Book not found.');return dir};
 async function list(){
  if(!await known(library))return [];
  const ents=await readdir(library,{withFileTypes:true});
  const books=[];for(const e of ents){if(e.isDirectory()&&!e.isSymbolicLink()&&idPattern.test(e.name))books.push(await readJson(path.join(library,e.name,'meta.json')))}
  return books.sort((a,b)=>(b.imported_at||'').localeCompare(a.imported_at||''));
 }
 async function storeImport(file,format,name){
  const id=digest(file);await mkdir(library,{recursive:true});await mkdir(stage,{recursive:true});
  const dir=path.join(library,id),exists=await known(dir);
  if(exists){if(!exists.isDirectory()||exists.isSymbolicLink())fail(409,'bad_data','The saved book folder is unavailable.');const book=await readJson(path.join(dir,'meta.json'));if(book.format!==format.toUpperCase())fail(422,'format_mismatch','The selected format does not match this file.');return {book,duplicate:true}}
  if((await readdir(library,{withFileTypes:true})).filter(e=>e.isDirectory()&&idPattern.test(e.name)).length>=MAX_DOCS)fail(409,'shelf_full','The local library is full.');
  if(!await known(binary))fail(503,'importer_unavailable','The local importer is not installed.');
  const temp=await mkdtemp(path.join(stage,'import-')),source=path.join(temp,'source.'+format);
  try{await writeFile(source,file,{flag:'wx'});const doc=await importProcess(binary,format,source,name,root);validateDoc(doc,id,format);
    const cover=decodeCover(doc.cover);let coverType='';
    if(cover){await writeFile(path.join(temp,'cover.bin'),cover.buf);coverType=cover.type}
    const meta={id,edition:id,title:clips(doc.title)||'Untitled book',author:clips(doc.author)||'',format:doc.format,cover:coverType?'/api/books/'+id+'/cover':'',chapter_count:doc.chapters.length,source_url:format==='pdf'?'/api/books/'+id+'/source':null,imported_at:new Date().toISOString()};
    const start=typeof doc.start_chapter_id==='string'&&doc.chapters.some(c=>c.id===doc.start_chapter_id)?doc.start_chapter_id:null;
    const book={...meta,start_chapter_id:start,warnings:(Array.isArray(doc.warnings)?doc.warnings:[]).slice(0,20).map(x=>clips(x,400)),chapters:doc.chapters.map(c=>({id:c.id,title:clips(c.title,1000),role:clips(c.role,50)||'unknown',paragraphs:c.paragraphs.map(p=>({id:p.id,text:p.text}))}))};
    await writeFile(path.join(temp,'book.json'),JSON.stringify(book));await writeFile(path.join(temp,'meta.json'),JSON.stringify(meta));if(coverType)await writeFile(path.join(temp,'cover.type'),coverType);
    if(format==='epub')await rm(source);await rename(temp,dir);return {book:meta,duplicate:false}
  }finally{if(path.dirname(temp)===stage&&path.basename(temp).startsWith('import-'))await rm(temp,{recursive:true,force:true})}
 }
 async function statusModel(){try{
  const {localModelStatus,MODEL,FINGERPRINT}=await import('./provider.mjs');
  const configured={model:clips(MODEL,180),fingerprint:clips(FINGERPRINT,1024)};
  if(disableGeneration)return {...configured,available:false,reason:'AI notes are paused.'};
  if(process.env.READER_REVIEW_GATE==='1'||!process.env.READER_TEST_STORE){
    // The first actual blocker is quality clearance, not the user's free RAM.
    // With no matching receipt reading-only status requires no CUDA/GPU utility,
    // weights, hashes or native validator child, regardless of candidate size.
    let verified=false;try{const receipt=await readJson(path.join(root,'.tools','model-review-receipt.json'));
      if(receipt?.validated===true&&receipt.fingerprint===FINGERPRINT){const version=await engineVersion();verified=!!version&&receipt.analysis_version===version;}
    }catch{}
    if(!verified){let reason='You can read now. AI notes are still being tested.';
      try{const stop=await readJson(path.join(root,'.tools','model-review-stop.json'));if(stop.fingerprint===FINGERPRINT&&stop.code==='system_memory')reason='AI notes are off. This model needed more free memory.'}catch{}
      return {...configured,available:false,reason};
    }
  }
  const s=await localModelStatus();
  return {available:s?.available===true,model:clips(s?.model,180),fingerprint:clips(s?.fingerprint,1024),...(s?.available?{}:{reason:({runtime_missing:'The AI model is not installed.',model_missing_or_incomplete:'The AI model is not ready yet.',insufficient_free_memory:'Reading is ready. Close other apps to free memory for AI notes.',insufficient_gpu_memory:'Reading is ready. Close GPU-heavy apps to free memory for AI notes.'})[s?.reason]||'No local model is ready.'})}
 }catch{return {available:false,model:'',reason:'No local model is ready.'}}}
 async function route(req,res){
  const host=req.headers.host,origin='http://'+host,url=new URL(req.url,origin),p=url.pathname;
  if(!['127.0.0.1:'+port,'localhost:'+port].includes(host))return fail(403,'wrong_host','Not available from this address.');
  if(req.headers.origin&&req.headers.origin!==origin||req.headers['sec-fetch-site']==='cross-site')return fail(403,'cross_origin','Use the local reader to access this library.');
  if(req.method==='POST'&&req.headers.origin!==origin)return fail(403,'cross_origin','Use the local reader for that action.');
  if(req.method==='POST'&&p==='/api/import'){
   if(req.headers['content-type']?.split(';')[0]!=='application/octet-stream')return fail(415,'file_type','Send the selected local file.');
   const format=url.searchParams.get('format');if(!['epub','pdf'].includes(format))return fail(415,'format','Choose an EPUB or PDF.');
   if(importing)return fail(409,'busy','Another book is being imported.');importing=true;
   try{const file=await readBody(req,MAX_SOURCE);if(!file.length)fail(422,'empty_file','The file is empty.');
     const raw=url.searchParams.get('name')||'',name=path.win32.basename(raw).replace(/[\p{C}]/gu,'').slice(0,220);
     const r=await storeImport(file,format,name);return json(res,r.duplicate?200:201,r)
   }finally{importing=false}
  }
  if(req.method==='POST'&&p==='/api/model/release'){
    if(req.headers['content-type']?.split(';')[0]!=='application/json')fail(415,'file_type','Expected JSON.');
    let obj;try{obj=JSON.parse((await readBody(req,256)).toString('utf8'))}catch(e){if(e.status)throw e;fail(400,'invalid_request','Invalid reader session.')}
    if(!validLease(obj?.token))fail(400,'invalid_request','Invalid reader session.');
    try{const released=await lease.release(obj.token,async()=>{const {stopLocalModel}=await import('./provider.mjs');await stopLocalModel();});return json(res,200,{released});}
    catch{fail(503,'model_stopping','AI notes are stopping.');}
  }
  const get=req.method==='GET'||req.method==='HEAD';
  if(get&&p==='/api/health')return json(res,200,{service:'iggy-reader-local',schema:1,...(/^[a-z0-9-]{16,128}$/i.test(process.env.READER_INSTANCE_ID||'')?{instance_id:process.env.READER_INSTANCE_ID}:{}),worktree_id:digest(fs.realpathSync(root).split(path.sep).join('/').toLowerCase())},req.method==='HEAD');
  if(get&&p==='/api/books')return json(res,200,{books:await list()},req.method==='HEAD');
  if(get&&p==='/api/model')return json(res,200,{...await statusModel(),version:latestVersion},req.method==='HEAD');
  const match=/^\/api\/books\/([0-9a-f]{64})(?:\/(cover|source|analyze|notes))?$/.exec(p);
  if(!match) return fail(404,'not_found','Not found.');
  const [,id,action]=match,dir=await safeDoc(id),meta=await readJson(path.join(dir,'meta.json'));
  if(get&&!action)return json(res,200,{book:await loadBook(dir,id)},req.method==='HEAD');
  if(get&&action==='cover'&&meta.cover){const file=path.join(dir,'cover.bin'),type=await readFile(path.join(dir,'cover.type'),'utf8');if(!['image/png','image/jpeg'].includes(type))fail(404,'not_found','Cover not found.');return streamLocal(req,res,file,await proper(file),type)}
  if(get&&action==='source'&&meta.format==='PDF'){const file=path.join(dir,'source.pdf');return streamLocal(req,res,file,await proper(file),'application/pdf')}
  if(req.method==='POST'&&action==='notes'){
    if(req.headers['content-type']?.split(';')[0]!=='application/json')fail(415,'file_type','Expected JSON.');
    let request;try{request=JSON.parse((await readBody(req,512*1024)).toString('utf8'))}catch(e){if(e.status)throw e;fail(400,'invalid_request','Invalid note selection.')}
    const book=await loadBook(dir,id),base={book,cache,id,request};
    // A normal reader with no generated data never invokes the native evidence
    // binary, model resource probe or GPU status tool to ask for existing notes.
    if(!await known(path.join(cache,id)))return json(res,200,await readScopedNotes({...base,model:'',fingerprint:'',version:''}));
    const {MODEL,FINGERPRINT}=await import('./provider.mjs');const version=await engineVersion();
    return json(res,200,await readScopedNotes({...base,model:MODEL,fingerprint:FINGERPRINT,version}));
  }
  if(req.method==='POST'&&action==='analyze'){
    if(req.headers['content-type']?.split(';')[0]!=='application/json')return fail(415,'file_type','Expected JSON.');
    let q;try{q=JSON.parse((await readBody(req,32768)).toString('utf8'))}catch(e){if(e.status)throw e;fail(400,'invalid_request','Invalid analysis request.')}
    if(!q||(q.retry!==undefined&&typeof q.retry!=='boolean')||typeof q.chapter_id!=='string'||!Array.isArray(q.paragraph_ids)||!q.paragraph_ids.length||q.paragraph_ids.length>32||q.paragraph_ids.some(s=>typeof s!=='string'||s.length>1024)||new Set(q.paragraph_ids).size!==q.paragraph_ids.length)fail(400,'invalid_scope','Choose one to 32 read passages.');
    const book=await loadBook(dir,id),chapter=book.chapters.find(c=>c.id===q.chapter_id);if(!chapter)fail(400,'invalid_scope','Unknown chapter.');
    const wanted=new Set(q.paragraph_ids),passages=chapter.paragraphs.filter(p=>wanted.has(p.id));if(passages.length!==wanted.size)fail(400,'invalid_scope','Unknown passage in this chapter.');
    if(passages.reduce((n,p)=>n+p.text.length,0)>48000)fail(413,'scope_too_large','Choose fewer passages.');
    const ms=await statusModel();
    const args={book:{id,edition:meta.edition,title:meta.title,author:meta.author,format:meta.format},chapter:{id:chapter.id,title:chapter.title},passages,model:ms.fingerprint,modelName:ms.model};
    if(!ms.fingerprint)fail(503,'model_unavailable',ms.reason||'The local model version could not be verified.');
    const {analysisCacheKey,analyzeChapter}=await import('./analysis.mjs');const key=await analysisCacheKey(args);if(!idPattern.test(key))fail(500,'configuration','Analysis cache is unavailable.');
    const version=await engineVersion(),cdir=chapterCacheDir(cache,id,chapter.id),file=path.join(cdir,key+'.json');const prev=await known(file);if(prev){const saved=await readJson(file);const ids=passages.map(x=>x.id),source=new Map(passages.map(x=>[x.id,x.text]));
      const sameScope=Array.isArray(saved.ids)&&saved.ids.length===ids.length&&saved.ids.every((s,i)=>s===ids[i]);
      const rows=saved.payload?.facts,status=saved.coverage||'partial';
      const validRows=Array.isArray(rows)&&rows.every(f=>f?.chapter_id===chapter.id&&source.has(f.paragraph_id)&&typeof f.id==='string'&&typeof f.quote==='string'&&f.quote.trim()&&source.get(f.paragraph_id).includes(f.quote));
      const validCoverage=(status==='complete'&&rows?.length>0)||(['empty','inconclusive'].includes(status)&&rows?.length===0)||status==='partial';
      if(version&&saved.version===version&&saved.payload?.fingerprint===ms.fingerprint&&saved.edition===book.edition&&saved.chapter_id===chapter.id&&sameScope&&validRows&&validCoverage){
      if(status==='inconclusive'&&q.retry!==true)return json(res,422,{code:'inconclusive_note',error:'No reliable reminder could be verified here.',fingerprint:ms.fingerprint,model:ms.model,version});
      if(!(q.retry===true&&['partial','inconclusive'].includes(status)))return json(res,200,{...saved.payload,version,coverage_status:status,cached:true});
    }}
    const record=async(payload,coverage)=>{
      if(!version)return;
      await mkdir(cdir,{recursive:true});const tmp=path.join(cdir,key+'-'+randomUUID()+'.tmp');
      try{await writeFile(tmp,JSON.stringify({version,edition:book.edition,chapter_id:chapter.id,ids:passages.map(p=>p.id),coverage,payload}),{flag:'wx'});await rename(tmp,file)}finally{await rm(tmp,{force:true})}
    };
    if(!ms.available)fail(503,'model_unavailable',ms.reason||'No local model is ready.');
    if(activeAnalysis||lease.releasing)fail(409,'analysis_busy','Another analysis is already running.');
    const owner=req.headers['x-reader-lease'];if(owner!==undefined&&!validLease(owner))fail(400,'invalid_request','Invalid reader session.');
    if(req.aborted||res.destroyed)fail(408,'cancelled','AI notes paused.');
    activeAnalysis=true;const controller=new AbortController(),stop=()=>{if(!res.writableEnded)controller.abort()};lease.begin(owner,controller);res.once('close',stop);
    const timeout=setTimeout(()=>controller.abort(),6*60*1000);
    try{const result=await analyzeChapter({...args,checkpointDir:path.join(dataRoot,'evidence-selections'),signal:controller.signal});if(controller.signal.aborted)fail(408,'cancelled','Local analysis was stopped.');
     if(!Array.isArray(result?.facts)||result.facts.some(f=>!f||f.chapter_id!==chapter.id||!passages.some(p=>p.id===f.paragraph_id&&typeof f.quote==='string'&&f.quote.trim()&&p.text.includes(f.quote))))fail(422,'analysis_invalid','Could not verify the generated facts against the selected text.');
     const payload={facts:result.facts.map(f=>({...f,required_paragraph_ids:passages.map(p=>p.id)})),model:ms.model,fingerprint:ms.fingerprint,cached:result.generated_chunks===0&&result.cached_chunks>0,provenance:clips(result.provenance,120),generated_chunks:result.generated_chunks||0,cached_chunks:result.cached_chunks||0};
     for(const k of ['rejected','summarized','summary_rejected','summary_unavailable'])if(Number.isSafeInteger(result?.[k]))payload[k]=result[k];
     payload.version=version;payload.coverage_status=payload.summary_unavailable>0?'partial':(payload.facts.length?'complete':'empty');
     if(payload.coverage_status==='partial')payload.cached=false;
     if(payload.coverage_status==='empty')payload.no_evidence=true;
     await record(payload,payload.coverage_status);
     return json(res,200,payload)
    }catch(e){if(controller.signal.aborted)fail(408,'cancelled','Local analysis was stopped.');if(e.status)throw e; if(e.code==='no_grounded_model_selections'){await record({facts:[],no_evidence:true,coverage_status:'inconclusive',fingerprint:ms.fingerprint,model:ms.model},'inconclusive');return json(res,422,{code:'inconclusive_note',error:'No reliable reminder could be verified here.',fingerprint:ms.fingerprint,model:ms.model,version});} if(e.code==='insufficient_free_memory'||e.code==='insufficient_gpu_memory')fail(503,'model_busy','Reading is ready. Close other apps to free memory for AI notes, then try again.'); fail(502,'analysis_failed','Local analysis did not finish. No previous result was replaced.')}
    finally{clearTimeout(timeout);res.removeListener('close',stop);lease.finish(controller);activeAnalysis=false}
  }
  fail(404,'not_found','Not found.');
 }
 return async(req,res)=>{try{await route(req,res)}catch(e){json(res,Number.isInteger(e.status)?e.status:500,{code:e.code&&e.status?e.code:'internal_error',error:e.status?e.message:'The local reader could not complete the request.'})}};
}
