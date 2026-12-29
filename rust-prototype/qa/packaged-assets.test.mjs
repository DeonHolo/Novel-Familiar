import test from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import net from 'node:net';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {spawn} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import {once} from 'node:events';
import {createHash} from 'node:crypto';
const root=fileURLToPath(new URL('../',import.meta.url)),hash=b=>createHash('sha256').update(b).digest('hex');
test('packaged host streams exact compiled bytes; no development watch script or open EventSource',async t=>{
 const rels=['index.html','boot.js','styles.css','pkg/iggy_reader.js','pkg/iggy_reader_bg.wasm'];
 for(const rel of rels){try{await fs.access(path.join(root,'dist',rel))}catch{t.skip('Build the production frontend first.');return}}
 const tmp=await fs.mkdtemp(path.join(os.tmpdir(),'reader-package-http-')),probe=net.createServer();
 probe.listen(0,'127.0.0.1');await once(probe,'listening');const port=probe.address().port;await new Promise(r=>probe.close(r));
 const child=spawn(process.execPath,['watch.mjs'],{cwd:root,env:{...process.env,READER_PORT:String(port),READER_NO_WATCH:'1',READER_REVIEW_GATE:'1',READER_TEST_STORE:'',READER_DATA_DIR:tmp},shell:false,windowsHide:true,stdio:'ignore'});
 const exited=once(child,'exit');t.after(async()=>{if(child.exitCode===null&&child.signalCode===null)child.kill();await exited;if(path.dirname(tmp)===os.tmpdir()&&path.basename(tmp).startsWith('reader-package-http-'))await fs.rm(tmp,{recursive:true,force:true})});
 const origin='http://127.0.0.1:'+port;let ok=false;
 for(let i=0;i<60;i++){try{ok=(await fetch(origin+'/api/health',{signal:AbortSignal.timeout(1000)})).ok;if(ok)break}catch{}if(child.exitCode!==null)break;await new Promise(r=>setTimeout(r,75))}
 assert(ok,'isolated packaged app started');assert.deepEqual(await (await fetch(origin+'/api/books')).json(),{books:[]});
 for(const rel of rels){
  const bytes=await fs.readFile(path.join(root,'dist',rel)),url=origin+'/'+rel,r=await fetch(url),body=Buffer.from(await r.arrayBuffer());
  assert.equal(r.status,200);assert.equal(Number(r.headers.get('content-length')),bytes.length);assert.equal(hash(body),hash(bytes),rel);
  const head=await fetch(url,{method:'HEAD'});assert.equal(head.status,200);assert.equal(Number(head.headers.get('content-length')),bytes.length);assert.equal((await head.arrayBuffer()).byteLength,0)
 }
 const html=await (await fetch(origin+'/')).text();assert.doesNotMatch(html,/__watch|__changes/);
 for(const u of ['/__watch.js','/__changes','/private-review'])assert.equal((await fetch(origin+u,{signal:AbortSignal.timeout(700)})).status,404);
 const denied=await new Promise((resolve,reject)=>{http.get(origin+'/',{headers:{host:'unrelated.invalid:'+port}},r=>{r.resume();resolve(r.statusCode)}).on('error',reject)});assert.equal(denied,403);
 assert.equal((await fetch(origin+'/',{method:'POST'})).status,403);
});
