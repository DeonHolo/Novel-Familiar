use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
mod epub;

type Result<T> = std::result::Result<T, &'static str>;
const M: usize = 1024 * 1024;
const MAX_INPUT: usize = 40 * M;
const MAX_TEXT: usize = 24 * M;
const MAX_OUTPUT: usize = 64 * M;
#[derive(Serialize)]
struct Book {
    schema: u8,
    importer_revision: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_chapter_id: Option<String>,
    id: String,
    edition: String,
    title: String,
    author: String,
    format: String,
    cover: String,
    chapters: Vec<Chapter>,
    warnings: Vec<String>,
}
#[derive(Serialize)]
struct Chapter {
    id: String,
    title: String,
    role: &'static str,
    paragraphs: Vec<Paragraph>,
}
#[derive(Serialize)]
struct Paragraph {
    id: String,
    text: String,
}
fn clean(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}
fn label(s: &str) -> String {
    clean(s).chars().take(400).collect()
}
fn paragraphs(items: Vec<String>) -> Vec<Paragraph> {
    items
        .into_iter()
        .filter(|s| !s.is_empty())
        .enumerate()
        .map(|(i, text)| Paragraph {
            id: format!("p{:05}", i + 1),
            text,
        })
        .collect()
}
fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
#[derive(Deserialize)]
struct Pdf {
    title: String,
    author: String,
    pages: Vec<PdfPage>,
    warning: Vec<String>,
}
#[derive(Deserialize)]
struct PdfPage {
    label: String,
    paragraphs: Vec<String>,
}
fn python_candidates() -> Vec<PathBuf> {
    let mut v = vec![];
    if let Some(p) = env::var_os("READER_PDF_PYTHON") {
        v.push(PathBuf::from(p));
        return v;
    }
    if let Ok(exe) = env::current_exe() {
        for parent in exe.ancestors().take(5) {
            let p = parent.join(".tools/pdf-python/Scripts/python.exe");
            if p.is_file() {
                v.push(p);
                break;
            }
        }
    }
    if let Some(path) = env::var_os("PATH") {
        for dir in env::split_paths(&path) {
            for base in dir.ancestors().take(5) {
                if base
                    .file_name()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| x.starts_with("OpenAI.CodexPrimaryRuntime."))
                {
                    let p = base.join("dependencies/python/python.exe");
                    if p.is_file() && !v.contains(&p) {
                        v.push(p)
                    }
                    break;
                }
            }
        }
    }
    v.push(PathBuf::from(if cfg!(windows) {
        "python.exe"
    } else {
        "python3"
    }));
    v
}
fn pdf(source: &[u8], b: &mut Book) -> Result<()> {
    let mut result = None;
    for py in python_candidates() {
        let child = Command::new(py)
            .arg("-I")
            .arg("-X")
            .arg("utf8")
            .arg("-c")
            .arg(include_str!("../pdf_text.py"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { continue };
        // Process the very bytes hashed above, even if the selected file changes mid-import.
        if let Some(mut input) = child.stdin.take() {
            let _ = input.write_all(source);
        }
        let mut out = vec![];
        let r = child
            .stdout
            .take()
            .ok_or("PDF reader unavailable")?
            .take((MAX_OUTPUT + 1) as u64)
            .read_to_end(&mut out);
        if r.is_err() || out.len() > MAX_OUTPUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err("PDF text exceeds the safe import limit.");
        }
        let status = child.wait().map_err(|_| "Local PDF helper failed.")?;
        match status.code() {
            Some(0) => {
                result = Some(out);
                break;
            }
            Some(80) => continue,
            Some(81) => return Err("Password-protected PDFs are not supported."),
            Some(82) => return Err("PDF exceeds the text or page limit."),
            Some(83) => return Err("This PDF has no readable text layer; OCR is not included."),
            _ => return Err("Local PDF text extraction failed; the PDF may be malformed."),
        }
    }
    let buf=result.ok_or("No local pypdf installation was found. Set READER_PDF_PYTHON to a Python installation with pypdf.")?;
    let p: Pdf = serde_json::from_slice(&buf).map_err(|_| "Invalid local PDF-reader response.")?;
    if !p.title.trim().is_empty() {
        b.title = label(&p.title)
    }
    b.author = label(&p.author);
    b.warnings = p.warning;
    b.chapters = p
        .pages
        .into_iter()
        .enumerate()
        .map(|(i, page)| Chapter {
            id: format!("page-{:05}", i + 1),
            title: label(&page.label),
            role: "page",
            paragraphs: paragraphs(page.paragraphs),
        })
        .collect();
    Ok(())
}
fn import(format: &str, path: &Path, display_filename: Option<&str>) -> Result<Book> {
    let file = fs::File::open(path).map_err(|_| "Cannot read the selected file.")?;
    let meta = file
        .metadata()
        .map_err(|_| "Cannot read the selected file.")?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_INPUT as u64 {
        return Err("Only nonempty regular files up to 40 MiB can be imported.");
    }
    let mut buf = Vec::new();
    file.take((MAX_INPUT + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|_| "Cannot read the selected file.")?;
    if buf.len() > MAX_INPUT {
        return Err("Source exceeds 40 MiB.");
    }
    let digest = hash(&buf);
    let fallback = display_filename
        .and_then(|s| Path::new(s).file_stem())
        .and_then(|s| s.to_str())
        .map(label)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Untitled book".into());
    let mut b = Book {
        schema: 1,
        importer_revision: 2,
        start_chapter_id: None,
        id: digest.clone(),
        edition: digest,
        title: fallback,
        author: String::new(),
        format: format.to_ascii_uppercase(),
        cover: String::new(),
        chapters: vec![],
        warnings: vec![],
    };
    match format.to_ascii_lowercase().as_str() {
        "epub" => epub::read(&buf, &mut b)?,
        "pdf" => {
            if !buf.starts_with(b"%PDF-") {
                return Err("Selected file is not a PDF.");
            }
            pdf(&buf, &mut b)?
        }
        _ => return Err("Select a DRM-free EPUB or PDF."),
    };
    let count: usize = b.chapters.iter().map(|c| c.paragraphs.len()).sum();
    if count == 0 {
        return Err("No readable text was found.");
    }
    if count > 275_000
        || b.chapters
            .iter()
            .flat_map(|c| &c.paragraphs)
            .map(|p| p.text.len())
            .sum::<usize>()
            > MAX_TEXT
    {
        return Err("Book text exceeds the local import limit.");
    }
    Ok(b)
}
fn run() -> Result<()> {
    let mut a = env::args_os().skip(1);
    let format = a
        .next()
        .and_then(|a| a.into_string().ok())
        .ok_or("Usage: reader-import epub|pdf input [display-filename]")?;
    let path = a.next().ok_or("Select a book file.")?;
    let name = a.next();
    if a.next().is_some() {
        return Err("Unexpected command arguments.");
    }
    let b = import(
        &format,
        Path::new(&path),
        name.as_deref().and_then(|s| s.to_str()),
    )?;
    let out = serde_json::to_vec(&b).map_err(|_| "Cannot serialize the selected book.")?;
    if out.len() > MAX_OUTPUT {
        return Err("Book exceeds the local output limit.");
    }
    io::stdout()
        .lock()
        .write_all(&out)
        .map_err(|_| "Cannot return imported book.")
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
