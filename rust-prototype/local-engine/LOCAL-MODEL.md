# Optional Windows local model

The reader uses a fixed offline llama.cpp provider. No external model API, hosted account or machine-wide service is required. Install-LocalModel.ps1 downloads a pinned, digest-verified runtime and model (about 7.3 GB); -RuntimeOnly omits model weights. For the portable Windows app use the inference folder under the application's local AppData. Never commit model files.

The model can select exact source units and produce tightly validated short role/name wording. This is not a general plot analyst; unsupported wording falls back to exact source evidence. Model generation runs only when analysis requests it. Reading works without inference, and cancellation, resource limits and idle shutdown are handled locally.

Run node --test qa/local-provider.test.mjs to check request validation, passive status and cancellation. A real-model benchmark should use an authorized locally supplied book, disjoint private test data, and report counts/timings rather than book text. These tests do not establish whole-book model quality.
