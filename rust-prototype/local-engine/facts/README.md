# Local evidence selection

First, the local model ranks useful evidence from **only the passages supplied**. It returns small selections, not biographies it invented: an evidence ID, an entity type (or event), and a literal name. Rust reconstructs the displayed text from the selected source unit and attaches the exact chapter, paragraph, edition and model fingerprint. For an independently proven single-passage role or direct self-introduction, an optional second local-model pass writes a concise reminder. Rust accepts only a paraphrase that preserves the named subject, whole role qualifier, tense and attribution; it never equates a self-introduction with a verified alias. Such records have provenance `local_model_constrained_summary`, different text and quote fields, and the original source remains attached. When no summary is proven, `local_model_extractive` records display the original quote. The caller must enforce the reader's seen set and current position every time it displays facts (including rewinds). Caching is not a read event.

**Limits.** A quoted passage proves the excerpt exists. It does not prove the model chose the most important passage or correctly classified a name as a person or place. Events are extractive, not a prose chapter recap. This phase does not establish off-page relationships, identify the referent of a pronoun, merge aliases or synthesize a biography across passages. An identity ranking requires a narrow explicit source construction. A normal mention is not a role. Ambiguous or unsupported facts should stay unknown. Extremely long unbroken sentences return an explicit error instead of silently dropping words.

## Run locally

From `rust-prototype` in PowerShell:

```powershell
./local-engine/facts/Build-Evidence.ps1 -Test
node --test local-engine/analysis.test.mjs
```

The scripts use the already installed, project-local Rust toolchain when present. The release validator binary and **private**, resumable chunk-selection checkpoints are inside ignored `.tools/`. Novels and model downloads are not required to run the validation suite. The tests use deliberately synthetic model responses; they do not claim model quality.

## Integration

`analysisCacheKey({book,chapter,passages,model})` and `analyzeChapter({book,chapter,passages,model,signal?,onProgress?})` are async exports in `../analysis.mjs`. `passages` are ordered unique {id,text} records from a **single** chapter, all explicitly allowed at the current position; `model` is the verified local artifact/runtime fingerprint. No future passages or raw private notes should be supplied. No output is published unless all chunks finish. Completed chunks can be reused after cancellation, but canceled or fully rejected generation never counts as successful. A model reporting a different fingerprint fails closed. Returned text is either source text or a separately verified constrained local-model paraphrase; no network fallbacks or paid services are involved.

The per-scope result identity includes book, edition, chapter, ordered normalized passage contents and IDs, model artifact/runtime fingerprint, actual prompt, JSON schema and logic version. The chunk identity also incorporates each evidence ID. Stored chunk selection records contain selected names/types and opaque unit IDs and any accepted paraphrase variant index, not source text, full summary strings or user progress. A cache hit must pass the same Rust validation against the current source.
