mod domain;
#[cfg(target_arch="wasm32")] mod appearance;
#[cfg(target_arch="wasm32")] mod state;
#[cfg(target_arch="wasm32")] mod library;
#[cfg(target_arch="wasm32")] mod reader;
#[cfg(target_arch="wasm32")] mod companion;

#[cfg(target_arch="wasm32")]
use leptos::prelude::*;

#[cfg(target_arch="wasm32")]
#[component]
fn ReadingRoom() -> impl IntoView {
    let app = state::App::new();
    provide_context(app);
    app.watch_storage();
    view! {
        <div class="app-shell" data-theme=move || app.prefs.current.get().theme>
            {move || if app.screen.get() == "reader" {
                view!{
                    <div class="workspace" class:has-companion=move || app.panel.get().is_some()>
                        <reader::Reader/>
                        <companion::Companion/>
                    </div>
                }.into_any()
            } else if app.screen.get()=="opening" {
                view!{<main class="library-page"><p class="library-live-status" role="status">"Opening book…"</p></main>}.into_any()
            } else {
                view!{ <library::Library/> }.into_any()
            }}
        </div>
    }
}

#[cfg(target_arch="wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn run() {
    leptos::mount::mount_to_body(ReadingRoom);
}
