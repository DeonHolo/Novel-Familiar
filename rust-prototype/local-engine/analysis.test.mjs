import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,mkdir,readdir,readFile,writeFile} from 'node:fs/promises';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {analysisCacheKey,makeChapterAnalyzer} from './analysis.mjs';

const here=path.dirname(fileURLToPath(import.meta.url));
const root=path.join(here,'../.tools/facts-qa');await mkdir(root,{recursive:true});
const base=()=>({book:{id:'demo',edition:'edition-a'},chapter:{id:'ch1'},model:'unit-test-fingerprint',passages:[{id:'p1',text:'Mara walks along the harbor guard post.'},{id:'p3',text:'A bell rang twice, and the harbor gate opened.'}]});
const tmp=()=>mkdtemp(path.join(root,'run-'));
const fakeResult=(messages,changes={})=>{const u=JSON.parse(messages[1].content).source_units;
return {model:'test-only',fingerprint:'unit-test-fingerprint',output:{facts:[{kind:'character',subject:'Mara',evidence_id:u[0].evidence_id}]},...changes};};
test('facts come only from selected units; no raw passage or reading position persists in chunk cache',async()=>{
  const cacheDir=await tmp(), input=base();let calls=0;
  const analyze=makeChapterAnalyzer({cacheDir,inferLocal:async ({messages})=>{calls++;const joins=messages.map(m=>m.content).join(' ');assert.ok(!joins.includes('Unread secret'));return fakeResult(messages)}});
  const r=await analyze(input);assert.equal(r.facts[0].paragraph_id,'p1');assert.equal(r.facts[0].text,input.passages[0].text);assert.equal(r.facts[0].model,input.model);
  const files=await readdir(cacheDir);assert.equal(files.length,1);const stored=await readFile(path.join(cacheDir,files[0]),'utf8');
  assert.ok(!stored.includes('harbor guard'));assert.ok(!stored.includes('position'));assert.ok(!stored.includes('chapter_id'));
  const cached=await analyze(input);assert.equal(cached.cached_chunks,1);assert.equal(calls,1);assert.deepEqual(cached.facts,r.facts);
  assert.notEqual(await analysisCacheKey(input),await analysisCacheKey({...input,passages:input.passages.slice(1)}));
  assert.notEqual(await analysisCacheKey(input),await analysisCacheKey({...input,book:{...input.book,edition:'different'}}));
});
test('bad anchors reject all and do not checkpoint; corrupted cache does not introduce unsourced prose',async()=>{
 const cacheDir=await tmp(),input=base();
 let bad=true,calls=0;const analyze=makeChapterAnalyzer({cacheDir,inferLocal:async ({messages})=>{calls++;return bad?fakeResult(messages,{output:{facts:[{evidence_id:'other',kind:'character',subject:'Fake'}]}}):fakeResult(messages)}});
 await assert.rejects(analyze(input),{code:'no_grounded_model_selections'});assert.equal((await readdir(cacheDir)).length,0);bad=false;await analyze(input);
 const files=await readdir(cacheDir);const f=path.join(cacheDir,files[0]);const record=JSON.parse(await readFile(f,'utf8'));record.selections.facts[0].summary='NEW UNREAD DETAIL';await writeFile(f,JSON.stringify(record));const v=await analyze(input);
 assert.equal(v.generated_chunks,1);assert.equal(calls,3);assert.ok(!JSON.stringify(v).includes('NEW UNREAD DETAIL'));
});
test('abort resumes from finished chunks and never reports partial input as complete',async()=>{
 const cacheDir=await tmp(),input={...base(),passages:Array.from({length:37},(_,i)=>({id:'p'+i,text:'Mara visits the harbor on day '+i+'.'}))};
 const ctrl=new AbortController();let calls=0;const a=makeChapterAnalyzer({cacheDir,inferLocal:async({messages})=>{calls++;return fakeResult(messages)}});
 await assert.rejects(a({...input,signal:ctrl.signal,onProgress:()=>ctrl.abort()}),{code:'analysis_aborted'});assert.equal(calls,1);assert.equal((await readdir(cacheDir)).length,1);
 const r=await a(input);assert.equal(r.chunk_count,3);assert.equal(r.cached_chunks,1);assert.equal(r.generated_chunks,2);
 const more={...input,passages:[...input.passages,{id:'p37',text:'Mara returns home.'}]};const s=await a(more);assert.equal(s.cached_chunks,2);assert.equal(s.generated_chunks,1);
});
test('invalid/truncated and wrong provider versions fail instead of returning facts',async()=>{
 const input=base();for (const [patch,code] of [[{fingerprint:'wrong'},'analysis_model_changed'],[{finish_reason:'length'},'analysis_output_incomplete'],[{output:'bad json'},'invalid_model_output']]){
   const cacheDir=await tmp();const analyze=makeChapterAnalyzer({cacheDir,inferLocal:async ({messages})=>fakeResult(messages,patch)});await assert.rejects(analyze(input),{code});assert.equal((await readdir(cacheDir)).length,0);
 }
});

