import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {createServer} from 'node:http';
import {existsSync} from 'node:fs';
import {readFile,writeFile,mkdir,mkdtemp,realpath,rm,copyFile} from 'node:fs/promises';
import {dirname,resolve,join,relative,extname,sep,isAbsolute} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as sleep} from 'node:timers/promises';
import {tmpdir} from 'node:os';

const root=resolve(dirname(fileURLToPath(import.meta.url)),'..');
const dist=await realpath(resolve(root,process.argv[2]||'dist'));
assert.ok(existsSync(join(dist,'pkg','iggy_reader_bg.wasm')),'Build the WASM preview first (then pass its dist or dist/web directory).');
const published=resolve(root,'../test-results/rust-reader'),runs=resolve(root,'../test-results/rust-reader-runs');
await mkdir(runs,{recursive:true});const out=await mkdtemp(join(runs,'run-'));
const tmp=await realpath(tmpdir()),profile=await mkdtemp(join(tmp,'iggy-rust-screen-'));
const chrome=[process.env.CHROME_PATH,process.env.ProgramFiles&&join(process.env.ProgramFiles,'Google/Chrome/Application/chrome.exe'),process.env['ProgramFiles(x86)']&&join(process.env['ProgramFiles(x86)'],'Microsoft/Edge/Application/msedge.exe'),'/usr/bin/chromium','/usr/bin/google-chrome'].find(p=>p&&existsSync(p));
assert.ok(chrome,'Set CHROME_PATH to local Chrome or Edge.');
const server=createServer(async(req,res)=>{
 try {
  const u=new URL(req.url,'http://127.0.0.1'), name=decodeURIComponent(u.pathname).replace(/^\/+/, '')||'index.html';
  const safe=name==='index.html'||name==='boot.js'||name==='styles.css'||/^(pkg|assets)\/[\w./-]+$/.test(name);
  if(req.method!=='GET'||!safe||name.split('/').some(s=>!s||s.startsWith('.')))return res.writeHead(404).end();
  const file=await realpath(resolve(dist,name)),rel=relative(dist,file);
  if(!rel||rel.startsWith('..'+sep)||isAbsolute(rel))return res.writeHead(404).end();
  const type={'.html':'text/html; charset=utf-8','.js':'text/javascript; charset=utf-8','.css':'text/css; charset=utf-8','.wasm':'application/wasm','.svg':'image/svg+xml','.png':'image/png','.woff2':'font/woff2'}[extname(file)];
  if(!type)return res.writeHead(404).end();res.writeHead(200,{'Content-Type':type,'Cache-Control':'no-store'}).end(await readFile(file));
 }catch{res.writeHead(404).end()}
});
server.listen(0,'127.0.0.1');await once(server,'listening');const origin='http://127.0.0.1:'+server.address().port;
const child=spawn(chrome,['--headless=new','--no-first-run','--no-default-browser-check','--disable-background-networking','--disable-sync','--disable-component-update','--mute-audio','--remote-debugging-pipe','--user-data-dir='+profile,'about:blank'],{windowsHide:true,stdio:['ignore','ignore','ignore','pipe','pipe']});
const events=[],requests=new Map();let seq=0,buffer=Buffer.alloc(0);
child.stdio[4].on('data',part=>{buffer=Buffer.concat([buffer,part]);let pos;while((pos=buffer.indexOf(0))>=0){
 let msg=JSON.parse(buffer.subarray(0,pos));buffer=buffer.subarray(pos+1);
 if(msg.id){const p=requests.get(msg.id);if(p){clearTimeout(p.timer);requests.delete(msg.id);msg.error?p.reject(new Error(msg.error.message)):p.resolve(msg.result)}}else events.push(msg);
}});
function call(method,params={},sessionId){const id=++seq;return new Promise((resolve,reject)=>{
 const timer=setTimeout(()=>{requests.delete(id);reject(new Error('CDP timeout '+method))},12000);
 requests.set(id,{resolve,reject,timer});child.stdio[3].write(JSON.stringify({id,method,params,sessionId})+'\0');
})}
const report={widths:{},errors:[],network:[]};let lastPage;
async function run(width,height){
 const key=width+'x'+height,results=report.widths[key]={checks:[],captures:[]};
 const {targetId}=await call('Target.createTarget',{url:'about:blank'});
 const {sessionId}=await call('Target.attachToTarget',{targetId,flatten:true});
 const c=(m,p)=>call(m,p,sessionId);
 const ev=async(expression)=>{let r=await c('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true});
  if(r.exceptionDetails)throw new Error(r.exceptionDetails.exception?.description||r.exceptionDetails.text);return r.result?.value};
 const snap=async(name)=>{await sleep(125);const r=await c('Page.captureScreenshot',{format:'png',captureBeyondViewport:false});const f=key+'-'+name+'.png';await writeFile(join(out,f),Buffer.from(r.data,'base64'));results.captures.push(f)};
 let confirmedFixture=false;lastPage={ev,snap,confirmed:()=>confirmedFixture};
 const wait=async(expr)=>{for(let i=0;i<90;i++){try{if(await ev(expr))return}catch(e){if(!/context|navigat/i.test(String(e)))throw e}await sleep(80)}throw new Error('Missing '+expr)};
 const ready=async()=>wait("!!document.querySelector('.continue-label') && !Array.from(document.images).some(i=>!i.complete)");
 const check=(bool,label)=>{assert.ok(bool,label);results.checks.push(label)};
 const click=async(selector,label)=>{const q=JSON.stringify(selector),l=JSON.stringify(label||'');const xy=await ev(`(()=>{const es=[...document.querySelectorAll(${q})];const n=es.find(n=>(! ${l} || [n.textContent.trim(),n.getAttribute('aria-label'),n.title].includes(${l}))&&n.getClientRects().length&&!n.disabled);if(!n)return null;n.scrollIntoView({block:'nearest',inline:'nearest'});const r=n.getBoundingClientRect();const x=(Math.max(0,r.left)+Math.min(innerWidth,r.right))/2,y=(Math.max(0,r.top)+Math.min(innerHeight,r.bottom))/2;const hit=document.elementFromPoint(x,y);return n.contains(hit)?{x,y}:null})()`);
  assert.ok(xy,'Visible, hittable '+selector+' '+(label||''));if(width<761){await c('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[xy]});await c('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]})}else{await c('Input.dispatchMouseEvent',{type:'mousePressed',...xy,button:'left',clickCount:1});await c('Input.dispatchMouseEvent',{type:'mouseReleased',...xy,button:'left',clickCount:1})}await sleep(100)};
 const keypress=async(key,code=key)=>{await c('Input.dispatchKeyEvent',{type:'keyDown',key,code,windowsVirtualKeyCode:key==='Escape'?27:13});await c('Input.dispatchKeyEvent',{type:'keyUp',key,code,windowsVirtualKeyCode:key==='Escape'?27:13});await sleep(70)};
 const fits=async(name)=>{const a=await ev("({width:innerWidth,scroll:document.documentElement.scrollWidth})");check(a.scroll<=a.width+1,name+' fits '+width+'px')};
 await c('Runtime.enable');await c('Page.enable');await c('Network.enable');
 await c('Emulation.setDeviceMetricsOverride',{width,height,deviceScaleFactor:1,mobile:width<761});
 await c('Emulation.setTouchEmulationEnabled',{enabled:width<761,maxTouchPoints:width<761?5:1});await c('Emulation.setEmulatedMedia',{features:[{name:'prefers-reduced-motion',value:'reduce'}]});
 await c('Page.navigate',{url:origin});await ready();
 await ev('localStorage.clear()');await c('Page.reload',{ignoreCache:true});await ready();
 confirmedFixture=await ev("document.querySelector('#continue-title')?.textContent==='The Lantern Register' && [...document.images].length===3 && [...document.images].every(i=>['lantern-register.svg','cartographer-rain.svg','orchard-clock.svg'].includes(i.currentSrc.split('/').pop()))");check(confirmedFixture,'Synthetic edition verified before capturing');await fits('Library');check(await ev("[...document.images].every(i=>i.naturalWidth>0)"),'All covers load');
 check(await ev("document.querySelectorAll('.continue-label').length===1"),'One Continue');
 await snap('library');
 await click('button','List view');check(await ev("document.querySelector('.book-shelf').dataset.layout==='list'"),'List view toggles');
 await c('Page.reload',{ignoreCache:true});await ready();check(await ev("document.querySelector('.book-shelf').dataset.layout==='list'"),'List view persists');
 await click('button','Grid view');await click('.add-book-button');check(await ev("document.querySelector('dialog').open"),'Add book opens dialog');
 await ev(`(()=>{const i=document.querySelector('.file-picker'),d=new DataTransfer();d.items.add(new File(['Original QA sample.'],'test-not-a-book.exe',{type:'application/octet-stream'}));i.files=d.files;i.dispatchEvent(new Event('change',{bubbles:true}))})()`);check(await ev("document.querySelector('.file-feedback').textContent.includes('EPUB')"),'Unsupported extension explained');
 await ev(`(()=>{const i=document.querySelector('.file-picker'),d=new DataTransfer();d.items.add(new File(['Original QA sample.'],'original.txt',{type:'text/plain'}));i.files=d.files;i.dispatchEvent(new Event('change',{bubbles:true}))})()`);check(await ev("document.querySelector('.file-feedback').textContent.includes('No book has been imported')"),'Picker does not claim successful import');await keypress('Escape');check(await ev("!document.querySelector('dialog').open && document.activeElement.matches('.add-book-button')"),'Esc restores Add book focus');
 await click('.continue-label');await wait("!!document.querySelector('.reader-passage')");await fits('Reader');
 const metric=await ev("(()=>{const e=document.querySelector('.reader-passage'),v=document.querySelector('.reader-scroll'),r=e.getBoundingClientRect(),s=getComputedStyle(e);return {proseWidth:r.width,font:s.fontFamily,fontSize:s.fontSize,lineHeight:s.lineHeight,viewportWidth:v.clientWidth,viewportHeight:v.clientHeight,bodyScrollWidth:document.documentElement.scrollWidth,bodyWidth:innerWidth}})()");
 results.reader=metric;check(metric.proseWidth>width*.19&&metric.proseWidth<=790,'Bounded prose column');check(metric.viewportHeight>=height*.60,'Prose takes majority of screen');await snap('reader');
 await cb({ev,c,click,wait,fits,check,snap,keypress,key,width,results});
 await call('Target.closeTarget',{targetId});
}
async function cb({ev,c,click,wait,fits,check,snap,keypress,key,width,results}) { 
 const select=async(sel,value)=>{await ev(`(()=>{const q=document.querySelector(${JSON.stringify(sel)});q.focus();q.value=${JSON.stringify(value)};q.dispatchEvent(new Event('change',{bubbles:true}));})()`);await sleep(70)};
 const panel=()=>ev("document.querySelector('.companion')?.innerText||''");
 const stored=()=>ev("JSON.parse(localStorage.getItem('iggy.reader.local.prototype.v1'))");
 const paragraph0=await ev("document.querySelector('.reader-passage').id");assert.ok(paragraph0);
 const contrast=()=>ev(`(()=>{const p=document.querySelector('.reader-passage'),rgb=v=>v.match(/[\\d.]+/g).slice(0,3).map(c=>{let n=Number(c)/255;return n<=.04045?n/12.92:((n+.055)/1.055)**2.4}),lum=v=>rgb(v).reduce((s,n,i)=>s+n*[.2126,.7152,.0722][i],0);let a=p,back;while(a){let c=getComputedStyle(a).backgroundColor;if(c!=='rgba(0, 0, 0, 0)'&&c!=='transparent'){back=c;break}a=a.parentElement}if(!back)return 0;let x=lum(getComputedStyle(p).color),y=lum(back);return (Math.max(x,y)+.05)/(Math.min(x,y)+.05)})()`);
 results.contrast={paper:await contrast()};check(results.contrast.paper>=4.5,'Paper prose contrast ≥4.5:1');
 await click('#reader-aa');await fits('Appearance');await snap('appearance');
 await click('.reader-choice','Sepia');results.contrast.sepia=await contrast();check(results.contrast.sepia>=4.5,'Sepia prose contrast ≥4.5:1');
 await click('.reader-custom-colors summary');await ev(`(()=>{const e=document.querySelector('input[aria-label="Text color"]'),b=document.querySelector('input[aria-label="Paper color"]');e.value='#626262';e.dispatchEvent(new Event('input',{bubbles:true}));b.value='#666666';b.dispatchEvent(new Event('input',{bubbles:true}));})()`);
 check(await ev("document.querySelector('.reader-custom-colors').innerText.includes('Low contrast')"),'Custom colors report low contrast');
 await click('button','Use theme colors');await click('.reader-custom-colors summary');
 await click('button','Increase text size');await click('.reader-choice','Wide');await click('.reader-choice','Night');
 check(await ev("document.querySelector('.reader').dataset.theme==='night'&&parseFloat(getComputedStyle(document.querySelector('.reader-passage')).fontSize)===21"),'Text size and night appearance applied to prose');
 results.contrast.night=await contrast();check(results.contrast.night>=4.5,'Night prose contrast ≥4.5:1');
 await keypress('Escape');check(await ev("document.activeElement.id==='reader-aa'"),'Appearance restores trigger focus');await snap('night');
 await click('#reader-aa');await click('.reader-choice','Paper');await click('.reader-choice','Normal');
 await click('.reader-choice','Pages');await click('#reader-appearance-close');
 const pageStats=await ev("(()=>{const c=document.querySelector('#reader-columns');return {width:c.clientWidth,content:c.scrollWidth,page:document.querySelector('.reader-nav').innerText}})()");
 results.pages=pageStats;check(/Page 1 of |Page [0-9]+ of /.test(pageStats.page),'Paginated mode uses actual page count');await fits('Pages');await snap('pages');
 if(pageStats.content>pageStats.width+2){const old=await ev("document.querySelector('#reader-columns').scrollLeft");
  const go=await ev("document.querySelector('#reader-columns').scrollLeft<document.querySelector('#reader-columns').scrollWidth-document.querySelector('#reader-columns').clientWidth-2 ? 'Next' : 'Previous'");
  await click('.reader-nav button',go);check(await ev("document.querySelector('#reader-columns').scrollLeft")!==old,'Page turn moves horizontal viewport')}
 await click('#reader-aa');await click('.reader-choice','Scroll');await click('#reader-appearance-close');
 await click('#reader-contents');await click('#reader-current-chapter');await snap('chapter-start');
 await click('.reader-name','Nell Vey');check(await ev("document.querySelector('.reader-reminder')?.innerText.includes('register')"),'Inline name opens sourced reminder');await fits('Name reminder');
 const oldScroll=await ev("document.querySelector('#reader-viewport').scrollTop");await keypress('Escape');check(await ev("document.activeElement.classList.contains('reader-name')"),'Name reminder restores keyboard focus');check(Math.abs((await ev("document.querySelector('#reader-viewport').scrollTop"))-oldScroll)<2,'Reminder closes without scrolling passage');
 await click('#reader-contents');await click('#reader-current-chapter');await click('.reader-passage[data-passage="2"]');
 const savedBefore=await stored();const savedKey=Object.keys(savedBefore.progress).find(k=>k.includes('lantern-register'));const anchorBefore=savedBefore.progress[savedKey].anchor;
 check(anchorBefore?.paragraph_id==='p03','Exact selected passage stored');
 await click('.reader-companion');check(await ev("document.querySelector('.companion')?.getAttribute('role')==="+JSON.stringify(width<761?'dialog':'complementary')),'Companion uses viewport-appropriate role');await fits('Companion');await snap('people');
 check(!/Mara|Silt Steps|Families|Progression/.test(await panel()),'No later people or hidden tabs');
 await select('#companion-sections','relationships');await click('.relationship-node');check((await panel()).includes('Nell hires Ivo'),'Relationship opens actual evidence');await click('.companion-source summary');await snap('connections');
 check((await panel()).includes('Nell hired Ivo to chart a safe crossing.'),'Pair source is exact text');
 await select('#companion-sections','journey');check((await panel()).includes('Bell Quay'),'Journey opens known stop');await snap('journey');
 await select('#companion-sections','atlas');check((await panel()).includes('Bell Quay')&&!(await panel()).includes('Reed House'),'Atlas hides later place');await snap('atlas');
 await keypress('Escape');check(await ev("!document.querySelector('.companion')&&document.activeElement.matches('.reader-companion')"),'Companion closes and restores control');
 await click('.reader-back');await wait("document.activeElement.id==='library-continue'");check(true,'Back restores featured-book focus');await c('Page.reload',{ignoreCache:true});await wait("!!document.querySelector('.continue-label')");await click('.continue-label');await wait("!!document.querySelector('.reader-passage')");
 const recovered=await stored();check(recovered.progress[savedKey].anchor?.paragraph_id===anchorBefore.paragraph_id,'Reload resumes same stored passage');check(recovered.size===21,'Font size persisted');
 await click('.reader-passage[data-passage="3"]');await click('.reader-companion');await select('#companion-sections','atlas');
 check((await panel()).includes('Mentioned')&&(await panel()).includes('Reed House'),'Newly mentioned place is not marked visited');await snap('atlas-mentioned');
 await click('.companion-close');await click('.reader-nav button','Next');await click('.reader-companion');await select('#companion-sections','journey');
 check((await panel()).includes('Reed House'),'First joint visit unlocked');await snap('journey-two-stops');
 const start=await ev("document.querySelector('.companion-detail h3').innerText");await click('.companion-actions button','Previous stop');check((await ev("document.querySelector('.companion-detail h3').innerText"))!==start,'Previous stop changes selected evidence');
 await click('.companion-close');await click('.reader-passage[data-passage="2"]');await click('.reader-companion');
 check(!(await panel()).includes('Families'),'Skipping introduction does not unlock named kinship');
 await click('.companion-close');await click('.reader-passage[data-passage="1"]');await click('.reader-passage[data-passage="2"]');await click('.reader-companion');
 check((await panel()).includes('Families'),'Kinship tab appears after introduction and relevant paragraph');await select('#companion-sections','families');check((await panel()).includes('aunt'),'Family evidence is readable');
 await click('.companion-close');await click('#reader-contents');await click('#reader-toc-0');await click('.reader-companion');
 check(!/Families|Mara Vey|Reed House/.test(await panel()),'Jumping back hides future names and family');
 await click('.companion-close');await click('.reader-back');await click('.shelf-book','Read A Cartographer of Rain');
 check(await ev("document.querySelector('.reader-title').textContent==='Dry Street'"),'Second book opens its own chapter');await click('.reader-companion');
 check(!(await panel()).includes('Nell Vey'),'Companion data cannot cross editions');
 
  }
