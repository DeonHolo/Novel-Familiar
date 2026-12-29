# Windows local inference

The reader's server uses `provider.mjs` with one fixed, private, local llama.cpp process. It does not require Ollama, supersede Windows driver settings, register a service, add a global PATH entry, or upload a prompt. The model chooses source evidence and can propose a constrained character reminder. Rust checks whether the proposed claim is supported, otherwise retaining the source sentence or withholding the card. This is not a general-purpose whole-book summary, relationship-inference or OCR engine.

## Setup

From `rust-prototype`, run `.\local-engine\Install-LocalModel.ps1` for Windows x64. `-RuntimeOnly` installs the 31 MB ZIP only. The script downloads from these pinned public sources, checks file sizes and SHA-256, and writes to ignored `.tools/inference`. The default candidate profile (Gemma 4 E2B) needs roughly 2.9 GB on disk (decimal; additional local cache and working space is required). The optional experimental 12B model adds 7.22 GB if explicitly requested with -Model 12b; selecting that model at host launch requires READER_LOCAL_MODEL=12b. The normal model choice is independent of the user-facing quality approval gate. READER_INFERENCE_DIR optionally points the trusted native host to an absolute local drive path containing its pinned model and portable runtime. There is no subscription or cloud inference fee. The first actual analysis verifies the model file digest again before using it.

- [Portable llama.cpp b13801 Vulkan x64](https://github.com/ggml-org/llama.cpp/releases/tag/b13801), 31,226,274 bytes, `302b14a070213d5d51ffa39feb1ca55e1036f3a86ca02278d364af42b5b481a1`.
- [Gemma 4 E2B instruction-tuned GGUF](https://huggingface.co/ggml-org/gemma-4-E2B-it-GGUF/tree/2a8538c2e2d4687953a86c422c7c623cfd022880), 2,841,481,184 bytes, SHA-256 8e30dff3ac4c8434c49a7036fa15564bdbb6044e42bf04550bf1a096ad7e6a52.
- [Gemma 4 E4B instruction-tuned GGUF (opt-in experimental)](https://huggingface.co/ggml-org/gemma-4-E4B-it-GGUF/tree/8903cb408c7df39cde2ed15fac397e6d7be92951), 4,590,807,392 bytes, SHA-256 `a555b900214b477d8880e7832e0b8925e139b0159640036b09fe472b6f2097f2`. `-Model e4b` installs the weights; `READER_LOCAL_MODEL=e4b` selects them for an explicitly launched host. Separate cache fingerprint, no fallback to another model.
- [Gemma 4 12B instruction-tuned GGUF, ggml-org conversion](https://huggingface.co/ggml-org/gemma-4-12B-it-GGUF/tree/501d13dba70e3c02b1b12c78fd9e6b08ad413960), `gemma-4-12B-it-Q4_0.gguf`, 7,219,673,216 bytes, `3712b9bd32cae83a22f67ee7a4466d8d7a4f21646ac8a07d19bf9418e8767a70`. No projector or speculative-decoding assistant is needed for this text-only test.

## Runtime

`localModelStatus()` is passive. Only an explicit `inferLocal` call loads the model. A random local loopback port, temporary API credential, offline flags, disabled web UI and one inference slot isolate the runtime. No request can select an arbitrary URL/model. Server streams and child stdout/stderr are not persisted; book passages never go in progress messages.

It uses 4 CPU threads and a bounded 3,072-token context; on NVIDIA, free dedicated VRAM determines how many layers are offloaded (best effort, not a hard VRAM reservation). It leaves headroom for Windows, checks available system memory, and rejects rather than knowingly overcommitting. E2B preflight starts at 6,400 MiB available system RAM; the experimental 12B needs 13,312 MiB RAM plus 11,264 MiB free VRAM. Once the private model process starts, a one-second watch checks available system memory and stops just the model if it falls below 1,850 MiB. A trip raises the retry threshold for the remainder of the host session. Machine load can change between samples; this is a safeguard, not reserved RAM. `model_busy` prevents parallel generation. Cancel terminates this instance. Idle runtime stops after 45 seconds; the underlying server also requests idle sleep after 75 seconds. Turning off the reader's app does not uninstall the model. Opening the reader must not start any neural inference.

## Verification

Run node --test qa/local-provider.test.mjs to check local request validation, passive status and cancellation. Model profiles are experimental and separately gated from reading. Benchmark with authorized local source, never commit private inputs or outputs.
