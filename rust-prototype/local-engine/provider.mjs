// Single pinned, offline llama.cpp provider. Never accepts URLs, model paths or tools from the browser.
import * as fs from 'node:fs/promises';
import {createReadStream} from 'node:fs';
import {createHash, randomBytes} from 'node:crypto';
import {createServer} from 'node:net';
import {execFile,spawn} from 'node:child_process';
import {promisify} from 'node:util';
import {fileURLToPath} from 'node:url';
import path from 'node:path';
import os from 'node:os';
import {setTimeout as sleep} from 'node:timers/promises';

const override=process.env.READER_INFERENCE_DIR;
if(override&&!/^[a-z]:[\\/]/i.test(override))throw new Error('invalid_local_inference_directory');
const dir=override?path.resolve(override):fileURLToPath(new URL('../.tools/inference/',import.meta.url));
const exe=path.join(dir,'llama-b13801','llama-server.exe');
// Host startup configuration only. The API never accepts model or path overrides from a request.
const profiles={
 e2b:{name:'gemma-4-E2B-it-Q4_0',digest:'8e30dff3ac4c8434c49a7036fa15564bdbb6044e42bf04550bf1a096ad7e6a52',size:2841481184,blocks:35,ramMin:6400,fullGpuMin:6000,layerMiB:95},
 '12b':{name:'gemma-4-12B-it-Q4_0',digest:'3712b9bd32cae83a22f67ee7a4466d8d7a4f21646ac8a07d19bf9418e8767a70',size:7219673216,blocks:48,ramMin:13312,fullGpuMin:11264,layerMiB:190},
};
const chosen=process.env.READER_LOCAL_MODEL||'e2b';const profile=Object.hasOwn(profiles,chosen)?profiles[chosen]:null;
if(!profile)throw new Error('unsupported_local_reader_model');
export const MODEL=profile.name;
export const DIGEST=profile.digest;
export const FINGERPRINT='gguf:sha256:'+DIGEST+':llama.cpp-b13801';
const size=profile.size;
const file=path.join(dir,MODEL+'.gguf');
const memoryFloorMiB=1850;
let memoryTrips=0,requiredRam=profile.ramMin;
const run=promisify(execFile);
const tag={model:MODEL,fingerprint:FINGERPRINT};
let active, idle, busy=false, checked='', shutting=false, phase='idle';

