import init from './pkg/iggy_reader.js';

// The browser only talks to its own loopback reader. No third-party fetches, remote
// fonts, path picks or configurable model URLs here. A request may never redirect.
let controller,modelLease;
// Keep technical API errors out of the reading experience. Never show a raw
// server exception, path, parser diagnostic or model output as an error message.
const messageFor = (path, code, raw) => {
  const adding = path.startsWith('/api/import?'), reading = path.endsWith('/analyze');
  const messages = {
    protected_file: "This file is protected and can't be added.",
    invalid_import: "Couldn't open this book. Try another EPUB or PDF.",
    importer_unavailable: "Book import isn't ready. Reopen the app and try again.",
    import_timeout: "Adding the book took too long. Try a smaller file.",
    format_mismatch: "This file doesn't match its format.",
    format: "Choose an EPUB or PDF.",
    empty_file: "This file is empty.",
    busy: "Another book is being added.",
    shelf_full: "Your library is full.",
    bad_data: "Couldn't read the saved book.",
    cancelled: "AI notes paused.",
    analysis_busy: "AI notes are already running.",
    model_busy: "Not enough free memory for AI notes. Try again later.",
    analysis_invalid: "Couldn't verify the notes against the book.",
    analysis_failed: "AI notes couldn't finish. Saved notes are unchanged.",
    scope_too_large: "Too much text to check at once. Try again later.",
    invalid_scope: "Couldn't find that part of the book. Reopen it and try again.",
    invalid_request: "Couldn't find that part of the book. Reopen it and try again.",
    wrong_host: "Open the reader on your own computer.",
    cross_origin: "Open the reader on your own computer.",
  };
  if (code === 'too_large') return adding ? "This book is too large. Try a smaller file." : "This request is too large for this version.";
  if (code === 'cannot_import') return raw?.startsWith('This file has no readable text') ? "No readable text found. Try a text-based copy." : "Couldn't open this file. Try another EPUB or PDF.";
  if (code === 'model_unavailable') {
    const reasons = {
    'Reading is ready. Local analysis is still being checked.': "You can read now. AI notes are still being tested.",
    'Local analysis is not installed.': "The AI model isn't installed.",
    'The local model is not ready yet.': "The AI model isn't ready yet.",
    'No local model is ready.': "The AI model isn't ready yet."
  };
    return Object.hasOwn(reasons, raw) ? reasons[raw] : "AI notes aren't ready yet.";
  }
  if (code === 'not_found') return adding ? "Couldn't add the book." : "Couldn't find the book.";
  return Object.hasOwn(messages, code) ? messages[code] : reading ? "Couldn't finish the AI notes. Try again." : "Couldn't complete that action. Try again.";
};
window.readerLocal = async (method, path, payload) => {
  if (!['127.0.0.1','localhost','[::1]'].includes(location.hostname) ||
      !/^\/api\/(?:books(?:\/[a-zA-Z0-9_-]+(?:\/(?:analyze|notes))?)?|model|import\?format=(?:epub|pdf))$/.test(path)) {
    throw Error('Open this reader on your own computer.');
  }
  const analyzing=path.endsWith('/analyze');
  if (analyzing) { controller?.abort(); controller=new AbortController(); }
  const options={method,cache:'no-store',mode:'same-origin',credentials:'same-origin',redirect:'error'};
  if(analyzing) {options.signal=controller.signal;modelLease??=crypto.randomUUID();}
  if(method==='POST') {
    options.headers={'Content-Type':typeof payload==='string'?'application/json':'application/octet-stream'};
    if(analyzing)options.headers['X-Reader-Lease']=modelLease;
    options.body=payload;
  }
  let r;
  try {r=await fetch(path,options);} catch(e) {
    throw Error(e?.name==='AbortError'?'AI notes paused.':"The reader didn't respond. Try again.");
  }
  if(!r.ok){
    let reason;
    try{ const j=await r.json();
      if(analyzing&&r.status===422&&['inconclusive_note','no_evidence'].includes(j.code))return JSON.stringify({facts:[],cached:false,model:j.model||'',fingerprint:j.fingerprint||'',version:j.version||'',no_evidence:true,coverage_status:'inconclusive'});
      reason=messageFor(path, j.code, typeof j.error==='string'?j.error:'');}catch{}
    throw Error(reason||messageFor(path, '', ''));
  }
  return await r.text();
};
window.readerStopAnalysis=()=>{
  const token=modelLease;modelLease=undefined;controller?.abort();controller=undefined;
  if(!token)return; // A reader-only tab makes no background requests on pause/close.
  void fetch('/api/model/release',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({token}),mode:'same-origin',credentials:'same-origin',redirect:'error',keepalive:true,cache:'no-store'}).catch(()=>{});
};
window.addEventListener('pagehide',window.readerStopAnalysis);
init().catch(() => {
  const p = document.createElement('p');
  p.textContent = "Couldn't open Novel Familiar. Reopen the app and try again.";
  document.body.append(p);
});
