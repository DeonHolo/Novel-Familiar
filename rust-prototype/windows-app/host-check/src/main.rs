// Independent check of the exact app's Rust process manager, no Tauri dependency.
// Disposable data. No import, inference, user shelf, browser UI or machine changes.
#[path="../../src/host.rs"]
mod host;
use std::{net::{SocketAddr,TcpListener,TcpStream},fs,thread,time::{Duration,Instant},io::{Write,Read}};
fn health(port:u16)->bool {
    let addr=SocketAddr::from(([127,0,0,1],port));
    let Ok(mut s)=TcpStream::connect_timeout(&addr,Duration::from_millis(500))else{return false};
    let _=s.set_read_timeout(Some(Duration::from_secs(3)));
    let _=write!(s,"GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    let mut b=Vec::new();s.take(16384).read_to_end(&mut b).is_ok() && b.starts_with(b"HTTP/1.1 200 ")
}
fn run()->Result<(),String> {
    let root=host::root_dir()?;let dir=root.join(".qa-private").join(format!("desktop-host-check-{}",std::process::id()));
    fs::create_dir_all(&dir).map_err(|_|"Cannot create disposable host QA store.")?;
    let addr=SocketAddr::from(([127,0,0,1],host::PORT));
    let occupied=TcpListener::bind(addr).map_err(|_|"Desktop port already occupied; no checks touched that process.")?;
    let preview=health(8788);
    assert!(host::own_host(&root,&dir).is_err());drop(occupied);
    let (job,mut child)=host::own_host(&root,&dir)?;
    let pid=child.id();
    assert!(host::listener(pid));assert!(health(host::PORT));assert!(!host::listener(std::process::id()));
    assert!(host::own_host(&root,&dir).is_err());assert!(host::listener(pid));
    println!("PID/instance health, occupied port refusal, and untouched pre-existing application: pass.");
    drop(job);let until=Instant::now()+Duration::from_secs(15);
    while Instant::now()<until {
        if child.try_wait().map_err(|_|"Cannot inspect the owned child.")?.is_some() && !host::listener(pid) && TcpListener::bind(addr).is_ok(){
            if preview {assert!(health(8788));}
            println!("Owned host terminated, 8789 freed, 8788 unchanged: pass.");
            return Ok(())
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err("Owned host did not terminate in time.".into())
}
fn main(){if let Err(e)=run(){eprintln!("{e}");std::process::exit(1)}}