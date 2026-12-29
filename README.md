# Novel Familiar

A local-first personal EPUB/PDF reader with source-linked, spoiler-bounded story notes. The main implementation uses Rust, Leptos/WASM and an offline local model adapter. This is a development code repository, not a published application.

Start with [the reader](rust-prototype/README.md), [Windows shell](rust-prototype/windows-app/README.md) and [portable release notes](docs/windows-portable-updates.md). Windows CI creates build artifacts only. The Windows x64 portable shell has been tested locally with EPUB and PDF import, reader resume, original PDF viewing and app-owned process shutdown. Automatic updates are not active on this source checkpoint; no release is published.

Books, model weights, private review fixtures, reading history, keys and generated builds must remain outside Git.
