#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("This development shell targets Windows.");
}
#[cfg(target_os = "windows")]
mod host;
#[cfg(target_os = "windows")]
mod desktop {
    use crate::host::*;
    use std::{
        env, fs,
        path::PathBuf,
        thread,
        time::{SystemTime, UNIX_EPOCH},
    };
    use tauri::webview::NewWindowResponse;
    use tauri::{RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};
    fn same_origin(u: &tauri::Url) -> bool {
        u.scheme() == "http"
            && u.host_str() == Some("127.0.0.1")
            && u.port() == Some(PORT)
            && u.username().is_empty()
            && u.password().is_none()
    }
    pub(super) fn main() {
        if let Err(e) = run() {
            message(&e)
        }
    }
    fn run() -> Result<()> {
        let root = root_dir()?;
        let data = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or("Cannot locate your Windows app data folder.")?
            .join("IggyReadingRoom");
        let storage = data.join("reader-v1");
        let profile = data.join("WebView2");
        fs::create_dir_all(&storage).map_err(|_| "Could not create the local book folder.")?;
        fs::create_dir_all(&profile).map_err(|_| "Could not create the reader profile.")?;
        let (job, mut child) = own_host(&root, &storage)?;
        // This dedicated origin receives no privileged Tauri commands or plugins.
        // Same-origin PDF source popups get another constrained webview.
        let app = tauri::Builder::default()
            .setup(move |app| {
                let ah = app.handle().clone();
                let pdf_profile = profile.clone();
                WebviewWindowBuilder::new(app, "reader", WebviewUrl::External(ORIGIN.parse()?))
                    .title("Novel Familiar")
                    .inner_size(1140.0, 810.0)
                    .min_inner_size(360.0, 500.0)
                    .data_directory(profile.clone())
                    .on_navigation(same_origin)
                    .on_new_window(move |url, _features| {
                        if same_origin(&url)
                            && url.path().starts_with("/api/books/")
                            && url.path().ends_with("/source")
                        {
                            let h = ah.clone();
                            let prof = pdf_profile.clone();
                            thread::spawn(move || {
                                let name = format!(
                                    "pdf-{}",
                                    SystemTime::now()
                                        .duration_since(UNIX_EPOCH)
                                        .unwrap_or_default()
                                        .as_nanos()
                                );
                                let _ =
                                    WebviewWindowBuilder::new(&h, name, WebviewUrl::External(url))
                                        .title("Novel Familiar: Original PDF")
                                        .inner_size(960.0, 840.0)
                                        .data_directory(prof)
                                        .on_navigation(same_origin)
                                        .on_new_window(|_, _| NewWindowResponse::Deny)
                                        .build();
                            });
                        }
                        NewWindowResponse::Deny
                    })
                    .build()?;
                Ok(())
            })
            .build(tauri::generate_context!())
            .map_err(|e| {
                format!("Could not open Novel Familiar. WebView2 must be installed. ({e})")
            })?;
        app.run(|app, event| {
            if let RunEvent::WindowEvent {
                label,
                event: WindowEvent::CloseRequested { .. },
                ..
            } = event
            {
                if label == "reader" {
                    app.exit(0)
                }
            }
        });
        // Dropping the Windows Job Object terminates this exact host and its
        // subprocesses, including any still-running local model. Never 8788.
        drop(job);
        let _ = child.wait();
        Ok(())
    }
}
#[cfg(target_os = "windows")]
fn main() {
    desktop::main()
}
