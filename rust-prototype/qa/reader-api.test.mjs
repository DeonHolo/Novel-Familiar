import test from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import {once} from 'node:events';
import {mkdtemp,mkdir,writeFile,rm} from 'node:fs/promises';
import {makeReaderApi} from '../local-engine/reader-api.mjs';
const id='a'.repeat(64);
test('local-library host and origin controls, metadata, passage scope, original PDF range, error privacy',async t=>{
 const root=await mkdtemp(path.join(os.tmpdir(),'reader-api-test-')),bookDir=path.join(root,'data','books',id);
 await mkdir(bookDir,{recursive:true});
 const meta={id,edition:id,title:'My original test volume',author:'Reader QA',format:'PDF',cover:'',chapter_count:1,source_url:'/api/books/'+id+'/source'};
 const book={...meta,chapters:[{id:'p1',title:'Page 1',paragraphs:[{id:'a',text:'Ivy crossed the stream.'}]}],warnings:[]};
 await writeFile(path.join(bookDir,'meta.json'),JSON.stringify(meta));await writeFile(path.join(bookDir,'book.json'),JSON.stringify(book));await writeFile(path.join(bookDir,'source.pdf'),'%PDF-1.7 local QA bytes');
 let api;const server=http.createServer((req,res)=>api(req,res));server.listen(0,'127.0.0.1');await once(server,'listening');
 const port=server.address().port,origin='http://127.0.0.1:'+port,base='/api/books/'+id;
 api=makeReaderApi({root,port,dataRoot:path.join(root,'data')});
 t.after(async()=>{server.closeAllConnections();server.close();await once(server,'close');if(path.dirname(root)===os.tmpdir()&&path.basename(root).startsWith('reader-api-test-'))await rm(root,{recursive:true,force:true})});
 async function request(url,method='GET',headers={},body=undefined){
  return await new Promise((resolve,reject)=>{const req=http.request(origin+url,{method,headers},res=>{const chunks=[];res.on('data',b=>chunks.push(b));res.on('end',()=>resolve({status:res.statusCode,headers:res.headers,body:Buffer.concat(chunks).toString()}))});req.on('error',reject);req.end(body)});
 }
 const list=await request('/api/books');assert.equal(list.status,200);assert.equal(JSON.parse(list.body).books.length,1);assert.equal(list.body.includes('stream.'),false);
 assert.equal((await request(base)).status,200);assert.equal((await request(base,'HEAD')).body,'');
 assert.equal((await request('/api/books','GET',{Host:'other.invalid:'+port})).status,403);
 assert.equal((await request('/api/books','GET',{'Sec-Fetch-Site':'cross-site'})).status,403);
 assert.equal((await request('/api/books','GET',{Origin:'http://else.invalid'})).status,403);
 for(const o of [undefined,'null','http://else.invalid'])assert.equal((await request('/api/import?format=pdf','POST',{'Content-Type':'application/octet-stream',...(o?{Origin:o}:{})},'x')).status,403);
 assert.equal((await request('/api/import?format=txt','POST',{Origin:origin,'Content-Type':'application/octet-stream'},'x')).status,415);
 assert.equal((await request('/api/import?format=pdf','POST',{Origin:origin,'Content-Type':'text/plain'},'x')).status,415);
 assert.equal((await request('/api/import?format=pdf','POST',{Origin:origin,'Content-Type':'application/octet-stream'},'')).status,422);
 assert.equal((await request('/api/books/..%2fprivate-document')).status,404);
 assert.equal((await request('/api/books/'+('0'.repeat(64)))).status,404);
 let pdf=await request(base+'/source','GET',{Range:'bytes=0-4'});assert.equal(pdf.status,206);assert.equal(pdf.body,'%PDF-');assert.match(pdf.headers['content-range'],/^bytes 0-4\//);
 assert.equal((await request(base+'/source','GET',{Range:'bytes=999-1000'})).status,416);
 for(const q of [{}, {chapter_id:'p1',paragraph_ids:['missing']},{chapter_id:'p1',paragraph_ids:['a','a']},{chapter_id:'not-a-chapter',paragraph_ids:['a']}]){
  const rejected=await request(base+'/analyze','POST',{Origin:origin,'Content-Type':'application/json'},JSON.stringify(q));assert.equal(rejected.status,400);assert(!rejected.body.includes('stream.'));
 }
 assert.deepEqual(Object.keys(JSON.parse((await request('/api/books/not-an-id')).body)).sort(),['code','error']);
});