try {
 for(const [w,h] of [[1440,900],[390,844]]){try{await run(w,h)}catch(e){const row=report.widths[w+'x'+h];row.failure=String(e.stack||e);try{if(!lastPage.confirmed())throw new Error('Fixture mismatch');row.visible=await lastPage.ev('document.body.innerText.slice(0,4000)');await lastPage.snap('failure')}catch{};report.errors.push(row.failure)}}
 report.network=[...new Set(events.filter(e=>e.method==='Network.requestWillBeSent').map(e=>e.params.request.url).filter(a=>!a.startsWith(origin+'/')&&!a.startsWith('data:')&&a!=='about:blank'))];
 report.errors.push(...events.filter(e=>e.method==='Runtime.exceptionThrown').map(e=>e.params.exceptionDetails.exception?.description||e.params.exceptionDetails.text));
 assert.deepEqual(report.network,[],'No external requests');if(report.errors.length)throw new Error(report.errors.length+' browser/QA errors; see each viewport');report.status='pass';
} catch(err){report.status='failed';report.failure=String(err.stack||err);if(lastPage?.confirmed()){try{report.visible=await lastPage.ev('document.body.innerText.slice(0,4500)');await lastPage.snap('failure')}catch{}}process.exitCode=1}
finally{
 await writeFile(join(out,'report.json'),JSON.stringify(report,null,2));if(report.status==='pass'){await mkdir(published,{recursive:true});for(const row of Object.values(report.widths)){for(const f of row.captures)await copyFile(join(out,f),join(published,f))}await copyFile(join(out,'report.json'),join(published,'report.json'))}console.log(JSON.stringify(report,null,2));
 try{await call('Browser.close')}catch{}if(child.exitCode===null){child.kill();await Promise.race([once(child,'exit'),sleep(1000)])}
 server.close();const p=await realpath(profile).catch(()=>null);if(p&&dirname(p)===tmp&&p.startsWith(join(tmp,'iggy-rust-screen-'))){await rm(p,{recursive:true,force:true,maxRetries:4,retryDelay:220}).catch(()=>{})}
}