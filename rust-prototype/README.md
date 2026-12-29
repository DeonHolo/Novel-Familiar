# Novel Familiar

Rust/Leptos local EPUB and PDF reader. Reading and importing are independent of the optional local AI model. Source text stays on the device; source-linked notes appear only for acknowledged passages at or before the current reading position. Local model selection and constrained paraphrasing are experimental, not a guarantee of completeness or semantic accuracy.

Start by setting up Rust (including the wasm32-unknown-unknown target), matching the wasm-bindgen CLI version in Cargo.lock, Node.js, and Python with pypdf for text-layer PDFs. On a prepared Windows checkout, run Build-Desktop.ps1 -Test, then Preview.cmd to serve the local reader on loopback. Dependency caches and binaries are not tracked. See LOCAL-READER.md, importer/README.md, and local-engine/LOCAL-MODEL.md.

The Windows native shell has been built and locally tested using x64/MSVC, Microsoft Build Tools and Edge WebView2. CI assembles a portable archive from a fresh source checkout. Local native and CI release preparation are separate; no signed release is active. No Android APK or sync service is part of this Rust branch.

Do not commit books, private fixture sources, generated WASM, private covers, model weights, caches or QA output.
