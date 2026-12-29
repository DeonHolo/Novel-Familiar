# Local desktop reader

The browser development host uses loopback only. Preview.cmd starts it after required Rust/WASM and native components are available. The Windows x64 native shell owns a separate loopback host and app-data profile; the tested portable package runs without the development toolchain. Closing the app terminates its own host/worker processes.

- Add a local EPUB or text-layer PDF (up to 40 MiB). EPUB spine order and supported covers are preserved. PDF uses physical-page anchors; no OCR, password removal or DRM bypass. A changed edition is separate.
- Reading works without a model. Book imports and appearance/progress are kept local. A model request uses only acknowledged source passages. Returned evidence is verified, and constrained identity wording must preserve source attribution. Classification usefulness remains empirical.
- The exact edition, source scope, model fingerprint and analysis logic version establish cache identities. Rewinding hides later facts, skips do not mark earlier material read, and cache preparation does not advance progress. No cloud fallback.
- Keep the private imported files, data folder, model, checkpoints, personal notes and generated WASM outside Git. A fresh checkout contains no actual novel or private fixture.

Build-Desktop.ps1 -Test runs native and local host unit checks on a prepared machine. Use .github/scripts/Build-PortableReader.ps1 on a clean Windows CI checkout for an allowlisted versioned package.
