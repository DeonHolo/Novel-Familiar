import test from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import {once} from 'node:events';
import os from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import fs from 'node:fs/promises';
import {makeReaderApi} from '../local-engine/reader-api.mjs';
import {analysisCacheKey} from '../local-engine/analysis.mjs';
import {readerAnalysisVersion,chapterCacheDir} from '../local-engine/note-cache.mjs';
import {MODEL,FINGERPRINT} from '../local-engine/provider.mjs';
const root=fileURLToPath(new URL('../',import.meta.url));

test('passive HTTP replay distinguishes grounded, empty, partial and rejected scopes and never runs inference',async t=>{
 const version=await readerAnalysisVersion(root);if(!version){t.skip('Build the project-local evidence validator first.');return}
 const data=await fs.mkdtemp(path.join(os.tmpdir(),'reader-passive-http-')),id='d'.repeat(64);
 const book={id,edition:id,title:'Synthetic test',author:'test',format:'EPUB'},c={id:'c',title:'Section',paragraphs:Array.from({length:6},(_,i)=>({id:'p'+i,text:'Test leaf '+i+'.'}))},dir=path.join(data,'books',id),target=chapterCacheDir(path.join(data,'analysis'),id,c.id);
 await fs.mkdir(dir,{recursive:true});await fs.mkdir(target,{recursive:true});
 await fs.writeFile(path.join(dir,'book.json'),JSON.stringify({...book,chapters:[c]}));await fs.writeFile(path.join(dir,'meta.json'),JSON.stringify(book));
 let api;const server=http.createServer((q,r)=>api(q,r));server.listen(0,'127.0.0.1');await once(server,'listening');const port=server.address().port,origin='http://127.0.0.1:'+port;
 api=makeReaderApi({root,port,dataRoot:data,disableGeneration:true});t.after(async()=>{server.closeAllConnections();await new Promise(r=>server.close(r));if(path.dirname(data)===os.tmpdir()&&path.basename(data).startsWith('reader-passive-http-'))await fs.rm(data,{recursive:true,force:true})});
 async function post(action,obj){const r=await fetch(origin+'/api/books/'+id+'/'+action,{method:'POST',headers:{Origin:origin,'Content-Type':'application/json'},body:JSON.stringify(obj)});return [r.status,await r.json()]}
 async function record(i,status,corrupt=false){const passages=[c.paragraphs[i]],p=passages[0],key=await analysisCacheKey({book,chapter:c,passages,model:FINGERPRINT}),rows=['complete','partial'].includes(status)?[{id:'f'+i,chapter_id:c.id,paragraph_id:p.id,quote:corrupt?'not in source':p.text}]:[];
 const row={version,edition:id,chapter_id:c.id,ids:[p.id],...(status?{coverage:status}:{}),payload:{facts:rows,model:MODEL,fingerprint:FINGERPRINT}};await fs.writeFile(path.join(target,key+'.json'),JSON.stringify(row))}
 for(const [i,s] of ['complete','empty','partial','inconclusive','complete',null].entries())await record(i,s,i===4);
 const analyze=(i,retry=false)=>post('analyze',{chapter_id:c.id,paragraph_ids:['p'+i],retry});
 for(const [i,s] of ['complete','empty','partial'].entries()){const [code,r]=await analyze(i);assert.equal(code,200);assert.equal(r.coverage_status,s);assert.equal(r.cached,true);assert.equal(r.version,version)}
 const [bad,body]=await analyze(3);assert.equal(bad,422);assert.equal(body.code,'inconclusive_note');
 for(const i of [2,3,5])assert.equal((await analyze(i,true))[0],503,'explicit retry requires an enabled model, never a fake success');
 assert.equal((await analyze(4))[0],503,'cached invented quote is not returned');
 assert.equal((await analyze(5))[1].coverage_status,'partial','legacy cache is not declared complete');
 const [ok,all]=await post('notes',{chapters:[{chapter_id:c.id,paragraph_ids:c.paragraphs.map(p=>p.id)}]});assert.equal(ok,200);assert.deepEqual(all.coverage.map(s=>s.status).sort(),['complete','empty','inconclusive','partial']);assert.equal(all.facts.length,2);assert.equal(all.fingerprint,FINGERPRINT);
 const [pruned,scope]=await post('notes',{chapters:[{chapter_id:c.id,paragraph_ids:['p1']}]});assert.equal(pruned,200);assert.deepEqual(scope.facts,[]);assert.deepEqual(scope.coverage,[{chapter_id:'c',paragraph_ids:['p1'],status:'empty'}]);
});
