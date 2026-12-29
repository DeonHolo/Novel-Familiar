import test from 'node:test';
import assert from 'node:assert/strict';
import {inferLocal,localModelStatus,stopLocalModel,localResourcePlan,MODEL,FINGERPRINT} from '../local-engine/provider.mjs';
const messages=[{role:'user',content:'Return a supported selection.'}];
const schema={type:'object',properties:{facts:{type:'array'}},required:['facts']};
test('status is passive and model identity pinned', async()=>{
 const s=await localModelStatus();
 assert.equal(s.model,MODEL);assert.equal(s.fingerprint,FINGERPRINT);
 assert.equal(typeof s.available,'boolean');assert.equal(s.running,false);
});
test('reject unsupported input before startup',async()=>{
 for(const args of [{messages:[],schema},{messages:[{role:'tool',content:'unused'}],schema},{messages:[{role:'user',content:'x'.repeat(24001)}],schema},{messages,schema,maxTokens:0},{messages,schema,maxTokens:1801}])await assert.rejects(inferLocal(args),e=>e.code==='invalid_model_request'||e.code==='invalid_token_limit');
 assert.equal((await localModelStatus()).running,false);
});
test('pre-cancelled requests do not load weights',async()=>{
 await assert.rejects(inferLocal({messages,schema,signal:AbortSignal.abort()}),e=>e.code==='model_cancelled');
 assert.equal((await localModelStatus()).running,false);
 await stopLocalModel();
});
test('observed busy-PC 12B run is declined before loading; smaller model has a bounded GPU budget',()=>{
 assert.deepEqual(localResourcePlan(8950,4130,'12b'),{allowed:false,reason:'insufficient_free_memory'});
 assert.deepEqual(localResourcePlan(14700,4130,'12b'),{allowed:false,reason:'insufficient_gpu_memory'});
 const small=localResourcePlan(7765,4130,'e2b');assert.equal(small.allowed,true);assert.ok(small.layers>0&&small.layers<35);
 assert.equal(localResourcePlan(6200,12000,'e2b').allowed,false);
 assert.deepEqual(localResourcePlan(7950,4130,'e2b',8500),{allowed:false,reason:'insufficient_free_memory'});
});
test('explicit release cancels pre-start request and resolves only after its job is idle',async()=>{
 let captured;const job=inferLocal({messages:[{role:'user',content:'Unit test; do not start inference.'}],schema:{type:'object'}}).catch(e=>{captured=e.code});
 await stopLocalModel();await job;assert.equal(captured,'model_cancelled');const status=await localModelStatus();assert.equal(status.running,false);assert.notEqual(status.busy,true);
});
test('opt-in E4B refuses low physical memory or GPU and caps partial offload',()=>{
 assert.deepEqual(localResourcePlan(9100,5000,'e4b'),{allowed:false,reason:'insufficient_free_memory'});
 assert.deepEqual(localResourcePlan(10000,4010,'e4b'),{allowed:false,reason:'insufficient_gpu_memory'});
 assert.deepEqual(localResourcePlan(9500,4096,'e4b'),{allowed:true,layers:8});
 assert.deepEqual(localResourcePlan(9500,4096,'e4b',0,4608),{allowed:false,reason:'insufficient_gpu_memory'});
});
