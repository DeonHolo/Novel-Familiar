# Windows portable release and update channel

**Status:** the private repository holds source and CI-only workflow. The Windows x64 portable shell passed local MSVC/WebView2 launch, local EPUB/PDF reading and owned process shutdown. Signed artifact preparation was independently verified with disposable QA keys; no production signing key, published release or active automatic updater is configured.

## Portable build (no release)

The workflow **Novel Familiar Windows CI build** at `.github/workflows/reader-windows.yml` runs on demand or deliberate `reader-vX.Y.Z` tags. Normal build jobs have read-only GitHub permissions. They start from a fresh source checkout, match the application version between Tauri and Cargo, compile Windows x64/MSVC plus the WASM reader, run Rust and Node unit tests, and assemble a versioned portable ZIP and SHA-256 checksum. The package includes the reader executable, public synthetic-only browser assets, minimal local host code, Rust importer and evidence binaries, official pinned Node and embeddable Python/pypdf runtimes. Windows WebView2 and the compatible MSVC runtime must be available.

The build script refuses a checkout with a private review, local-data or preexisting dist folder, and the final browser assets and host modules are individually allowlisted. It does not copy the development toolchain, real novel source/fixtures, local data, caches, model weights, test results, logs or secret files. The model is optional and installed separately to the user's data directory. Normal reading does not require inference.

The standalone app stores its library and user information under `%LOCALAPPDATA%\\IggyReadingRoom`, independent of the extracted app version. A later clean package can use that data after the old app closes. Back up private data before a migration; do not publish it.

## Future signed release lane

The initial workflow is CI only. Signing helper scripts are present but no release job, signing credentials, signing-key transmission, publishing or remote updater is enabled. A future owner-approved change can enable a reviewed, protected version-tag signing and draft-release job; see the Tauri signer references below. Retain a private offline backup of the key, pin the corresponding trusted public key independently, and never embed credentials in code or builds. Artifacts and manifests must verify exactly, and release publication must remain explicit.

## Actual automatic updates

The portable build does **not** yet download and install updates automatically. A signed manifest alone cannot replace a running executable or safely stage a portable folder. Do not label it active auto-update.

A supported installed-channel option is a per-user NSIS bundle with Tauri's official updater plugin, a pinned public key, version-bound signatures, and configured fixed HTTPS release endpoint. Bundle the same validated runtime sidecars and ensure host/inference workers stop before installation. Test replacing a previous version and preserving AppData, canceling, rejected signatures, offline behavior and rollback before enabling. See [Tauri updater](https://v2.tauri.app/plugin/updater/) and [Windows installers](https://v2.tauri.app/distribute/windows-installer/).

A future portable-specific updater must authenticate the detached manifest against the app's built-in key, compare semantic versions and reject downgrade/stale releases, download only a constrained owner-controlled HTTPS asset, bound size and redirect targets, verify the exact bytes against signature and hash, reject traversal/reparse points and unexpected archive entries, stage a **new** version directory and never overwrite a running binary. It must close only its own worker processes, preserve original launchable versions and AppData, and validate startup/rollback after user-approved restart. Until that flow is tested, install portable versions by unpacking to a new folder while old app is closed.

GitHub private release downloads are not anonymous. Use a user-authorized secure delivery method or an explicitly approved public artifact repository; never embed a PAT or signing key in the executable.

## Local verification

The build workflow and PowerShell source have been syntax-checked. Official Tauri CLI 2.13.1 and independent Minisign 2.0.1 ran locally with a disposable QA key: the test ZIP and manifest both verified, and one-byte tampering of either was rejected. The test artifacts and key are ignored project-local QA data (not real release credentials). The exact portable runtime helper successfully verified and extracted Node 26.14.0, Python 3.14.11 Windows x64 embeddable, and pypdf 7.4.2; the Python runtime was also verified with the Rust importer. GitHub action execution and clean MSVC build remain unverified until the workflow can run on a connected authorized repository or compatible local MSVC machine.

Official release guidance: [Tauri GitHub distribution](https://v2.tauri.app/distribute/pipelines/github/), [Tauri signer reference](https://v2.tauri.app/reference/cli/#signer).