export function localResourcePlan(freeRamMiB,freeGpuMiB,key=chosen,ramNeeded=0){
 const m=Object.hasOwn(profiles,key)?profiles[key]:null;
 if(!m||!Number.isFinite(freeRamMiB)||!Number.isFinite(freeGpuMiB)||freeRamMiB<Math.max(m.ramMin,ramNeeded))return {allowed:false,reason:'insufficient_free_memory'};
 if(key==='12b'&&freeGpuMiB<m.fullGpuMin)return {allowed:false,reason:'insufficient_gpu_memory'};
 const layers=freeGpuMiB>=m.fullGpuMin?m.blocks+1:Math.max(0,Math.min(m.blocks-1,Math.floor((freeGpuMiB-2450)/m.layerMiB)));
 return {allowed:true,layers};
}
function fail(code){return Object.assign(new Error(code),{code})}
export async function localModelStatus() {
  try {await fs.access(exe)} catch {return {...tag,available:false,reason:'runtime_missing',running:false}}
  try {if((await fs.stat(file)).size!==size) throw Error()} catch {return {...tag,available:false,reason:'model_missing_or_incomplete',running:false}}
  if(!active&&os.freemem()/1048576<requiredRam)return {...tag,available:false,running:false,busy,phase,reason:'insufficient_free_memory',requiredRamMiB:requiredRam};if(!active&&chosen==='12b'&&(await freeMiB())<profile.fullGpuMin)return {...tag,available:false,running:false,busy,phase,reason:'insufficient_gpu_memory'};return {...tag,available:true,running:!!active?.ready,busy,phase};
}
async function verify() {
  const st=await fs.stat(file);const key=[st.size,st.mtimeMs,st.ctimeMs].join(':');
  if(key===checked)return;
  const hash=createHash('sha256');
  for await (const buf of createReadStream(file))hash.update(buf);
  if(hash.digest('hex')!==DIGEST)throw fail('model_integrity_failed');
  checked=key;
}
async function freeMiB() {
  try{
    const {stdout}=await run(path.join(process.env.SystemRoot||'C:/Windows','System32','nvidia-smi.exe'),
      ['--query-gpu=memory.free','--format=csv,noheader,nounits','--id=0'],{windowsHide:true,timeout:4000});
    const n=Number(stdout.trim());if(Number.isFinite(n)&&n>0)return n;
  }catch{}
  return 0;
}
async function ephemeral() {
  const sock=createServer();await new Promise((ok,no)=>{sock.once('error',no);sock.listen({host:'127.0.0.1',port:0,exclusive:true},ok)});
  const p=sock.address().port;await new Promise(r=>sock.close(r));return p;
}
function stop(){
  clearTimeout(idle);const a=active;active=null;clearInterval(a?.guard);if(a?.child&&a.child.exitCode===null&&!a.child.killed)a.child.kill();
}
export async function stopLocalModel(){stop();}
process.once('exit',()=>{shutting=true;stop()});
function resetIdle(){clearTimeout(idle);idle=setTimeout(stop,45_000);idle.unref()}
async function start(signal) {
  if(active?.ready)return active;
  const status=await localModelStatus();if(!status.available)throw fail(status.reason);
  if(os.freemem()/1048576<requiredRam)throw fail('insufficient_free_memory');phase='verifying';await verify();signal.throwIfAborted();phase='loading';
  const free=await freeMiB();
  // Vulkan reports total heap budget on some WDDM drivers even when another app is using it.
  // Use nvidia-smi's real free memory; if unavailable use CPU, never blindly offload.
  const ram=os.freemem()/1048576,plan=localResourcePlan(ram,free,chosen,requiredRam);if(!plan.allowed)throw fail(plan.reason);const layers=plan.layers;
  const port=await ephemeral(), key=randomBytes(32).toString('hex');
  const args=['-m',file,'--alias',MODEL,'--host','127.0.0.1','--port',String(port),'--api-key',key,
    '--offline','--log-disable','--no-warmup','--no-ui','--no-slots','--no-mmproj','--no-ui-mcp-proxy','--sleep-idle-seconds','75','--no-cache-prompt','--cache-ram','0',
    '--no-repack','--parallel','1','--ctx-size','3072','--batch-size','128','--ubatch-size','64','--threads','4',
    '--threads-batch','4','--fit','on','--fit-target','2048','-ngl',String(layers),'--reasoning-budget','0'];
  const env={};for(const n of ['SystemRoot','WINDIR','TEMP','TMP','PATH','COMSPEC','PATHEXT','NUMBER_OF_PROCESSORS','PROCESSOR_ARCHITECTURE'])if(process.env[n])env[n]=process.env[n];
  env.LLAMA_HOME=dir;env.LOCALAPPDATA=dir;env.APPDATA=dir;env.USERPROFILE=dir;env.LLAMA_CACHE=dir;env.HF_HUB_OFFLINE='1';env.NO_PROXY='127.0.0.1,localhost';
  const gate=createServer(socket=>socket.destroy());
  await new Promise((ok,no)=>{gate.once('error',()=>no(fail('model_busy_elsewhere')));gate.listen({host:'127.0.0.1',port:43983,exclusive:true},ok)});
  gate.unref();
  let child;
  try{child=spawn(exe,args,{cwd:dir,env,windowsHide:true,stdio:'ignore',shell:false})}catch(e){gate.close();throw e}
  const a={child,port,key,ready:false,error:false,layers,freeBeforeMiB:free,ramBeforeMiB:Math.floor(ram)};
  a.guard=setInterval(()=>{if(active===a&&os.freemem()/1048576<memoryFloorMiB){requiredRam=Math.max(requiredRam,a.ramBeforeMiB+1024);memoryTrips++;stop();}},1000);a.guard.unref();active=a;child.once('error',()=>{a.error=true;clearInterval(a.guard);gate.close();if(active===a)active=null});child.once('exit',()=>{a.exited=true;clearInterval(a.guard);gate.close();if(active===a)active=null});
  const deadline=Date.now()+360000;
  try{
    while(Date.now()<deadline){
      signal.throwIfAborted();
      if(a.error||a.exited||shutting)throw fail('model_start_failed');
      try{
        const r=await fetch('http://127.0.0.1:'+port+'/v1/models',{headers:{Authorization:'Bearer '+key},redirect:'error',signal:AbortSignal.any([signal,AbortSignal.timeout(1200)])});
        if(r.ok){const body=await r.json();if(body.data?.some(x=>x.id===MODEL)){
          const unauth=await fetch('http://127.0.0.1:'+port+'/v1/chat/completions',{method:'POST',headers:{'Content-Type':'application/json'},body:'{}',redirect:'error',signal:AbortSignal.any([signal,AbortSignal.timeout(2500)])});
          await unauth.body?.cancel();
          if(unauth.status!==401){a.error=true;break}a.ready=true;return a
        }}
      }catch{}
      await sleep(250);
    }
    throw fail('model_start_timeout');
  }catch(e){if(active===a)stop();throw e}
}
export async function inferLocal({messages,schema,signal=undefined,maxTokens=768}={}) {
  if(busy)throw fail('model_busy');
  if(!Array.isArray(messages)||!messages.length||messages.length>8||messages.some(m=>!m||!['system','user'].includes(m.role)||typeof m.content!=='string')||
    messages.reduce((s,m)=>s+m.content.length,0)>24000||!schema||typeof schema!=='object'||JSON.stringify(schema).length>24000)throw fail('invalid_model_request');
  if(!Number.isInteger(maxTokens)||maxTokens<1||maxTokens>1800)throw fail('invalid_token_limit');
  const timer=AbortSignal.timeout(600000);
  const sig=signal?AbortSignal.any([timer,signal]):timer;
  busy=true;clearTimeout(idle);
  const began=Date.now(),tripsBefore=memoryTrips;let started;
  try{
    sig.throwIfAborted();const a=await start(sig);started=Date.now();sig.throwIfAborted();phase='generating';
    const res=await fetch('http://127.0.0.1:'+a.port+'/v1/chat/completions',{method:'POST',redirect:'error',signal:sig,
      headers:{'Content-Type':'application/json',Authorization:'Bearer '+a.key},body:JSON.stringify({model:MODEL,messages,
      temperature:0,seed:31415,max_tokens:maxTokens,stream:false,cache_prompt:false,chat_template_kwargs:{enable_thinking:false},
      response_format:{type:'json_schema',json_schema:{name:'local_reader_facts',strict:true,schema}}})});
    if(!res.ok){await res.body?.cancel();throw fail('model_request_failed_'+res.status)}
    const text=await res.text();if(text.length>500000)throw fail('model_response_too_large');
    let data;try{data=JSON.parse(text)}catch{throw fail('invalid_model_response')}
    const item=data.choices?.[0];if(item?.finish_reason!=='stop')throw fail(item?.finish_reason==='length'?'model_output_truncated':'model_output_incomplete');
    let output;try{output=JSON.parse(item.message.content)}catch{throw fail('invalid_model_json')}
    if(!output||Array.isArray(output)||typeof output!=='object')throw fail('invalid_model_json');
    return {...tag,output,loadMs:started-began,inferenceMs:Date.now()-started,elapsedMs:Date.now()-began,
      promptTokens:data.usage?.prompt_tokens||0,outputTokens:data.usage?.completion_tokens||0,offloadLayers:a.layers,
      gpuFreeBeforeMiB:a.freeBeforeMiB,ramFreeBeforeMiB:a.ramBeforeMiB};
  } catch (e) {
    if(memoryTrips>tripsBefore)throw fail('insufficient_free_memory');if(sig.aborted){stop();throw fail(signal?.aborted?'model_cancelled':'model_timeout')}
    throw (e?.code&&typeof e.code==='string'?e:fail('model_unavailable'));
  } finally {busy=false;phase='idle';if(active)resetIdle()}
}
