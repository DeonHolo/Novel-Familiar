# Resource checks

Measure the whole owned app process tree (host, native window/WebView, helpers and inference), not only the Node host. Normal reading, importing or consuming validated cached notes must not start inference. Local model profiles have bounded memory checks, single active inference ownership, cancellation and cooldown.

A local Windows empty-shelf native-app smoke measured approximately 112 MiB peak summed private working set over 32 seconds; no model/Python process appeared. This is not a guarantee of typical memory use, a large-book result, or a battery benchmark. The encoded size of imported books differs from memory usage. Capture individual workload durations and private working set/commit separately before performance claims. Use qa/Measure-ReaderProcessTree.ps1 with an explicitly identified owned process tree, keeping output local.
