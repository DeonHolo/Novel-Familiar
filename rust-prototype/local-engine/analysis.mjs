import {spawn} from 'node:child_process';
import {randomUUID} from 'node:crypto';
import {stat, readFile, mkdir, rename, writeFile, rm} from 'node:fs/promises';
import path from 'node:path';
import {fileURLToPath} from 'node:url';

const here=path.dirname(fileURLToPath(import.meta.url));
const executable=path.resolve(here, '../.tools/reader-evidence-target/release',process.platform==='win32'?'reader-evidence.exe':'reader-evidence');
const defaultCache=path.resolve(here,'../.tools/reading-evidence-cache');
const cleanError=(code)=>Object.assign(new Error(code),{code});
function abortIf(signal){if(signal?.aborted)throw cleanError('analysis_aborted');}
async function core(args,signal) {
  abortIf(signal);
  const encoded=Buffer.from(JSON.stringify(args));
  if(encoded.length>8*1024*1024)throw cleanError('selection_too_large');
  return new Promise((resolve,reject)=>{
    let out=[],bytes=0,done=false;
    const proc=spawn(executable,[],{windowsHide:true,stdio:['pipe','pipe','ignore']});
    const finish=(err,res)=>{if(done)return;done=true;clearTimeout(timer);signal?.removeEventListener('abort',abort);err?reject(err):resolve(res)};
    const abort=()=>{proc.kill();finish(cleanError('analysis_aborted'));};
    const timer=setTimeout(()=>{proc.kill();finish(cleanError('evidence_validation_timeout'));},30000);
    signal?.addEventListener('abort',abort,{once:true}); if(signal?.aborted){abort();return}
    proc.stdout.on('data',buf=>{bytes+=buf.length;if(bytes>2*1024*1024){proc.kill();finish(cleanError('evidence_result_too_large'));return;}out.push(buf)});
    proc.on('error',()=>finish(cleanError('evidence_engine_unavailable')));
    proc.stdin.on('error',()=>{});
    proc.on('close',code=>{try{const r=JSON.parse(Buffer.concat(out).toString('utf8'));if(code===0&&!r.error)finish(null,r);else finish(cleanError(/^[a-z_]{1,64}$/.test(r.error)?r.error:'evidence_validation_failed'));}catch{finish(cleanError('evidence_validation_failed'))}});
    proc.stdin.end(encoded);
  });
}
let compiledVersion;
export async function analysisVersion(){
  const st=await stat(executable).catch(()=>{throw cleanError('evidence_engine_unavailable')});
  const k=[st.size,st.mtimeMs,st.ctimeMs].join(':');
  if(compiledVersion?.key===k)return compiledVersion.version;
  const {analysis_version:version}=await core({op:'version'});
  if(!/^[a-f0-9]{64}$/.test(version))throw cleanError('evidence_version_unavailable');
  compiledVersion={key:k,version};return version;
}
function argumentsFor({book,chapter,passages,model}) {
  if(!Array.isArray(passages)||typeof model!=='string'||!model.trim())throw cleanError('invalid_analysis_selection');
  return {book_id:book?.id,edition:book?.edition,chapter_id:chapter?.id,model,paragraphs:passages.map(({id,text})=>({id,text}))};
}
export const analysisCacheKey=async input=>(await core({...argumentsFor(input),op:'key'},input.signal)).cache_key;
let productionProvider;
async function infer(options){productionProvider??=await import('./provider.mjs');return productionProvider.inferLocal(options);}
export function makeChapterAnalyzer({inferLocal,cacheDir}) {
return async function analyze(input) {
  const {signal,model,onProgress}=input;const base=argumentsFor(input),check=await core({...base,op:'key'},signal),facts=new Map();
  let cacheHits=0,rejected=0,generated=0,summarized=0,summaryRejected=0,summaryUnavailable=0;
  const call=async(prompt,maxTokens)=>{
    const result=await inferLocal({messages:prompt.messages,schema:prompt.schema,signal,maxTokens});abortIf(signal);
    if(!result||result.fingerprint!==model)throw cleanError('analysis_model_changed');
    if((result.finish_reason&&result.finish_reason!=='stop')||result.truncated===true)throw cleanError('analysis_output_incomplete');
    return result.output;
  };
  for(let i=0;i<check.chunk_count;i++){
    abortIf(signal);
    const chunk=await core({...base,op:'prepare',chunk_index:i},signal);
    if(!/^[a-f0-9]{64}$/.test(chunk.chunk_key))throw cleanError('invalid_checkpoint_key');
    const file=path.join(cacheDir,chunk.chunk_key+'.json');
    const step=(op,output,summaries)=>core({...base,op,chunk_index:i,output,summaries},signal);
    let accepted, choices=[], complete=true;
    // Revalidate both the evidence and the finite grammatical paraphrase choices.
    try{
      const cached=JSON.parse(await readFile(file,'utf8'));
      if(cached.version===2&&cached.key===chunk.chunk_key&&Array.isArray(cached.summaryChoices)){
        const v=await step('accept',cached.selections);
        if(v.rejected===0){const replay=await step('replay',v.selections,cached.summaryChoices);
          if(!replay.summary_rejected){accepted={...v,facts:replay.facts};summarized+=replay.summarized;cacheHits++}}
      }
    }catch(err){abortIf(signal);}
    if(!accepted){
      accepted=await step('accept',await call(chunk,1024));
      if(accepted.rejected&&!accepted.facts.length)throw cleanError('no_grounded_model_selections');
      generated++;rejected+=accepted.rejected;
      const guide=await step('guide',accepted.selections);
      if(guide.eligible){
        try{
          // The model writes a reminder, not an unchecked alias or a new biography.
          // The verifier licenses subject, tense and full role/name before display.
          const verified=await step('verify',accepted.selections,await call(guide,512));
          accepted.facts=verified.facts;choices=verified.summary_choices;summarized+=verified.summarized;summaryRejected+=verified.summary_rejected;
        }catch(e){
          abortIf(signal);
          if(e?.code==='analysis_model_changed')throw e;
          // A missing or ungrounded optional paraphrase must never replace good evidence.
          summaryUnavailable++;complete=false;
        }
      }
      if(complete){
        await mkdir(cacheDir,{recursive:true}); const tmp=path.join(cacheDir,chunk.chunk_key+'.'+randomUUID()+'.tmp');
        try{await writeFile(tmp,JSON.stringify({version:2,key:chunk.chunk_key,selections:accepted.selections,summaryChoices:choices}),{flag:'wx',mode:0o600});await rename(tmp,file);}
        finally{await rm(tmp,{force:true}).catch(()=>{});}
      }
    }
    for(const f of accepted.facts)facts.set(f.id,f);
    await onProgress?.({completed:i+1,total:check.chunk_count,cacheHits,generated,rejected,summarized});
  }
  return {facts:[...facts.values()],cache_key:check.cache_key,model,provenance:'local_model_generated_and_extractive',chunk_count:check.chunk_count,generated_chunks:generated,cached_chunks:cacheHits,rejected,summarized,summary_rejected:summaryRejected,summary_unavailable:summaryUnavailable};
};
}
const defaultAnalyzer=makeChapterAnalyzer({inferLocal:infer,cacheDir:defaultCache});
// Host-only absolute path under the trusted dataRoot, never a client parameter.
export async function analyzeChapter(input){
  const dir=input.checkpointDir;
  if(dir===undefined)return defaultAnalyzer(input);
  if(typeof dir!=='string'||!path.isAbsolute(dir))throw cleanError('invalid_checkpoint_directory');
  return makeChapterAnalyzer({inferLocal:infer,cacheDir:path.resolve(dir)})(input);
}
