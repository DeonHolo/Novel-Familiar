import fs from 'node:fs';
import path from 'node:path';
import {createHash} from 'node:crypto';

// Windows can report metadata-only changes. No periodic scan or rebuild is needed.
export const buildInputs=['src','index.html','boot.js','styles.css','Cargo.toml','Cargo.lock','build.rs','Build-Reader.ps1'];
export function inputKey(root) {
 const h=createHash('sha256');
 function visit(rel){
  const file=path.join(root,rel);let st;
  try{st=fs.lstatSync(file);}catch(e){if(e.code==='ENOENT'){h.update('missing:'+rel+'\0');return;}throw e;}
  if(st.isSymbolicLink())return;
  if(st.isDirectory()){for(const e of fs.readdirSync(file).sort())visit(rel+'/'+e);return;}
  if(st.isFile()){const data=fs.readFileSync(file);h.update(rel+'\0'+data.length+'\0');h.update(data);}
 }
 for(const f of buildInputs)visit(f);return h.digest('hex');
}
export function sameBundle(a,b){return a.size===b.size&&[...a].every(([k,data])=>b.get(k)?.equals(data));}