test('a genuine second output can paraphrase an anchored role, preserve tense, and replay the verified variant',async()=>{
 const input=base();input.passages=[{id:'p17',text:'Talin was the warden of the North Gate.'}];let select=0,compose=0;
 const a=makeChapterAnalyzer({cacheDir:await tmp(),inferLocal:async ({schema})=>{
    if(schema.properties.summaries){compose++;return {fingerprint:input.model,output:{summaries:[{fact_id:'s0',text:'Talin served as the warden of the North Gate.'}]}}}
    select++;return {fingerprint:input.model,output:{facts:[{kind:'character',subject:'Talin',evidence_id:'e0_0'}]}};
 }});
 const r=await a(input);assert.equal(r.summarized,1);let f=r.facts[0];assert.equal(f.text,'Talin served as the warden of the North Gate.');assert.notEqual(f.text,f.quote);assert.equal(f.quote,input.passages[0].text);assert.equal(f.provenance,'local_model_constrained_summary');
 const cached=await a(input);assert.equal(cached.summarized,1);assert.deepEqual(r.facts,cached.facts);assert.equal(select,1);assert.equal(compose,1);
});
test('invented identity, changed tense, wrong actor, omitted qualifier, title conflation fail to the attributed original',async()=>{
 const input=base();input.passages=[{id:'p9',text:'Talin was the warden of the North Gate.'},{id:'p15',text:'Talin looked toward the king.'}];
 for(const text of ['Talin serves as the warden of the North Gate.','Talin served as the warden.','The king held the role of the warden of the North Gate.','Talin was secretly the king.']){
 const a=makeChapterAnalyzer({cacheDir:await tmp(),inferLocal:async({schema})=>({fingerprint:input.model,output:schema.properties.summaries?{summaries:[{fact_id:'s0',text}]}:{facts:[{evidence_id:'e0_0',kind:'character',subject:'Talin'}]}})});const r=await a(input);
 assert.equal(r.summarized,0);assert.equal(r.summary_rejected,1);assert.equal(r.facts[0].text,r.facts[0].quote);assert.equal(r.facts[0].provenance,'local_model_extractive');
 }
});
test('self-introduction can generate a reminder without inventing a real name, alias, title, or other speaker',async()=>{
 const input=base();input.passages=[{id:'p4',text:'“Let us start again. I am Ilene Vale.”'}];
 for(const [text,count] of [['The speaker gives the name Ilene Vale.',1],['The speaker is secretly Mira Val.',0],['Ilene Vale is the captain.',0]]){
 const a=makeChapterAnalyzer({cacheDir:await tmp(),inferLocal:async({schema})=>({fingerprint:input.model,output:schema.properties.summaries?{summaries:[{fact_id:'s0',text}]}:{facts:[{evidence_id:'e0_0',kind:'character',subject:'Ilene Vale'}]}})});
 const r=await a(input);assert.equal(r.summarized,count);assert.equal(r.facts[0].quote,input.passages[0].text);
 }
});
test('an incomplete optional summary is reported and does not poison the chunk checkpoint',async()=>{
 const input=base();input.passages=[{id:'p2',text:'“I am Ilene Vale.”'}];const dir=await tmp();let available=false;
 const a=makeChapterAnalyzer({cacheDir:dir,inferLocal:async({schema})=>{if(schema.properties.summaries&&!available)throw Error('provider interrupted');return {fingerprint:input.model,output:schema.properties.summaries?{summaries:[{fact_id:'s0',text:'The speaker gives the name Ilene Vale.'}]}:{facts:[{evidence_id:'e0_0',kind:'character',subject:'Ilene Vale'}]}}}});
 const first=await a(input);assert.equal(first.summary_unavailable,1);assert.equal(first.summarized,0);assert.equal((await readdir(dir)).length,0);
 available=true;const next=await a(input);assert.equal(next.summarized,1);assert.equal(next.summary_unavailable,0);
});
