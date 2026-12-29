import http from 'node:http';
import {inputKey,buildInputs,sameBundle} from './local-engine/watch-identity.mjs';
import {makeReaderApi} from './local-engine/reader-api.mjs';
import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {spawn} from 'node:child_process';
const root=path.dirname(fileURLToPath(import.meta.url)), dist=path.join(root,'dist');
const port=Number(process.env.READER_PORT||8788),packaged=process.env.READER_NO_WATCH==='1';
const clients=new Set();
const watchers=[];
const types={'.html':'text/html; charset=utf-8','.js':'text/javascript; charset=utf-8','.css':'text/css; charset=utf-8','.svg':'image/svg+xml','.wasm':'application/wasm','.png':'image/png','.jpg':'image/jpeg','.jpeg':'image/jpeg','.webp':'image/webp'};
const client=`const s=new EventSource('/__changes');let first; s.onmessage=e=>{if(first&&first!==e.data)location.reload();else first=e.data;};`;
let revision=Date.now(), snapshot=new Map(), building=false, queued=false, timer,attemptedKey;
// Packaged assets are immutable between app launches. Keep their approved paths
// only, never a second in-memory copy of the WASM or a dev EventSource.
function listPackaged(){
 const assets=new Map(),base=fs.realpathSync(dist);
 function visit(dir,rel=''){for(const e of fs.readdirSync(dir,{withFileTypes:true})){
  if(e.isSymbolicLink())continue;const f=path.join(dir,e.name),r=rel+'/'+e.name;
  if(e.isDirectory())visit(f,r);else if(e.isFile()&&types[path.extname(e.name)])assets.set(r,f);
 }}
 visit(base);if(!assets.has('/pkg/iggy_reader_bg.wasm')||!assets.has('/index.html'))throw new Error('Missing compiled app');
 assets.set('/',assets.get('/index.html'));return assets;
}
async function serveFile(key,req,res){
 const file=snapshot.get(key);if(!file){res.writeHead(404).end();return}
 let fd;try{
  if(await fs.promises.realpath(file)!==file)throw new Error('Unexpected asset location');
  fd=await fs.promises.open(file,'r');const info=await fd.stat();if(!info.isFile())throw new Error('Not an asset');
  if(res.destroyed){await fd.close();return;}
  res.writeHead(200,{'Content-Type':key==='/'?types['.html']:types[path.extname(key)]||'application/octet-stream','Content-Length':info.size,'Cache-Control':'no-store','X-Content-Type-Options':'nosniff','Cross-Origin-Resource-Policy':'same-origin'});
  if(req.method==='HEAD'){await fd.close();res.end();return}
  const stream=fd.createReadStream();fd=undefined;res.once('close',()=>stream.destroy());stream.on('error',()=>res.destroy());stream.pipe(res);
 }catch{if(fd)await fd.close().catch(()=>{});if(!res.headersSent)res.writeHead(404).end();else res.destroy();}
}
function load() {
  const next=new Map();
  const visit=(dir,rel='')=>{for(const e of fs.readdirSync(dir,{withFileTypes:true})) {
    const p=path.join(dir,e.name), r=rel+'/'+e.name;
    if(e.isDirectory())visit(p,r);else if(e.isFile()&&types[path.extname(e.name)])next.set(r,fs.readFileSync(p));
  }};
  visit(dist);
  if(!next.get('/pkg/iggy_reader_bg.wasm') || !next.get('/index.html'))throw new Error('Missing compiled app');
  next.set('/index.html',Buffer.from(next.get('/index.html').toString('utf8').replace('</body>','<script type="module" src="/__watch.js"></script></body>')));
  next.set('/__watch.js',Buffer.from(client)); next.set('/',next.get('/index.html'));
  if(sameBundle(snapshot,next))return false;
  snapshot=next;revision++;
  for(const r of clients)r.write('data: '+revision+'\n\n');return true;
}
function build() {
  if(building){queued=true;return;}
  try{const key=inputKey(root);if(key===attemptedKey)return;attemptedKey=key;}catch{console.error('Could not read the latest sources; retaining current build.');return;}
  building=true;
  console.log('Building saved changes…');
  const proc=spawn('powershell.exe',['-NoProfile','-ExecutionPolicy','Bypass','-File',path.join(root,'Build-Reader.ps1')],{cwd:root,stdio:'inherit',windowsHide:true});
  proc.on('error',e=>console.error(e.message));
  proc.on('close',code=>{building=false;if(code===0){try{if(load())console.log('Live revision '+revision);else console.log('No visible changes.');}catch(e){console.error(e.message);}}else console.error('Build failed; keeping last successful preview.');
    if(queued){queued=false;setTimeout(build,300);}
  });
}
function schedule(){clearTimeout(timer);timer=setTimeout(build,400);}
const api=makeReaderApi({root,port,dataRoot:process.env.READER_TEST_STORE || process.env.READER_DATA_DIR || undefined});
const server=http.createServer((req,res)=>{
  if((req.url||'').startsWith('/api/')){void api(req,res);return;}
  if(!['127.0.0.1:'+port,'localhost:'+port].includes(req.headers.host)||!['GET','HEAD'].includes(req.method)){res.writeHead(403).end();return;}
  const key=req.url.split('?')[0];
  if(packaged){void serveFile(key,req,res);return;}
  if(key==='/__changes'){res.writeHead(200,{'Content-Type':'text/event-stream','Cache-Control':'no-store','Connection':'keep-alive'});res.write('data: '+revision+'\n\n');clients.add(res);req.on('close',()=>clients.delete(res));return;}
  if(!snapshot.has(key)){res.writeHead(404).end();return;}
  res.writeHead(200,{'Content-Type':key==='/'?types['.html']:types[path.extname(key)]||'application/octet-stream','Cache-Control':'no-store','X-Content-Type-Options':'nosniff'});
  res.end(req.method==='HEAD'?undefined:snapshot.get(key));
});
server.on('error',e=>{console.error(e.message);process.exit(1);});
try{if(packaged)snapshot=listPackaged();else load();}catch{console.error('Run Build-Reader.ps1 once before starting the preview.');process.exit(1);}
server.listen(port,'127.0.0.1',()=>{
  console.log((packaged?'Serving local reader: ':'Watching local reader: ')+'http://127.0.0.1:'+port+'/');
  if(packaged)return;
  attemptedKey=inputKey(root);
  // Watch the containing directory once (filtered) instead of individual file
  // handles, which can emit Windows changes for compiler file access.
  watchers.push(fs.watch(root,(_event,name)=>{if(!name||buildInputs.includes(name.toString()))schedule();}));
  watchers.push(fs.watch(path.join(root,'src'),{recursive:true},schedule));
});
process.on('SIGINT',()=>{for(const w of watchers)w.close(); for(const r of clients)r.end(); server.close(()=>process.exit(0));});
