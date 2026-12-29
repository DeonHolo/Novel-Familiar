// Local UI smoke test for a new profile and an empty, disposable library.
// Never uses a person's browser profile, existing shelf, model or network API.
import assert from 'node:assert/strict';
import http from 'node:http';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {readFile,mkdtemp,realpath,rm} from 'node:fs/promises';
import {existsSync} from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import {fileURLToPath} from 'node:url';
import {setTimeout as wait} from 'node:timers/promises';
import {makeReaderApi} from '../local-engine/reader-api.mjs';
const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..'),dist=path.resolve(process.env.READER_QA_DIST||path.join(root,'dist'));
const temp=await realpath(os.tmpdir()),owned=await mkdtemp(path.join(temp,'reader-empty-')),profile=path.join(owned,'profile');
const mime={'index.html':'text/html','styles.css':'text/css','boot.js':'text/javascript','pkg/iggy_reader.js':'text/javascript','pkg/iggy_reader_bg.wasm':'application/wasm'};
const files=new Map(await Promise.all(Object.entries(mime).map(async([id,t])=>[id,[t,await readFile(path.join(dist,id))]])));
let api,analyze=0,failed=0;const server=http.createServer((req,res)=>{
  if(req.url?.startsWith('/api/')){if(req.url.endsWith('/analyze'))analyze++; void api(req,res);return;}
  const key=req.url==='/'?'index.html':req.url?.slice(1),f=files.get(key);if(!f){res.writeHead(404).end();return;}
  res.writeHead(200,{'content-type':f[0]});res.end(f[1]);
});
await new Promise((ok,no)=>server.once('error',no).listen(0,'127.0.0.1',ok));const port=server.address().port,origin='http://127.0.0.1:'+port;api=makeReaderApi({root,port,dataRoot:path.join(owned,'empty-shelf')});
const exe=[process.env.CHROME_PATH,...[process.env.ProgramFiles,process.env['ProgramFiles(x86)']].filter(Boolean).flatMap(p=>['Google/Chrome/Application/chrome.exe','Microsoft/Edge/Application/msedge.exe'].map(f=>path.join(p,f)))].find(f=>f&&existsSync(f));
let browser,buf='',seq=0,checks=0,modelCalls=0;const pending=new Map();
function check(v,n){assert.ok(v,n);checks++}
function c(method,params={},sessionId){return new Promise((ok,no)=>{let id=++seq,t=setTimeout(()=>no(Error('Browser timed out: '+method)),10000);pending.set(id,{ok,no,t});browser.stdio[3].write(JSON.stringify({id,method,params,sessionId})+'\0')});}
try{
 assert.ok(exe,'Set CHROME_PATH to a local Chrome/Edge binary.');
 browser=spawn(exe,['--headless=new','--mute-audio','--disable-sync','--disable-background-networking','--disable-component-update','--no-first-run','--no-default-browser-check','--remote-debugging-pipe','--user-data-dir='+profile,'about:blank'],{stdio:['ignore','ignore','ignore','pipe','pipe'],windowsHide:true});
 browser.stdio[4].setEncoding('utf8');browser.stdio[4].on('data',part=>{buf+=part;let i;while((i=buf.indexOf('\0'))>=0){const m=JSON.parse(buf.slice(0,i));buf=buf.slice(i+1);const h=pending.get(m.id);if(h){clearTimeout(h.t);pending.delete(m.id);m.error?h.no(Error('Browser '+m.error.code)):h.ok(m.result);}else if(m.method==='Runtime.exceptionThrown')failed++;else if(m.method==='Fetch.requestPaused'){const r=m.params.request;const allow=r.url.startsWith(origin+'/')&&r.method==='GET';if(r.url.endsWith('/analyze'))modelCalls++;c(allow?'Fetch.continueRequest':'Fetch.failRequest',allow?{requestId:m.params.requestId}:{requestId:m.params.requestId,errorReason:'BlockedByClient'},m.sessionId).catch(()=>{});}}});
 for(const width of [1280,390]){
  const {browserContextId}=await c('Target.createBrowserContext'),{targetId}=await c('Target.createTarget',{url:'about:blank',browserContextId}),{sessionId:s}=await c('Target.attachToTarget',{targetId,flatten:true});
  const ev=async(expression)=>(await c('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true},s)).result?.value;
  const ready=async(expression)=>{for(let i=0;i<100;i++){try{if(await ev(expression))return true;}catch{}await wait(65)}return false;};
  await c('Runtime.enable',{},s);await c('Page.enable',{},s);await c('Fetch.enable',{patterns:[{urlPattern:'*',requestStage:'Request'}]},s);
  await c('Emulation.setDeviceMetricsOverride',{width,height:850,deviceScaleFactor:1,mobile:width===390},s);
  await c('Page.navigate',{url:origin+'/#reader'},s);
  check(await ready("document.querySelector('.add-book-button')?.textContent.trim()==='Add your first book'"),'fresh full/deep link has first-book action');
  check(await ev("!document.querySelector('.library-feature,.shelf-book,#reader-title')"),'no fake book/reader after deep link');
  check(await ev("document.querySelector('#library-title')?.textContent==='Library'"),'library heading');
  check(await ev("!Object.values(JSON.parse(localStorage.getItem('iggy.reader.local.prototype.v1')||'{}').progress||{}).length"),'no prepared reading history');
  await ev("document.querySelector('.add-book-button').click()");check(await ready("document.querySelector('dialog[open] input[type=file]')?.accept.includes('.pdf')&&document.querySelector('dialog[open] input[type=file]')?.accept.includes('.epub')"),'EPUB and PDF picker');
  await ev("document.querySelector('dialog[open]').close();location.hash='reader'");await wait(160);check(await ev("!!document.querySelector('#library-title')&&!document.querySelector('#reader-title')"),'repeated empty reader route stays on shelf');
  await c('Page.reload',{},s);check(await ready("!!document.querySelector('.add-book-button')&&!document.querySelector('#reader-title')"),'empty reload');
  check(await ev("document.documentElement.scrollWidth<=innerWidth+1"),'fits viewport');await c('Target.disposeBrowserContext',{browserContextId});
 }
 check(failed===0,'no uncaught browser exceptions');check(analyze===0&&modelCalls===0,'no model requests');
 console.log(JSON.stringify({passed:checks,desktop:1280,mobile_layout:390,model_requests:analyze,uncaught:failed}));
}finally{
 if(browser&&browser.exitCode===null){await c('Browser.close').catch(()=>{});if(browser.exitCode===null){browser.kill();await Promise.race([once(browser,'exit'),wait(1200)])}}
 server.closeAllConnections();await new Promise(ok=>server.close(ok));const actual=await realpath(owned).catch(()=>null);if(actual&&path.dirname(actual)===temp&&path.basename(actual).startsWith('reader-empty-'))await rm(actual,{recursive:true,force:true,maxRetries:4,retryDelay:200});
}
