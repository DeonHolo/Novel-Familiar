import test from 'node:test';
import assert from 'node:assert/strict';
import os from 'node:os';
import fs from 'node:fs/promises';
import path from 'node:path';
import {chapterCacheDir,readScopedNotes} from '../local-engine/note-cache.mjs';
test('read-only note hydration never invokes inference and filters the original scope, edition, fingerprint, proof and version',async t=>{
 const root=await fs.mkdtemp(path.join(os.tmpdir(),'reader-notes-check-'));
 t.after(async()=>{if(path.dirname(root)===os.tmpdir()&&path.basename(root).startsWith('reader-notes-check-'))await fs.rm(root,{recursive:true,force:true})});
 const id='b'.repeat(64),book={id,edition:id,chapters:[{id:'c1',paragraphs:[{id:'p1',text:'Eve is the librarian.'},{id:'p2',text:'It is dark.'}]}]};
 const d=chapterCacheDir(root,id,'c1');await fs.mkdir(d,{recursive:true});
 const fact={id:'f1',kind:'character',profile:'identity',subject:'Eve',text:'Eve is the librarian.',quote:'Eve is the librarian.',chapter_id:'c1',paragraph_id:'p1'};
 const rec={version:'valid',edition:id,chapter_id:'c1',ids:['p1','p2'],payload:{fingerprint:'model-A',facts:[fact]}};
 await fs.writeFile(path.join(d,'1'.repeat(64)+'.json'),JSON.stringify(rec));
 await fs.writeFile(path.join(d,'2'.repeat(64)+'.json'),JSON.stringify({...rec,payload:{fingerprint:'model-A',facts:[{...fact,id:'bad1',quote:'invented'}]}}));
 await fs.writeFile(path.join(d,'3'.repeat(64)+'.json'),JSON.stringify({...rec,edition:'other',payload:{fingerprint:'model-A',facts:[{...fact,id:'bad2'}]}}));
 const get=(ids,opt={})=>readScopedNotes({book,id,cache:root,model:'local',fingerprint:'model-A',version:'valid',request:{chapters:[{chapter_id:'c1',paragraph_ids:ids}]},...opt});
 assert.deepEqual((await get(['p1','p2'])).facts,[{...fact,required_paragraph_ids:['p1','p2']}]);
 assert.deepEqual((await get(['p1'])).facts,[]);assert.deepEqual((await get(['p2'])).facts,[]);
 assert.deepEqual((await get(['p1','p2'],{fingerprint:'model-B'})).facts,[]);
 assert.deepEqual((await get(['p1','p2'],{version:'invalid'})).facts,[]);
 await assert.rejects(get(['wrong']),e=>e.status===400);await assert.rejects(get(['p1','p1']),e=>e.status===400);
});

test('completed-empty, incomplete summary and inconclusive evidence are distinct; no scope or model crossover',async t=>{
 const root=await fs.mkdtemp(path.join(os.tmpdir(),'reader-coverage-'));t.after(()=>fs.rm(root,{recursive:true,force:true}));
 const id='a'.repeat(64),book={id,edition:id,chapters:[{id:'c',paragraphs:[{id:'p1',text:'A.'},{id:'p2',text:'B.'}]}]};
 const dir=chapterCacheDir(root,id,'c');await fs.mkdir(dir,{recursive:true});const rec={version:'v1',edition:id,chapter_id:'c',ids:['p1','p2'],payload:{fingerprint:'m1',facts:[]}};
 for(const [i,status] of ['empty','partial','inconclusive'].entries())await fs.writeFile(path.join(dir,String(i+1).repeat(64)+'.json'),JSON.stringify({...rec,coverage:status}));
 await fs.writeFile(path.join(dir,'4'.repeat(64)+'.json'),JSON.stringify({...rec,coverage:'complete',payload:{fingerprint:'m1',facts:[{id:'x',chapter_id:'c',paragraph_id:'p2',quote:'invented'}]}}));
 const get=(ids,x={})=>readScopedNotes({id,book,cache:root,model:'local',fingerprint:'m1',version:'v1',request:{chapters:[{chapter_id:'c',paragraph_ids:ids}]},...x});
 assert.deepEqual((await get(['p1','p2'])).coverage.map(r=>r.status).sort(),['empty','inconclusive','partial']);
 for(const result of [await get(['p1']),await get(['p1','p2'],{fingerprint:'m2'}),await get(['p1','p2'],{version:'v2'})])assert.deepEqual(result.coverage,[]);
});
