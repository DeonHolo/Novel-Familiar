use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    ptr, thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
    },
    System::{
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        },
        Threading::CREATE_NO_WINDOW,
    },
    UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
};

pub(crate) const PORT: u16 = 8789;
pub(crate) const ORIGIN: &str = "http://127.0.0.1:8789/";
pub(crate) type Result<T> = std::result::Result<T, String>;
pub(crate) fn message(s: &str) {
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
    unsafe {
        MessageBoxW(
            ptr::null_mut(),
            wide(s).as_ptr(),
            wide("Novel Familiar").as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}
pub(crate) struct Job(HANDLE);
impl Job {
    fn new() -> Result<Self> {
        let h = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if h.is_null() {
            return Err("Could not create the private reader process group.".into());
        }
        let job = Self(h);
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = unsafe {
            SetInformationJobObject(
                h,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of_val(&limits) as u32,
            )
        };
        if ok == 0 {
            return Err(
                "Could not enable automatic shutdown for the private reader engine.".into(),
            );
        }
        Ok(job)
    }
    fn attach(&self, child: &Child) -> bool {
        unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle() as HANDLE) != 0 }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
// A dedicated port is only accepted if the Windows kernel identifies the
// listener as our exact child PID, not some unrelated loopback application.
pub(crate) fn listener(pid: u32) -> bool {
    let mut n = 0u32;
    unsafe {
        GetExtendedTcpTable(
            ptr::null_mut(),
            &mut n,
            0,
            2,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        );
    }
    if !(4..=4 * 1024 * 1024).contains(&n) {
        return false;
    }
    let mut data = vec![0u32; (n as usize).div_ceil(4)];
    if unsafe {
        GetExtendedTcpTable(
            data.as_mut_ptr().cast(),
            &mut n,
            0,
            2,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        )
    } != 0
    {
        return false;
    }
    let count = data[0] as usize;
    let item = std::mem::size_of::<MIB_TCPROW_OWNER_PID>();
    if count
        .checked_mul(item)
        .and_then(|v| v.checked_add(4))
        .is_none_or(|v| v > n as usize)
    {
        return false;
    }
    let rows = unsafe {
        std::slice::from_raw_parts(data.as_ptr().add(1).cast::<MIB_TCPROW_OWNER_PID>(), count)
    };
    rows.iter().any(|r| {
        u16::from_be(r.dwLocalPort as u16) == PORT
            && r.dwLocalAddr == u32::from_ne_bytes([127, 0, 0, 1])
            && r.dwOwningPid == pid
    })
}
fn runtime(root: &Path) -> bool {
    root.join("watch.mjs").is_file()
        && root.join("local-engine/reader-api.mjs").is_file()
        && root.join("dist/index.html").is_file()
        && root.join("dist/pkg/iggy_reader_bg.wasm").is_file()
        && root.join("target/release/reader-import.exe").is_file()
}
fn canonical_root(root: impl AsRef<Path>) -> Result<PathBuf> {
    let root = fs::canonicalize(root).map_err(|_| "Cannot resolve local reader runtime.")?;
    let text = root
        .to_str()
        .ok_or("Reader folder must have a valid local Windows path.")?;
    let path = text.strip_prefix(r"\\?\").unwrap_or(text);
    if path.as_bytes().get(1) != Some(&b':') {
        return Err("The desktop runtime must be on a local Windows drive.".into());
    }
    Ok(PathBuf::from(path))
}
pub(crate) fn root_dir() -> Result<PathBuf> {
    let exe = env::current_exe().map_err(|_| "Cannot locate the desktop app.")?;
    let exe_dir = exe
        .parent()
        .ok_or("Cannot locate the desktop app folder.")?;
    let portable = exe_dir.join("reader");
    if runtime(&portable) {
        return canonical_root(portable);
    }
    if let Some(p) = env::var_os("READER_DESKTOP_ROOT")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && runtime(p))
    {
        return canonical_root(p);
    }
    for p in exe_dir.ancestors().take(8) {
        if runtime(p) {
            return canonical_root(p);
        }
    }
    Err("Reader components are not present. Run Build-Desktop.ps1 first, then Start-Reading-Room.cmd, or use a complete portable archive.".into())
}
fn normalized(root: &Path) -> String {
    let s = root.to_string_lossy();
    s.trim_start_matches(r"\\?\")
        .replace('\\', "/")
        .to_lowercase()
}
fn node(root: &Path) -> Result<PathBuf> {
    let p = root.join(".tools/node/node.exe");
    if p.is_file() {
        return Ok(p);
    }
    if let Some(p) = env::var_os("READER_DESKTOP_NODE")
        .map(PathBuf::from)
        .filter(|p| {
            p.is_absolute()
                && p.is_file()
                && p.file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("node.exe"))
        })
    {
        return Ok(p);
    }
    if let Some(path) = env::var_os("PATH") {
        for d in env::split_paths(&path) {
            let p = d.join("node.exe");
            if p.is_absolute() && p.is_file() {
                return Ok(p);
            }
        }
    }
    Err("The local Node runtime is missing. Supply the packaged runtime or install Node.js, then try again.".into())
}
fn socket() -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], PORT))
}
fn health(id: &str, instance: &str) -> bool {
    let Ok(mut s) = TcpStream::connect_timeout(&socket(), Duration::from_millis(500)) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
    if write!(
        s,
        "GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nConnection: close\r\n\r\n"
    )
    .is_err()
    {
        return false;
    }
    let mut bytes = Vec::new();
    if s.take(16384).read_to_end(&mut bytes).is_err() {
        return false;
    }
    let Some(split) = bytes.windows(4).position(|p| p == b"\r\n\r\n") else {
        return false;
    };
    if !bytes.starts_with(b"HTTP/1.1 200 ") {
        return false;
    }
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes[split + 4..]) else {
        return false;
    };
    v.get("service").and_then(|x| x.as_str()) == Some("iggy-reader-local")
        && v.get("schema").and_then(|x| x.as_u64()) == Some(1)
        && v.get("worktree_id").and_then(|x| x.as_str()) == Some(id)
        && v.get("instance_id").and_then(|x| x.as_str()) == Some(instance)
}
pub(crate) fn own_host(root: &Path, storage: &Path) -> Result<(Job, Child)> {
    // Check free first; do not reuse or terminate a preexisting application.
    let available=TcpListener::bind(socket()).map_err(|_|"Novel Familiar's desktop port is already occupied. Close the other Novel Familiar window before launching another.")?;
    drop(available);
    let job = Job::new()?;
    let id = format!("{:x}", Sha256::digest(normalized(root).as_bytes()));
    let instance = format!(
        "{:x}-{:x}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        std::process::id()
    );
    let dev_worktree = root.parent().is_some_and(|p| p.join(".git").exists());
    let selected_model_dir = if dev_worktree {
        env::var_os("READER_INFERENCE_DIR").map(PathBuf::from).map(|p| {
            if !p.is_absolute() || !p.is_dir(){return Err("The development model location must be an existing absolute local drive directory.".into())}
            canonical_root(p)
        }).transpose()?
    } else {
        None
    };
    let model_dir = if let Some(p) = selected_model_dir {
        p
    } else if dev_worktree && root.join(".tools/inference").is_dir() {
        root.join(".tools/inference")
    } else {
        storage
            .parent()
            .ok_or("Cannot locate the model data folder.")?
            .join("inference")
    };
    let mut child = Command::new(node(root)?)
        .arg(root.join("watch.mjs"))
        .current_dir(root)
        .env("READER_PORT", PORT.to_string())
        .env("READER_NO_WATCH", "1")
        .env("READER_INSTANCE_ID", &instance)
        .env("READER_DATA_DIR", storage)
        .env("READER_INFERENCE_DIR", &model_dir)
        .env("READER_REVIEW_GATE", "1")
        .env_remove("READER_TEST_STORE")
        .env_remove("NODE_OPTIONS")
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Could not start the local reader engine.")?;
    if !job.attach(&child) {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Could not isolate the reader process. Nothing will be left running.".into());
    }
    let until = Instant::now() + Duration::from_secs(25);
    while Instant::now() < until {
        if child.try_wait().ok().flatten().is_some() {
            return Err("The local reader engine exited while starting. Check the desktop runtime and occupied port.".into());
        }
        if listener(child.id()) && health(&id, &instance) && listener(child.id()) {
            return Ok((job, child));
        }
        thread::sleep(Duration::from_millis(180));
    }
    Err("The desktop engine didn't identify itself in time. Reader processes started by this attempt were closed.".into())
}
