# Local-AI stack, packaging and open-source licensing for a Tauri v2 local-only evidence workbench (state as of 25 December 2026)

Reading notes for the report writer:
- Every bullet under "Cited Findings" was read from the linked page during this research run (24-25 Dec 2026). Several pages were served as stored copies fetched between October and December 2026; where that matters the retrieval month is given.
- "Flag" marks a non-permissive, non-commercial, custom or otherwise restricted licence.
- Version numbers move weekly for Ollama, LM Studio, llama.cpp bindings and Docling. Treat them as "latest seen", not pins.

## 1. Local LLM runtimes at the end of 2026: licences, API coverage, GPU back ends, detection and capability probing

### Takeaway
Ollama (MIT), llama.cpp's llama-server (MIT) and LM Studio (proprietary app, free to use) are all active and all speak OpenAI-style chat completions plus the Responses API, but they differ on structured output, tool_choice, reranking, statefulness and how context length is reported, so the app has to probe each endpoint instead of assuming parity. llama-server has the widest surface (chat, responses, Anthropic messages, embeddings, rerank, audio, multimodal, router mode, MCP) and, being a single MIT-licensed binary, is the most practical of the three to run as an app-managed process; LM Studio's application is proprietary and its redistribution terms were not confirmed.

### Cited Findings

Ollama
- Latest release seen is v0.40.25, published 19 December 2026; recent notes cover concurrent requests on the MLX engine for Apple silicon, `/v1/responses` honouring truncation, OpenAI-compatible endpoints using a model's packaged sampler defaults, CUDA 13.5 on Windows on ARM, and a Qwen4-35B-A3B model entry — [releases.sh Ollama](https://releases.sh/ollama.md)
- Licence is MIT — [OpenAlternative, updated 30 Nov 2026](https://openalternative.co/blog/best-local-llm-tools)
- The OpenAI-compatibility page lists `/v1/chat/completions` (streaming, JSON mode through `response_format`, seed, base64 vision, tools, reasoning effort), `/v1/completions`, `/v1/models`, `/v1/embeddings` (with `dimensions` and `encoding_format`), `/v1/responses` (added in v0.13.3) and speech endpoints; it marks `tool_choice`, `logit_bias`, `n`, image URLs and logprobs as unsupported, and it documents no reranking endpoint — [Ollama OpenAI compatibility, stored copy Oct 2026](https://docs.ollama.com/api/openai-compatibility.md)
- Only the non-stateful flavour of the Responses API works: `previous_response_id`, `conversation` and `truncation` were listed as unsupported in the October copy of the docs (the December release notes say truncation is now respected) — [Ollama OpenAI compatibility](https://docs.ollama.com/api/openai-compatibility.md); [releases.sh Ollama](https://releases.sh/ollama.md)
- Context size cannot be set through the OpenAI-style API; the documented route is a Modelfile with `PARAMETER num_ctx` — [Ollama OpenAI compatibility](https://docs.ollama.com/api/openai-compatibility.md)
- The FAQ gives the default context window as 4096 tokens, overridable with `OLLAMA_CONTEXT_LENGTH` or `num_ctx` in native API options; models unload after 5 minutes by default (`keep_alive`), and `OLLAMA_NUM_PARALLEL` defaults to 1 — [Ollama FAQ, stored copy Oct 2026](https://docs.ollama.com/faq.md#how-do-i-disable-ollama-cloud-features)
- `POST /api/show` returns a `capabilities` list (the example shows completion, thinking, vision), `model_info` with an architecture-prefixed context key (example `gemma4.context_length` = 131072), `details` (family, parameter size, quantisation), `parameters` text (which can include `num_ctx`) and the model licence text — [Ollama show model details](https://docs.ollama.com/api-reference/show-model-details.md)
- Cloud models need an Ollama account; cloud features and web search can be switched off with `disable_ollama_cloud: true` in `~/.ollama/server.json` or `OLLAMA_NO_CLOUD=1`; the FAQ states that prompts are not seen by Ollama when running locally — [Ollama cloud](https://docs.ollama.com/cloud.md); [Ollama FAQ](https://docs.ollama.com/faq.md#how-do-i-disable-ollama-cloud-features)

llama.cpp (llama-server)
- Licence MIT; production maturity; universal GGUF — [Inference engine matrix, April 2026](https://kooshapari.github.io/hwLedger/research/03-inference-engine-matrix); stable version tags began in August 2026 — [OpenAlternative](https://openalternative.co/blog/best-local-llm-tools)
- Endpoints in the current README: `/v1/chat/completions` (JSON object and schema-constrained output, tools with `--jinja` which is now on by default, image/audio/video input), `/v1/responses` (translated to chat completions), `/v1/embeddings`, `/v1/messages` (Anthropic-style) with token counting, `/v1/audio/speech`, a `/v1/realtime` WebSocket, and reranking at `/reranking` with aliases `/rerank`, `/v1/rerank`, `/v1/reranking` — [llama-server README, stored copy 22 Dec 2026](https://raw.githubusercontent.com/ggml-org/llama.cpp/HEAD/tools/server/README.md)
- Router mode (no model at start-up) adds `GET /models`, `POST /models/load`, `POST /models/unload`, model download and delete, with `--models-dir`, `--models-preset`, `--models-max` (default 4) and autoload — [llama-server README](https://raw.githubusercontent.com/ggml-org/llama.cpp/HEAD/tools/server/README.md)
- Capability probing: `GET /health` returns 503 while loading then 200; `GET /props` exposes runtime `default_generation_settings.n_ctx`, `modalities`, `chat_template_caps` and `total_slots`; `GET /v1/models` exposes `meta.n_ctx_train` (training context, not runtime context) and input/output modalities — [llama-server README](https://raw.githubusercontent.com/ggml-org/llama.cpp/HEAD/tools/server/README.md)
- The server now ships a built-in chat UI, optional built-in tools (file read/write, grep, shell exec) behind `--tools`, and MCP over stdio configured by `--mcp-servers-config`; multimodal on the OpenAI endpoints is still labelled experimental; the README itself declines to promise strict OpenAI compatibility — [llama-server README](https://raw.githubusercontent.com/ggml-org/llama.cpp/HEAD/tools/server/README.md)
- Sleep mode unloads the model after `--sleep-idle-seconds`, and health/props/models polling does not count as activity — [llama-server README](https://raw.githubusercontent.com/ggml-org/llama.cpp/HEAD/tools/server/README.md)

LM Studio
- Latest version seen is 0.4.32 (19 Dec 2026); a separate product called Bionic uses LM Studio for local inference — [LM Studio changelog](https://lmstudio.ai/changelog/lmstudio)
- 0.4.0 (28 Jan 2026) split the core into a headless daemon (`llmster`, started with `lms daemon up`, installable without the GUI on Linux, macOS and Windows), added parallel requests through continuous batching, a stateful chat endpoint that can use locally configured MCP servers, and permission keys for server access — [LM Studio 0.4.0 blog](https://lmstudio.ai/blog/0.4.0)
- API history: tool calling since 0.3.6, `tool_choice` since 0.3.15, a `capabilities` array on the model list since 0.3.16, OpenAI-style `/v1/responses` (stateful with `previous_response_id`) since 0.3.29, native `/api/v1/*` REST with token auth and load/unload/download in 0.4.0, Anthropic-style `/v1/messages` in 0.4.1 — [LM Studio API changelog](https://lmstudio.ai/docs/developer/api-changelog)
- The desktop app is proprietary; the `lms` CLI, SDKs and MLX engine are MIT; default port 1234 — [OpenAlternative](https://openalternative.co/blog/best-local-llm-tools). Flag: proprietary application.
- Free for personal and work use since 8 July 2025 — [LM Studio blog](https://www.lmstudio.ai/blog/free-for-work)
- Chat, document chat and the local server work offline; model search, model download, runtime download and update checks use the network — [LM Studio offline docs](https://lmstudio.ai/docs/app/offline.md)
- CUDA 13 on Windows ARM arrived in 0.4.26 (Oct 2026) — [LM Studio changelog](https://lmstudio.ai/changelog/lmstudio)

Other runtimes
- Jan: Apache-2.0 (moved from AGPL in May 2025), API server on port 1337, but release cadence slowed (last stable v0.8.4 in July 2026) — [OpenAlternative](https://openalternative.co/blog/best-local-llm-tools). A third-party review describes llama.cpp for most GPUs, MLX on Apple Silicon, Vulkan for AMD/Intel Arc, and MCP tools that must be enabled one by one — [Jan review, dev.to](https://dev.to/jovan_chan_9500711396d4e6/jan-ai-review-2026-13ei)
- LocalAI: MIT, v4.10 in September 2026, exposes OpenAI, Anthropic and Ollama style APIs — [OpenAlternative](https://openalternative.co/blog/best-local-llm-tools)
- GPT4All: stalled; last release v3.10.0 in February 2025 and heading toward unmaintained status — [OpenAlternative](https://openalternative.co/blog/best-local-llm-tools)
- vLLM: Apache-2.0, port 8000, releases about every two weeks, also serves an Anthropic Messages API — [OpenAlternative](https://openalternative.co/blog/best-local-llm-tools). Red Hat positions it for multi-user data-centre GPUs and recommends llama.cpp (or Ollama/LM Studio built on it) for a single user on a laptop; at 64 concurrent users vLLM produced roughly 44 times the tokens per second of llama.cpp — [Red Hat Developer, June 2026](https://developers.redhat.com/articles/2026/06/15/llamacpp-vs-vllm-choosing-right-local-llm-inference-engine)
- MLX: MIT, Apple Metal only — [Inference engine matrix](https://kooshapari.github.io/hwLedger/research/03-inference-engine-matrix)
- Foundry Local reached general availability on 9 April 2026 for Windows, Linux x64 and macOS on Apple Silicon, with Python, JavaScript, C# and Rust SDKs wrapping a native core plus ONNX Runtime that are bundled into the host app; chat completions and audio transcription use OpenAI request/response shapes, the Open Responses format is supported, an HTTP endpoint is optional, tool calling is offered, and acceleration falls back automatically across GPU, NPU and CPU (Windows ML on Windows, Metal on macOS); models download on first run; embeddings and the licence are not mentioned — [Foundry Local GA blog](https://devblogs.microsoft.com/foundry/foundry-local-ga/)
- Microsoft's comparison: Windows AI APIs (Phi Silica, OCR and so on) mostly require a Copilot+ PC (NPU of 40+ TOPS, 16 GB+ RAM); Foundry Local runs on any Windows hardware through an OpenAI-compatible API; the new Windows ML is an ONNX Runtime based package that includes CPU and DirectML providers, with vendor execution providers fetched separately; DirectML is described as a legacy GPU path and not an NPU path — [Microsoft Learn, Windows AI comparison](https://learn.microsoft.com/windows/ai/windows-ai-comparison)
- Lemonade Server (AMD): one OpenAI-compatible endpoint at `localhost:13305`, back ends FastFlowLM (AMD NPU), llama.cpp over Vulkan or ROCm, whisper.cpp, stable-diffusion.cpp and Kokoro; installs as a Windows service; NPU inference needs Ryzen AI 300/400 series; macOS is CPU-only as of v10.3 — [Lemonade guide, dev.to](https://dev.to/jovan_chan_9500711396d4e6/amd-lemonade-local-llm-server-gpu-npu-inference-on-consumer-hardware-2026-guide-4d0c)
- Apple Foundation Models: a Swift framework with guided generation (`@Generable`), tool calling, image input (new in 2026), an optional Private Cloud Compute model, and a `LanguageModel` protocol for running other on-device models; it needs an Apple Intelligence capable device — [Apple Foundation Models docs](https://developer.apple.com/documentation/foundationmodels.md)
- Chrome Prompt API (Gemini Nano): Chrome 148 for web pages and 138 for extensions; needs 22 GB free disk and either a GPU with more than 4 GB VRAM or 16 GB RAM with 4+ cores; JSON Schema output through `responseConstraint`; image and audio input; supported languages are English, Japanese, Spanish, German and French, so Arabic is absent; tool calling is not mentioned — [Chrome Prompt API docs](https://developer.chrome.com/docs/ai/prompt-api)

### Inferences
- Detection order for the app: try known default ports (Ollama 11434, LM Studio 1234, llama-server 8080, Jan 1337, vLLM 8000, Lemonade 13305), call `GET /v1/models`, then fingerprint: `/props` answers on llama-server, `/api/show` and `/api/version` on Ollama, `/api/v1/models` on LM Studio. Store a per-endpoint capability record.
- Verification should be behavioural as well as declarative: one tiny JSON-schema request, one tool-call request, one embeddings request and (for llama-server) one rerank request, each with a short timeout, because Ollama rejects `tool_choice`, has no rerank route and documents only JSON mode, while llama-server accepts schema-constrained output and reranking.
- Context length is the commonest silent failure: Ollama defaults to 4096 tokens unless the user or a Modelfile raises it, whereas llama-server reports the true runtime value in `/props`. The app should read the runtime value where available and warn when it is below the retrieval budget.
- The engine-matrix claim that llama.cpp reaches NVIDIA/AMD on Windows through DirectML looks wrong: the Rust binding's feature list shows cuda, vulkan, opencl, rocm and metal but no DirectML (see section 2). Treat Windows GPU support for llama.cpp as CUDA plus Vulkan.
- Chrome's built-in AI and Apple's Foundation Models are not practical defaults: the first lives in Chrome and not in the system webviews Tauri uses, and lacks Arabic; the second is Swift-only and limited to Apple Intelligence hardware. Both are best treated as optional extras at most.
- Foundry Local is the one runtime here designed to be embedded from Rust with NPU support, but its licence and embeddings support were not confirmed, and it downloads models at first run, which must pass through the app's egress gate.

### Gaps
- Ollama: Vulkan back end status, the Anthropic-compatible endpoint and full JSON-schema `response_format` support were not confirmed from the pages read. The complete list of `capabilities` values (for example tools, embedding) was not shown in the docs example.
- LM Studio: redistribution terms for the daemon (can another app bundle `llmster`?) were not read; the app-terms page was not fetched.
- Lemonade and Foundry Local licences were not stated on the pages read.
- MLX-LM server feature coverage (tools, structured output) in late 2026 was not verified.
- Blocked: https://v2.tauri.app/blog/ and https://github.com/asg017/sqlite-vec/releases returned a provenance/permission error and were not read.

## 2. Embedding and LLM inference inside the app: Rust libraries versus a bundled sidecar binary

### Takeaway
For embeddings and reranking, an in-process ONNX path (fastembed-rs on the `ort` crate) is the least complex option and needs no GPU; for generative models, a separately managed llama-server process is more robust than linking llama.cpp into the Tauri binary, because GPU variants then become swappable downloads instead of compile-time features. Pure-Rust engines (candle, mistral.rs) exist but are pre-1.0, CUDA/Metal only, and the one ready-made Tauri plugin is non-commercially licensed.

### Cited Findings
- fastembed (Rust) 6.0.1, released 23 Aug 2026, Apache-2.0: local embeddings and reranking with no Tokio dependency; models include bge small/base/large and bge-m3, multilingual-e5, nomic v1/v1.5/v2-moe, mxbai, gte, EmbeddingGemma-300m, Qwen3-Embedding 0.6B/4B/8B and snowflake-arctic; sparse SPLADE++ and bge-m3; rerankers bge-reranker-base, bge-reranker-v2-m3 and two Jina rerankers; it pins `ort` to exactly 2.0.0-rc.13 — [fastembed 6.0.1 on docs.rs](https://docs.rs/crate/fastembed/6.0.1)
- fastembed downloads models from Hugging Face on first use and caches them; offline use goes through `try_new_from_user_defined(...)`; DirectML is a feature flag on Windows; the default quantised bge-m3 is CPU-only; Qwen3 and nomic-v2-moe run through optional candle back ends — [fastembed 6.0.1 on docs.rs](https://docs.rs/crate/fastembed/6.0.1)
- `ort` is still a release candidate: 2.0.0-rc.15 dated 19 Oct 2026, wrapping ONNX Runtime 1.31 — [ort on docs.rs](https://docs.rs/crate/ort/latest)
- llama-cpp-2 0.1.150 (MIT OR Apache-2.0) exposes cargo features cuda, cuda-no-vmm, metal, vulkan, opencl, rocm, openmp, mtmd (multimodal), dynamic-link, dynamic-backends and llguidance — [llama-cpp-2 Cargo.toml](https://docs.rs/crate/llama-cpp-2/0.1.150/source/Cargo.toml.orig)
- mistral.rs is built on candle, is pre-1.0 (0.7.0 on 28 Jan 2026; 0.8.1 on 2 Apr 2026 with failed docs builds), covers text, vision, embeddings, speech, GGUF, in-situ quantisation, tool calling, an MCP client and an OpenAI-compatible server, and accelerates through CUDA and Metal with no Vulkan mentioned — [mistralrs on docs.rs](https://docs.rs/crate/mistralrs/0.7.0); licence Apache-2.0 and ROCm only experimental — [Inference engine matrix](https://kooshapari.github.io/hwLedger/research/03-inference-engine-matrix)
- CrabNebula's `tauri-plugin-llm` runs candle in a Tauri 2 app (Metal by default, CUDA optional and lightly tested, Safetensors only, user supplies model files) under the PolyForm Noncommercial 1.0.0 licence — [CrabNebula docs](https://docs.crabnebula.dev/plugins/llm/). Flag: non-commercial.
- Tauri sidecars: binaries are listed in `bundle.externalBin`, each needs a copy named with the target triple suffix, they are launched through the shell plugin (`app.shell().sidecar(name)`), and the capability file must grant `shell:allow-execute` or `shell:allow-spawn` with `sidecar: true` and optional argument validators — [Tauri sidecar guide](https://v2.tauri.app/develop/sidecar)
- Tauri 2.13.0 added `PathResolver::resolve_external_bin` for locating sidecars — [tauri 2.13.0 release notes](https://v2.tauri.app/release/tauri/v2.13.0/)
- A reported bundler issue exists where the NSIS installer does not replace an `externalBin` sidecar on reinstall — [tauri issue 15134 (search listing)](https://github.com/tauri-apps/tauri/issues/15134)
- Comparable apps: Jan pairs llama.cpp with MLX and is described as installing a CUDA llama.cpp back end on NVIDIA systems — [Jan review](https://dev.to/jovan_chan_9500711396d4e6/jan-ai-review-2026-13ei); LM Studio downloads runtimes such as llama.cpp separately from the app — [LM Studio offline docs](https://lmstudio.ai/docs/app/offline.md); Surya's own instructions use `llama-server` on CPU and Apple Silicon and vLLM on NVIDIA — [Surya README](https://raw.githubusercontent.com/datalab-to/surya/HEAD/README.md); Foundry Local's SDK bundles a native core and ONNX Runtime in-process with an optional HTTP server — [Foundry Local GA blog](https://devblogs.microsoft.com/foundry/foundry-local-ga/)
- The Rust OCR crate oar-ocr pins `ort` 2.0.0-rc.15 for classic models and uses candle for vision-language models — [oar-ocr on docs.rs](https://docs.rs/crate/oar-ocr)

### Inferences
- Trade-off summary. In-process `ort`/fastembed: one extra native library (ONNX Runtime), CPU works everywhere, DirectML/CoreML optional, crash takes down the app, exact `ort` pin must match other crates. Linked llama.cpp (llama-cpp-2): needs a C++ toolchain (and CUDA SDK or Vulkan SDK per variant) on every CI target, one GPU back end chosen at build time unless `dynamic-backends` is used, crash is fatal. Sidecar llama-server: no C++ in the build, crash isolated, back end chosen at run time by downloading the matching upstream build, but each sidecar binary must be signed and notarised with the app and adds its own size.
- fastembed (pinned to rc.13) and oar-ocr (pinned to rc.15) cannot both be used unless their `ort` pins line up, since two versions of the same native-linking crate will not coexist in one build. Check the newest fastembed release before combining them, or use raw `ort` for both.
- Recommended split: embeddings and reranker in-process through `ort`; generative and vision models through an OpenAI-compatible endpoint, which may be the user's Ollama/LM Studio or an app-managed llama-server that is fetched on demand (not shipped in the installer) so the base bundle stays small and the deterministic mode keeps working with nothing downloaded.

### Gaps
- No source was read for burn or kalosm in 2026; they are not assessed.
- No measured bundle-size figures were found for ONNX Runtime, llama-server builds (CPU, Vulkan, CUDA) or a Tauri base bundle; these need a local measurement.
- Whether llama.cpp's `dynamic-backends` feature is production-ready on Windows was not verified.

## 3. Sensible open-weight model defaults by hardware tier (tool calling, structured output, long-document QA, tables and figures, vision, Arabic)

### Takeaway
The laptop-class defaults at the end of 2026 are Gemma 4 (E2B/E4B/12B/26B-A4B/31B), the Qwen3.5-3.8 small and 27B models plus the new Qwen4-35B-A3B, IBM Granite 4.1 (3B/8B/30B), gpt-oss-20b and Phi-4 variants; the newest DeepSeek, GLM, Kimi, MiniMax and Mistral Small 4 releases are server-class and irrelevant as local defaults. Licences are mostly Apache-2.0 or MIT, but Gemma 4's licence is reported inconsistently and several Arabic-specialist and flagship models carry restrictions.

### Cited Findings

Model facts
- Gemma 4 sizes: E2B (2.3B effective), E4B (4.5B effective), 12B Unified, 26B A4B (25.2B total, 3.8B active) and 31B; context 128K for E2B/E4B and 256K for the rest; E2B/E4B/12B take text, image and audio, 26B and 31B take text and image; native function calling and a system role; training data covers 140+ languages with 35+ supported out of the box (Arabic is not named); the card links Apache 2.0 — [Gemma 4 model card, stored copy Oct 2026](https://ai.google.dev/gemma/docs/core/model_card_4.md)
- Gemma 4 published scores (31B / 26B A4B / 12B / E4B / E2B): Tau2 tool-use average 76.9 / 68.2 / 69.0 / 42.2 / 24.5 percent; OmniDocBench 1.5 edit distance 0.131 / 0.149 / 0.164 / 0.181 / 0.290 (lower is better; Gemma 3 27B scored 0.365); MRCR v2 128K long-context 66.4 / 44.1 / 43.4 / 25.4 / 19.1 percent — [Gemma 4 model card](https://ai.google.dev/gemma/docs/core/model_card_4.md)
- Gemma 4 licence conflict: Google's card links Apache 2.0, a July 2026 guide calls that claim unverified — [D-Central](https://d-central.tech/local-llm-agent-capability/); a December 2026 guide lists Gemma Terms of Use with a prohibited-use policy — [Iternal](https://iternal.ai/local-llm); and Ollama's API example for a gemma4 model shows licence text beginning with the Gemma Terms of Use — [Ollama show model details](https://docs.ollama.com/api-reference/show-model-details.md). Flag: verify on the exact weights before bundling or recommending.
- Qwen4-35B-A3B: released 4 Dec 2026, Apache-2.0, 35B total with about 3B active, native context of 1,048,576 tokens, text plus image plus video input, GGUF builds at Q4_K_M/Q6_K/Q8_0, day-0 support in llama.cpp, MLX, vLLM and SGLang, adjustable reasoning effort — [TechNode](https://technode.com/2026/12/04/alibaba-opens-qwen4-35b-a3b-with-multimodal-input-and-million-token-context/); [AI-TLDR release note](https://ai-tldr.dev/releases/qwen-qwen4-35b-a3b/index.md); about 21 GB at 4-bit — [Iternal](https://iternal.ai/local-llm)
- Qwen3.8-27B: weights posted mid-August 2026, Apache 2.0, dense, native 262,144-token context (extendable to 1M), vision-language including documents, thinking on by default; the companion Qwen3.8-Max (2.4T MoE) uses a custom licence with a revenue threshold of 50 million US dollars for certain service uses — [eWeek, 17 Aug 2026](https://www.eweek.com/news/alibaba-qwen3-8-27b-license-apac-china/). Flag: Qwen3.8-Max custom licence. About 18 GB at 4-bit for the 27B — [Iternal](https://iternal.ai/local-llm)
- Qwen3.5 open family (Apache-2.0): dense 27B, 9B, 4B, 2B; BFCL-v4 scores dated 18 July 2026 were 0.685 (27B), 0.661 (9B), 0.503 (4B), 0.436 (2B); the guide rates 27B the single-GPU sweet spot, 9B usable, 4B marginal and 2B unreliable for tools — [D-Central](https://d-central.tech/local-llm-agent-capability/)
- IBM Granite 4.1 (29 Apr 2026, Apache 2.0): dense 3B, 8B and 30B with up to 512K context; siblings include Granite Vision 4.1 for tables, charts and key-value extraction, Granite Guardian 4.1 (flags hallucination and jailbreaks), Granite Speech 4.1 and Granite Embedding Multilingual R2 (200+ languages, smallest 97M parameters); runs on llama.cpp, vLLM, Ollama and LM Studio — [IBM Research](https://research.ibm.com/blog/granite-4-1-ai-foundation-models); BFCL-v3 68.27 percent for the 8B and 73.68 percent for the 30B — [D-Central](https://d-central.tech/local-llm-agent-capability/)
- gpt-oss-20b: Apache 2.0, 21B parameters with 3.6B active, 131,072-token context, text only, supports function calling, structured outputs and configurable reasoning effort — [OpenAI model page](https://developers.openai.com/api/docs/models/gpt-oss-20b.md)
- Phi: Phi-4-mini 3.8B is MIT and fits an 8 GB GPU, with third-party BFCL v4 scores in the low-to-mid 80s — [D-Central](https://d-central.tech/local-llm-agent-capability/); Phi-4 14B is MIT at about 9 GB — [Iternal](https://iternal.ai/local-llm); the newest Phi entry found is Phi-4-reasoning-vision-15B from March 2026 — [Wikipedia, Phi](https://en.wikipedia.org/wiki/Phi_(language_model))
- Meta Muse Glimmer (Aug 2026): 30B dense with a vision encoder, Apache 2.0 (Meta's first), 128K context, about 18 GB at 4-bit; Artificial Analysis measured an 82 percent hallucination rate on its Omniscience test (Qwen3.6 27B: 49 percent) and 24 percent on Tau3-Banking — [Artificial Analysis, 10 Aug 2026](https://artificialanalysis.ai/articles/muse-glimmer)
- Mistral Small 4 (16 Mar 2026): Apache 2.0 but a 119B MoE whose minimum hardware is multiple H100-class GPUs — [Mistral](https://mistral.ai/news/mistral-small-4/); Devstral Small 2 (24B, Apache-2.0) fits a single RTX 4090 or 32 GB Mac, and Ministral 3 is listed as Apache-2.0 — [D-Central](https://d-central.tech/local-llm-agent-capability/)
- DeepSeek-V4.1-Flash-1214 (14 Dec 2026): MIT, roughly 763B total footprint, 1M context, 4-bit build needs about 572 GB of memory, explicitly not a single-GPU model — [VentureBeat](https://venturebeat.com/ai/deepseek-v4-1-flash-1214-arrives-as-open-weights-under-mit-license-with-autonomous-desktop-control/)
- GLM-5.3 (weights Aug 2026): 753B MoE under a custom GLM-5.3 Licence that requires a security review for hosts with more than 10 billion US dollars revenue; GLM-5.2 and GLM-5.3-Flash stayed MIT — [The New Stack, 28 Aug 2026](https://thenewstack.io/zai-glm-weights-license/). Flag: GLM-5.3 custom licence.
- Other licence flags from the July 2026 tool-calling survey: Llama 3.3 uses the Llama Community License (700M MAU cap); Hermes 4 70B/405B inherit the Llama licence while the 14B is Apache-2.0; Cohere Command-R/R+/R7B/Command A are CC-BY-NC-4.0; Kimi K2 is Modified MIT; Gemma 2/3 are under Gemma Terms of Use — [D-Central](https://d-central.tech/local-llm-agent-capability/). Flag: all of these except Hermes 4 14B.

Arabic
- Fanar-2-27B-Instruct (QCRI/HBKU): Apache 2.0, about 16-17 GB at Q4 (estimate), OALL-v2 69.40, ArabicMMLU 74.67, Belebele 86.81, covers Modern Standard Arabic plus Gulf, Levantine and Egyptian; GGUF works in llama.cpp, Ollama and LM Studio — [PromptQuorum, updated 28 Aug 2026](https://www.promptquorum.com/ja/local-llms/best-arabic-local-llms-2026)
- Jais 30B is Apache 2.0 but needs GGUF conversion; Falcon-H1-Arabic 7B (OALL 71.47 percent, about 5 GB) is under the Falcon LLM License; public ALLaM weights are research/non-commercial — [PromptQuorum](https://www.promptquorum.com/ja/local-llms/best-arabic-local-llms-2026). Flag: Falcon licence; ALLaM non-commercial.
- Among general models the same guide names Qwen3-8B (Apache 2.0, about 5-6 GB) as the strongest small multilingual option for Arabic and cites a 0.786 HELM Arabic average for Qwen3-235B — [PromptQuorum](https://www.promptquorum.com/ja/local-llms/best-arabic-local-llms-2026)

Hardware sizing
- Rule of thumb at 4-bit: 7-8B needs 6-8 GB, 13-14B needs 10-12 GB, 30-34B needs 20-24 GB, plus 2-4 GB headroom for context; 1-8B models run on CPU with 16-32 GB RAM, slowly — [Iternal, reviewed Dec 2026](https://iternal.ai/local-llm)
- Gemma 4 26B-A4B is about 16 GB at 4-bit and is said to run at roughly the speed of a 4B model — [Iternal](https://iternal.ai/local-llm); [Gemma 4 model card](https://ai.google.dev/gemma/docs/core/model_card_4.md)

### Inferences
- Tier (a), CPU-only small laptop: Gemma 4 E4B (128K context, image and audio input, native tools, but only 42 percent on Tau2) or Qwen3.5-4B/9B (Apache-2.0, BFCL-v4 0.50/0.66) for chat and extraction; Granite 4.1 3B as the Apache-2.0 alternative with long context. Tool calling at this tier is unreliable, so keep agent steps short, schema-constrained and backed by the deterministic mode. Use a dedicated sub-1B document model for OCR instead of asking the chat model to read pages (see section 5).
- Tier (b), 16 GB Apple Silicon or 8-12 GB VRAM: Gemma 4 12B (256K context, Tau2 69 percent, OmniDocBench 0.164, text+image+audio) is the best single all-rounder on published numbers; Granite 4.1 8B (Apache 2.0, BFCL-v3 68 percent) is the licence-safe alternative; gpt-oss-20b is a strong text-only tool caller where memory allows.
- Tier (c), 24 GB+ VRAM: Qwen3.8-27B (Apache 2.0, about 18 GB, 262K context, vision) as the default, with Qwen4-35B-A3B (about 21 GB, 1M context, video) as the newer option once runtime support settles; Gemma 4 31B has the best published document-parsing and tool-use numbers in the Gemma family; Granite 4.1 30B for a conservative Apache-2.0 choice; Fanar-2-27B as the Arabic specialist.
- For a cited-evidence product, measured hallucination matters more than headline intelligence: Muse Glimmer's 82 percent hallucination rate argues against it as a default despite the Apache licence, and the app should prefer models with published grounding or abstention behaviour and always verify quotes against stored source spans.
- The app should not bundle any weights. Show the licence string per model (Ollama's `/api/show` returns it) and let the user accept it, which also sidesteps the Gemma licence ambiguity.

### Gaps
- No smaller dense Qwen4 models were found; only the 35B-A3B is confirmed open as of late December 2026.
- Independent tool-calling benchmarks for Qwen3.8-27B and Qwen4-35B-A3B were not found; eWeek notes that Alibaba's Qwen3.8 claims lacked like-for-like comparisons.
- No Phi-5 or newer small Phi release could be confirmed; no laptop-class DeepSeek V4 or GLM-5 model was found.
- No published benchmark specifically on financial-PDF table extraction or citation grounding for these local models was found.
- Arabic support for Gemma 4 and Granite 4.1 is not stated explicitly on the pages read; Arabic quality of the small Qwen3.5 models was not benchmarked in the sources.

## 4. Retrieval inside SQLite: vector store, BM25, hybrid search, embedding models and rerankers

### Takeaway
For one user and tens of thousands of PDF pages, the simplest robust design is a single SQLite file holding documents, an FTS5 BM25 index and sqlite-vec vectors, fused with reciprocal rank fusion and optionally reranked; exhaustive (non-ANN) search with binary or int8 quantisation is fast enough at this scale, so no separate vector database is needed. Qwen3-Embedding-0.6B (Apache-2.0) and bge-m3 (MIT) are the strongest permissive multilingual embedders; Jina v3/v5 are non-commercial.

### Cited Findings
- A 2026 paper (scrydb) keeps documents, FTS5/BM25 and sqlite-vec embeddings in one SQLite file and fuses rankings with RRF; on an M2 MacBook Air, binary (Hamming) search over 523K documents took 81.5 ms, marginal cost is about 0.15 ms per 1,000 documents, exhaustive scanning is judged practical up to a few million documents, and Hamming search followed by int8 rescoring matched exhaustive int8 quality at about one fifth the latency; the best configuration trailed a full-precision Qwen3-Embedding-8B baseline by 0.006 nDCG@10 on eight BEIR sets — [arXiv 2608.24060](https://arxiv.org/pdf/2608.24060)
- sqlite-vec is pure C with no dependencies, dual Apache-2.0/MIT, still pre-v1 with breaking changes expected; it stores float, int8 and binary vectors in `vec0` virtual tables with metadata, auxiliary and partition-key columns; the repository contains IVF, DiskANN and rescore source files whose status the README does not describe; Mozilla is the main sponsor — [sqlite-vec GitHub](https://github.com/asg017/sqlite-vec)
- Rust crate versions: newest stable 0.1.9 (31 Mar 2026), newest pre-release 0.1.10-alpha.4 (18 May 2026); it builds with `cc` and tests against rusqlite — [sqlite-vec on docs.rs](https://docs.rs/crate/sqlite-vec/=0.1.7)
- sqlite-vss (Faiss-based) was abandoned by its author in favour of sqlite-vec; libSQL uses DiskANN with optional indexing; a vendor benchmark on 100k 384-dimension vectors measured a sqlite-vec full scan at about 68 ms on an M1 Pro — [Marco Bambini, vendor article](https://marcobambini.substack.com/p/the-state-of-vector-search-in-sqlite)
- LanceDB's Rust crate (0.37.1 in Aug 2026, newest 0.42.1 on 30 Nov 2026) pulls in Arrow 58, DataFusion 54, object_store and the lance crates, with docs.rs builds averaging about four to six minutes — [lancedb on docs.rs](https://docs.rs/crate/lancedb/0.37.1)
- Tantivy 0.26.0 is the current crate version seen — [tantivy on docs.rs](https://docs.rs/crate/tantivy/0.26.0/source)
- Embedding models (July 2026 table): nomic-embed-text-v1.5 (137M, 768d, 8,192 tokens, Apache-2.0); bge-m3 (568M, 1024d, 8,192 tokens, MIT, dense+sparse+multi-vector); Qwen3-Embedding 0.6B/4B/8B (1024/2560/4096d Matryoshka, 32K tokens, Apache-2.0, MMTEB 64.33/69.45/70.58); snowflake-arctic-embed-l-v2.0 (568M, Apache-2.0); granite-embedding-278m-multilingual (Apache-2.0, 12 languages, 512 tokens); jina-embeddings-v3 (CC-BY-NC-4.0) — [D-Central embeddings](https://d-central.tech/local-embedding-models/). Flag: jina-embeddings-v3 non-commercial.
- November 2026 snapshot: Qwen3-Embedding-8B ranks 4th on multilingual MTEB (70.58) and the 0.6B ranks 19th (64.34) and runs on CPU slowly; bge-m3 runs on CPU at modest volume; nomic v1.5 is the most-pulled Ollama embedder but Ollama builds cap it at 2K context — [Agentpedia, updated 28 Nov 2026](https://agentpedia.codes/blog/best-embedding-and-reranker-models-for-rag-agents-2026)
- jina-embeddings-v5-text (19 Feb 2026): small is 677M/1024d/32K tokens/119 languages/MMTEB 67.0, nano is 239M/768d/8K tokens/MMTEB 65.5, both CC BY-NC 4.0 with GGUF and MLX builds — [Jina](https://jina.ai/news/jina-embeddings-v5-text-distilling-4b-quality-into-sub-1b-multilingual-embeddings); commercial use needs a licence from Jina or Elastic — [Agentpedia](https://agentpedia.codes/blog/best-embedding-and-reranker-models-for-rag-agents-2026). Flag: non-commercial.
- Rerankers: Qwen3-Reranker 0.6B/4B/8B (Apache 2.0, 32K context, vendor MTEB-R 65.80/69.76/69.02); bge-reranker-v2-m3 (568M, Apache 2.0, MTEB-R 57.03); mxbai-rerank-v2 (Apache 2.0); jina-reranker-v3 (CC BY-NC 4.0) — [Agentpedia](https://agentpedia.codes/blog/best-embedding-and-reranker-models-for-rag-agents-2026). Flag: jina-reranker-v3 non-commercial.
- Granite Embedding Multilingual R2 covers 200+ languages with a smallest model of 97M parameters, Apache 2.0 — [IBM Research](https://research.ibm.com/blog/granite-4-1-ai-foundation-models)
- Running from Rust: fastembed 6.0.1 supports bge-m3 (dense and sparse), Qwen3-Embedding, EmbeddingGemma-300m, multilingual-e5 and bge-reranker-v2-m3 — [fastembed on docs.rs](https://docs.rs/crate/fastembed/6.0.1); llama-server offers `/v1/embeddings` and `/v1/rerank` — [llama-server README](https://raw.githubusercontent.com/ggml-org/llama.cpp/HEAD/tools/server/README.md); Ollama offers `/v1/embeddings` with a `dimensions` parameter but no rerank route — [Ollama OpenAI compatibility](https://docs.ollama.com/api/openai-compatibility.md)

### Inferences
- Scale check: tens of thousands of pages is roughly 100k-400k chunks. At the paper's measured 0.15 ms per 1,000 binary vectors that is 15-60 ms per query before rescoring, so brute force in sqlite-vec is comfortably interactive and ANN indexes (and their tuning and rebuild cost) are unnecessary.
- Design: rusqlite with bundled SQLite, FTS5 for BM25, sqlite-vec registered as an auto-extension, one `chunks` table keyed to page and bounding-box provenance, one `vec0` table with a binary column for first-pass and an int8 or float column for rescoring, RRF in SQL or Rust, optional cross-encoder rerank of the top 30-50. Store the embedding model id and dimension with every vector so that re-embedding is an explicit migration.
- Because sqlite-vec is pre-v1 and its newest published crate is an alpha from May 2026, isolate it behind a small trait; the fallback is vectors stored as BLOBs with an in-Rust brute-force scan (trivial at this scale) and FTS5-only search, which also serves the no-model deterministic mode.
- LanceDB is a poor fit for a small Tauri bundle (Arrow plus DataFusion dependency weight, second storage engine beside SQLite); Tantivy adds a second index to keep consistent with SQLite and is only worth it if FTS5 tokenisation proves inadequate for Arabic.
- Embedding default: a small multilingual model that is acceptable on CPU (multilingual-e5-small through fastembed, or the 97M Granite multilingual R2 if an ONNX export is available), with bge-m3 or Qwen3-Embedding-0.6B as the quality upgrade when a GPU or a local endpoint is present. Keep Matryoshka truncation in mind to cut storage.

### Gaps
- No licence or feature details were read for usearch or hnsw crates, and Tantivy's licence and Arabic tokenisation were not confirmed on the page fetched.
- FTS5 behaviour for Arabic (diacritics, tokeniser choice such as trigram versus unicode61) was not researched.
- EmbeddingGemma's licence was only seen as "license: gemma" in Hugging Face search listings, not on a fetched page; treat as Gemma-terms and verify. Flag pending verification.
- sqlite-vec's ANN index status and any release after May 2026 could not be read (GitHub releases page blocked).
- No head-to-head multilingual (Arabic plus English) retrieval benchmark for the small models was found.

## 5. Local document parsing, OCR and XBRL

### Takeaway
A permissive stack exists end to end: PDFium for text and rendering, PaddleOCR-family ONNX models or Tesseract for scans, Docling (MIT) for layout, tables and now XBRL/iXBRL, and sub-1B document VLMs (PaddleOCR-VL-1.6, GLM-OCR, Granite-Docling) for hard pages. The well-known alternatives carry strings: MuPDF/PyMuPDF is AGPL, Surya and Marker code is now Apache-2.0 but their weights are revenue-capped, and MinerU uses a custom licence.

### Cited Findings

PDF text, layout and rendering
- pdfium-render 0.9.8 (19 Dec 2026) binds PDFium dynamically by default (static optional), covers page rendering to bitmaps, text and image extraction, forms and annotations, and serialises all PDFium calls behind a mutex because PDFium is not thread-safe; prebuilt PDFium binaries come from bblanchon/pdfium-binaries and paulocoutinhox/pdfium-lib — [pdfium-render on docs.rs](https://docs.rs/crate/pdfium-render)
- pdf_oxide (MIT OR Apache-2.0) is a Rust-core extractor with text and layout, tables, Markdown/HTML output and an MCP server; its own benchmark table lists PyMuPDF as AGPL-3.0, pypdfium2 as Apache-2.0 and pdftext as GPL-3.0 — [pdf_oxide README](https://docs.rs/crate/pdf_oxide/0.3.77/source/README.md). Flag: PyMuPDF/MuPDF AGPL; pdftext GPL.
- LiteParse is an Apache-2.0 local parser from LlamaIndex; the same page warns that code licences and model-weight terms differ for Marker, Chandra and Surya — [LlamaIndex, updated 16 Nov 2026](https://www.llamaindex.ai/agents/liteparse-vs-chandra-marker-and-surya-open-source-parsing-and-commercial-use.md)

Toolkits and licences
- Docling 2.159.2 (23 Dec 2026): MIT code with models under their own licences, Python 3.10+, inputs include PDF, DOCX, PPTX, XLSX, HTML, images, email, audio and, recently, XBRL/iXBRL financial reports; optional OCR back ends easyocr, tesserocr, rapidocr and ocrmac; a Granite-Docling VLM pipeline; exports Markdown, HTML, DocTags and lossless JSON; ships an MCP server and docling-serve; advertises air-gapped local execution — [Docling on PyPI](https://pypi.org/pypi/docling)
- Licence survey checked 3 Oct 2026: Tesseract Apache 2.0; PaddleOCR (PP-OCRv5, PP-StructureV3) code and models Apache 2.0; PaddleOCR-VL-1.6 weights Apache 2.0; Docling MIT; DeepSeek-OCR 2 Apache 2.0; GLM-OCR SDK Apache 2.0 with MIT weights; RapidOCR Apache 2.0 with models converted from PaddleOCR; EasyOCR Apache 2.0 code; MinerU 4 under a "MinerU Open Source License" (Apache 2.0 plus extra terms: commercial licence above user or revenue thresholds, disclosure duty for online services) with the earlier MinerU2.5 model AGPL 3.0; Surya OCR 2 code Apache 2.0 with weights under a modified OpenRAIL-M; HunyuanOCR under a territory-restricted Tencent licence — [WikiDocs licence table](https://wikidocs.net/441164). Flag: MinerU, Surya weights, HunyuanOCR.
- Surya 2.5 (689M parameters): code Apache 2.0, weights free only for research, personal use and startups under 5 million US dollars funding/revenue; does OCR, layout with reading order and HTML tables; Arabic pass rate on its 91-language internal benchmark is 45.4 percent; CPU and Apple Silicon inference runs through llama-server or mlx_vlm — [Surya README](https://raw.githubusercontent.com/datalab-to/surya/HEAD/README.md). Flag: weights.
- Marker 2.2.1 (27 Nov 2026): code Apache 2.0, weights under the same modified OpenRAIL-M with the 5 million dollar threshold — [marker-pdf on PyPI](https://pypi.org/project/marker-pdf/). Flag: weights.
- Granite-Docling-258M: Apache 2.0, one small VLM emitting DocTags for layout, tables, equations and code; Arabic, Chinese and Japanese support is experimental — [IBM announcement](https://ibm.com/new/announcements/granite-docling-end-to-end-document-conversion)

Accuracy
- OmniDocBench v1.6 end-to-end leaderboard (README changelog to 11 Sep 2026): TeleOCR 1.2B 96.91; OvisOCR2 0.8B 96.47; PaddleOCR-VL-1.6 0.9B 96.34 (table TEDS 94.76); MinerU2.5-Pro 1.2B 95.75; GLM-OCR 0.9B 95.22; dots.ocr 3B 90.77; DeepSeek-OCR 2 3B 90.25; MinerU pipeline 86.47; olmOCR 7B 85.74; Marker pipeline 78.44 (table TEDS 65.77) — [OmniDocBench README](https://raw.githubusercontent.com/opendatalab/OmniDocBench/HEAD/README.md)
- PaddleOCR-VL-1.6 pairs the PP-DocLayoutV3 layout model with a 0.9B VLM (ERNIE-4.5-0.3B language model); 96.33 on OmniDocBench v1.6 and 91.71 TEDS on an in-house hard-table set — [arXiv 2606.03264](https://arxiv.org/pdf/2606.03264)
- General VLMs trail the specialists on this benchmark (Qwen3-VL-235B scores 89.78) — [OmniDocBench README](https://raw.githubusercontent.com/opendatalab/OmniDocBench/HEAD/README.md)

Rust OCR
- oar-ocr 0.12.0 (17 Dec 2026) implements PP-OCR detection and recognition (v4, v5 and v6 families), PP-StructureV3 and PP-DocLayout layout and table analysis and formula recognition on ONNX Runtime through `ort`, with a companion crate running PaddleOCR-VL-1.8 and other VLMs on candle; models can auto-download or load from local paths or embedded bytes; Arabic is not mentioned in its docs — [oar-ocr on docs.rs](https://docs.rs/crate/oar-ocr)

XBRL
- Arelle is Apache 2.0 and covers XBRL 2.1, Dimensions, Formula, Inline XBRL 1.1, xBRL-JSON/CSV, EDGAR and ESEF validation, with GUI, command-line, Python API and web-service interfaces — [Arelle GitHub](https://github.com/Arelle/Arelle)
- Rust XBRL crates exist on docs.rs (crabrl 0.1.0, xbrl-rs 0.3.0) but were only seen as search listings — [crabrl](https://docs.rs/crate/crabrl/latest); [xbrl-rs](https://docs.rs/crate/xbrl-rs/0.3.0)

### Inferences
- Default pipeline: PDFium text layer first (cheap, exact, gives character boxes for citations); pages with little or no text go to OCR; pages flagged as table-heavy or with broken reading order go to a document VLM if one is available. Keep page images and bounding boxes so every extracted claim can point back to a region.
- Usable from Rust without Python: pdfium-render, pdf_oxide, `ort`-based PP-OCR (oar-ocr or hand-rolled), llama-server for GGUF document VLMs. Usable as an optional sidecar: Docling (Python, large install), Arelle (Python), Tesseract (C++ binary plus language data).
- For financial tables, the specialist sub-1B VLMs beat both pipelines and large general VLMs on OmniDocBench; PaddleOCR-VL-1.6 and GLM-OCR are the permissive choices. Marker's 65.77 table TEDS and Surya's 45 percent Arabic pass rate make them weak fits here even before the weights licence.
- iXBRL is XHTML with tagged facts, so a small Rust extractor for `ix:nonFraction` and `ix:nonNumeric` facts plus contexts and units covers the common evidence case with no dependency; Arelle (or Docling's new XBRL input) is the fallback for full taxonomy validation.
- Avoid MuPDF/PyMuPDF and pdftext entirely in a permissively licensed app.

### Gaps
- PDFium's own licence was not stated on the pages read (pypdfium2 is listed as Apache-2.0 in one table); confirm from the PDFium repository.
- Arabic OCR quality was not confirmed for PP-OCRv5/v6, PaddleOCR-VL-1.6, GLM-OCR, Tesseract or the OS-native engines; the PaddleOCR-VL paper read gives no language list. Windows.Media.Ocr and Apple Vision Arabic support could not be verified from sources in this run. An Arabic financial-document test set is needed.
- Licences for olmOCR, dots.ocr, GOT-OCR, docTR, TeleOCR and OvisOCR2 were not confirmed.
- GGUF/llama.cpp availability for PaddleOCR-VL-1.6 and GLM-OCR was not confirmed.
- No source on poppler, lopdf or pdf.js licences was fetched in this run.

## 6. Agent plumbing: MCP, ACP, Agent Skills and local scheduling

### Takeaway
MCP's current specification is 2026-07-28, a breaking, stateless redesign; the official Rust SDK (rmcp 3.12.1, 2 Dec 2026) targets it and includes a child-process stdio client transport. Agent Skills is a stable, simple directory-plus-SKILL.md format with a published client integration guide, and ACP v1 is stable with v2 in preview. Scheduling while the app is closed has no first-party Tauri answer beyond autostart.

### Cited Findings

MCP
- The 2026-07-28 revision (previous: 2025-11-25) removes protocol sessions and the `initialize` handshake, puts protocol version and client capabilities in each request's `_meta`, adds a mandatory `server/discover` RPC (usable as a backward-compatibility probe on stdio), replaces server-initiated requests with a multi-round-trip pattern (`resultType: input_required`), moves Tasks to an official extension, requires `ttlMs`/`cacheScope` on list results, and removes SSE resumability — [MCP changelog](https://modelcontextprotocol.io/specification/2026-07-28/changelog.md)
- Roots, Sampling and Logging are deprecated (working for at least twelve months), as are HTTP+SSE and OAuth Dynamic Client Registration (in favour of Client ID Metadata Documents); a formal feature-lifecycle policy now exists — [MCP changelog](https://modelcontextprotocol.io/specification/2026-07-28/changelog.md)
- At release, TypeScript, Python, Go and C# SDKs were Tier 1 on the new spec and the Rust SDK supported it in beta; MCP Apps and Enterprise Managed Authorization are named extensions; MCP is a Linux Foundation project series — [MCP blog, 28 Jul 2026](https://blog.modelcontextprotocol.io/posts/2026-07-28/)
- rmcp 3.12.1 (2 Dec 2026): README links the 2026-07-28 spec; features include `client`, `server`, `macros`, `auth`, `elicitation`, `skills-fs`, `transport-child-process` (client-side stdio via `TokioChildProcess`), `transport-io` and streamable-HTTP client and server; depends on Tokio 1 — [rmcp on docs.rs](https://docs.rs/crate/rmcp/3.12.1)
- Official local-server guidance: a stdio server is an ordinary child process sharing the client's trust domain, inheriting environment variables and file access; clients with one-click install must show the exact command first (SEP-1024); recommended controls are pinned versions and provenance checks, treating tool descriptions as untrusted input and re-prompting when definitions change, running third-party servers in a container or sandbox, per-server scoped credentials from the OS secret store, narrow read-only directory grants, and denied or allowlisted network egress with logging; binding to 127.0.0.1 is not an authentication boundary — [MCP local server security](https://modelcontextprotocol.io/docs/2026-07-28/tutorials/security/local-server-security.md)
- llama-server (stdio servers configured at launch) and LM Studio (locally configured servers used by its stateful chat endpoint) can themselves act as MCP hosts for their own chat surfaces — [llama-server README](https://raw.githubusercontent.com/ggml-org/llama.cpp/HEAD/tools/server/README.md); [LM Studio 0.4.0 blog](https://lmstudio.ai/blog/0.4.0)

ACP
- 2026 timeline: registry released 9 Mar; Rust and TypeScript SDKs reached 1.0 on 25 Jun; elicitation stabilised 22 Jul; v2 published as Draft 20 Jul and moved to Preview 20 Nov; subagent sessions and plan operations stabilised 20 Nov; session options stabilised 15 Dec; a transports working group for WebSockets and HTTP was announced in April — [ACP updates](https://agentclientprotocol.com/updates.md)

Agent Skills
- A skill is a directory with a required `SKILL.md` (YAML front matter then Markdown) and optional `scripts/`, `references/`, `assets/`; required fields are `name` (max 64 chars, lowercase letters, digits and hyphens, must match the directory) and `description` (max 1024 chars); optional `license`, `compatibility`, `metadata` and experimental `allowed-tools`; a `skills-ref validate` tool exists — [Agent Skills specification](https://agentskills.io/specification.md)
- Client guide: scan project and user scopes including the cross-client `.agents/skills/` convention (some clients also read `.claude/skills/`); project skills override user skills; parse leniently; disclose only name and description at session start (about 50-100 tokens each), load the body on activation by file read or a dedicated `activate_skill` tool with an enum of names, list bundled resources without reading them, gate project-level skills on folder trust, protect activated skill text from context compaction and de-duplicate activations — [Agent Skills client guide](https://agentskills.io/client-implementation/adding-skills-support.md)
- Dexter, the MIT-licensed financial research agent, runs on Bun with task planning, self-validation, a JSONL scratchpad and optional Ollama support — [Dexter README](https://cdn.jsdelivr.net/gh/virattt/dexter@main/README.md)

Scheduling
- Tauri's autostart plugin launches the app at login (macOS LaunchAgent option shown) and can pass launch arguments; permissions are `autostart:allow-enable`, `allow-disable`, `allow-is-enabled` — [Tauri autostart plugin](https://v2.tauri.app/de/plugin/autostart/)
- Tauri 2.13.0 extended tray icons (show menu at cursor, right-click behaviour, native icons) — [tauri 2.13.0 release notes](https://v2.tauri.app/release/tauri/v2.13.0/)
- AnythingLLM shipped agent scheduling releases in 2026 — [OpenAlternative](https://openalternative.co/blog/best-local-llm-tools)

### Inferences
- MCP client plan: use rmcp with `client` and `transport-child-process`; speak 2026-07-28 first and fall back to the 2025-11-25 handshake for older servers (use `server/discover` as the probe). Do not build on Sampling or Roots; pass directories as tool arguments.
- Security posture for a financial tool: no MCP servers enabled by default; show the full command and environment before first launch; pin and hash tool definitions and re-prompt on change; pass each server only its own secrets from the keychain; default third-party servers to no network unless the user adds destinations to the same egress allowlist the app uses.
- Skills are cheap to support: a Rust loader (walk directories, parse front matter with a YAML crate, build a catalogue, expose `activate_skill`) with built-in skills shipped as app resources and user skills under `~/.agents/skills/`. Script execution should be off unless the user enables it per skill.
- ACP is optional: it matters only if the workbench should be drivable from editors such as Zed or should host external coding agents; v1 is the line to target.
- Scheduling options, from most to least robust for "runs while the app is closed": an OS scheduler entry (Windows Task Scheduler, launchd agent, systemd user timer) that starts the same binary in a headless `--run-job <id>` mode; or autostart plus tray with an in-process scheduler (simpler, but only runs while the tray process is alive). Jobs must respect the same egress policy and write to the same audit log.

### Gaps
- Current tier of the Rust SDK and whether rmcp 3.12 still negotiates 2025-11-25 automatically were not confirmed.
- What rmcp's `skills-fs` feature does was not read.
- No authoritative source on OS-scheduler integration from Tauri was fetched; community crates (tauri-plugin-schedule-task 0.1.0, tauri-plugin-background-service 0.5.3) were seen only as listings and not evaluated.
- The ACP crate version on docs.rs (a 2.0.0 listing was seen) and the list of supporting clients were not verified.

## 7. Tauri v2 specifics: versions, sidecars, capabilities, updater, secrets, SQLite, signing

### Takeaway
Tauri is at 2.13.1 (12 Dec 2026) with MSRV 1.92; its updater works against a static `latest.json` on GitHub Releases with mandatory signatures, so no vendor account is needed for updates. The hard problem is OS trust: unsigned Windows builds hit SmartScreen and can be blocked outright by Smart App Control, and macOS needs a paid Developer ID plus notarisation for a clean first run. Secrets belong in the OS keychain through the `keyring` crate.

### Cited Findings

Versions and 2026 changes
- tauri and tauri-cli 2.13.1 were released 12 Dec 2026; `@tauri-apps/api` 2.13.0 on 28 Nov 2026 — [Tauri core releases](https://v2.tauri.app/release/core/)
- 2.13.0 (28 Nov 2026): MSRV 1.92, wry 0.58, tao 0.38, new tray and menu APIs, browsing profiles, `resolve_external_bin`, a `url-pattern` feature for URL scopes, a Linux `linux-ksni` tray feature, and apps now load from `tauri://localhost/` with a trailing slash on macOS, iOS and Linux — [tauri 2.13.0 release notes](https://v2.tauri.app/release/tauri/v2.13.0/)
- 2.12 (26 Sep 2026): Windows 7 support dropped, MSRV raised to 1.90 under a "stable minus three" policy, a webview permission-request handler (`on_permission_request`), and Android build changes — [Tauri 2.12 announcement](https://v2.tauri.app/de/blog/tauri-2.12/)
- Plugin MSRVs can run ahead of core: the autostart plugin page lists Rust 1.94 or later, while core 2.13.0 states 1.92 — [Tauri autostart plugin](https://v2.tauri.app/de/plugin/autostart/); [tauri 2.13.0 release notes](https://v2.tauri.app/release/tauri/v2.13.0/)

Capabilities
- Capability files live in `src-tauri/capabilities`, bind named windows or webviews to permissions, can be platform-specific and can grant remote URLs access to commands (off by default); they limit damage from a compromised front end but do not protect against malicious or careless Rust code, lax scopes, WebView zero-days or supply-chain compromise — [Tauri capabilities](https://v2.tauri.app/security/capabilities/)

Updater
- Signature verification is mandatory and cannot be disabled; keys come from `tauri signer generate`; config needs `pubkey`, `endpoints` and `bundle.createUpdaterArtifacts`; a static JSON with `version` and per-platform `url` plus `signature` is enough, for example `https://github.com/<user>/<repo>/releases/latest/download/latest.json`, which tauri-action can generate; TLS is enforced in production; Windows install mode defaults to `passive` — [Tauri updater plugin](https://v2.tauri.app/plugin/updater/)

Secrets
- keyring 4.2.0 (29 Aug 2026), Apache-2.0 OR MIT, covers macOS/iOS, Windows, Linux Secret Service and keyutils, and Android through separate store crates on top of `keyring-core`; apps are advised to depend on keyring-core plus the specific stores they need — [keyring on docs.rs](https://docs.rs/crate/keyring/4.2.0)
- tauri-plugin-stronghold 2.4.0 stores secrets in an IOTA Stronghold snapshot file with an Argon2-derived key — [tauri-plugin-stronghold on docs.rs](https://docs.rs/tauri-plugin-stronghold)
- A community plugin, tauri-plugin-keyring-store 0.3.2 (MIT OR Apache-2.0), mirrors the Stronghold JavaScript API on top of the OS credential store and has a migration guide from Stronghold — [tauri-plugin-keyring-store README](https://docs.rs/crate/tauri-plugin-keyring-store/latest/source/README.md)

SQLite
- tauri-plugin-sql is built on sqlx, is driven from JavaScript (`Database.load`, `db.execute`) with Rust-defined migrations; 2.4.0 dates from 4 Apr 2026 and newer 2.7.0 and 3.0.0-alpha versions are listed — [tauri-plugin-sql on docs.rs](https://docs.rs/crate/tauri-plugin-sql/2.4.0)
- SQLCipher Community Edition is BSD-style and requires attribution and reproduction of the licence in the app's interface or materials; commercial and enterprise editions add performance, packages and support — [Zetetic SQLCipher licence](https://www.zetetic.net/sqlcipher/license)

Windows trust
- SmartScreen judges publisher reputation and file-hash reputation; EV certificates no longer bypass it; unsigned files must rebuild reputation from zero for every version; Microsoft recommends Artifact Signing (from 9.99 US dollars a month, identity validation, no hardware token) or the Microsoft Store, whose apps are never subject to the download warning; reputation can take weeks and hundreds of clean installs — [Microsoft Learn, SmartScreen reputation](https://learn.microsoft.com/windows/apps/package-and-deploy/smartscreen-reputation)
- Smart App Control checks every loaded module, blocks unknown unsigned executables and DLLs, accepts only signatures chaining to Microsoft's trusted root programme, cannot be satisfied by a signed stub that drops unsigned code, and since April 2026 can be re-enabled after being turned off — [text/plain, 28 Apr 2026](https://textslashplain.com/2026/04/28/smart-app-control/)
- Azure Artifact Signing needs a paid Azure subscription, validates organisations or individuals (individuals through Verified ID and a face check), offers no EV certificates, and does not grant instant SmartScreen reputation — [Artifact Signing FAQ](https://learn.microsoft.com/en-us/azure/artifact-signing/faq)
- SignPath Foundation signs for free if every component is under an OSI-approved licence without commercial dual-licensing, there are no proprietary components, the project is maintained and already released, binaries come from automated builds of the public source, the site carries a code-signing policy with roles and a privacy statement, the team uses MFA, and any data transmission is disclosed and can be disabled; the certificate names SignPath Foundation as publisher — [SignPath Foundation terms](https://signpath.org/terms)

macOS trust
- Tauri's guide: distribution outside the App Store needs a Developer ID Application certificate from a paid account (99 US dollars a year) and notarisation; free accounts cannot notarise; ad-hoc signing (`signingIdentity: "-"`) is possible and relevant because Apple Silicon requires signatures on downloaded code, but users may still have to approve the app in Privacy and Security — [Tauri macOS signing](https://v2.tauri.app/distribute/sign/macos/)
- Tests on macOS Tahoe 26.6.1: quarantined unsigned apps were blocked; quarantined ad-hoc-signed apps were sent to the Trash unless the user had enabled the hidden "Anywhere" setting via `spctl --master-disable`; non-quarantined ad-hoc apps opened without warning — [Eclectic Light, 11 Aug 2026](https://eclecticlight.co/2026/08/11/how-can-you-run-code-that-hasnt-been-notarised/)

### Inferences
- Use rusqlite in the Rust core, not tauri-plugin-sql: the plugin exposes SQL to the webview and rides on sqlx, whereas sqlite-vec, FTS5 and optional SQLCipher all assume direct control of the SQLite build and extension loading. Keep all database access behind typed Tauri commands.
- Capabilities do not stop the Rust core from opening sockets. "Local-only" therefore has to be enforced in Rust (a single HTTP client wrapper with an allowlist) and reinforced with a strict CSP `connect-src` in the webview and no remote-URL capabilities.
- Secrets: `keyring-core` plus the three desktop stores; never write API keys into SQLite or config. Stronghold adds a password prompt and a second encrypted file with no clear benefit for a few API keys.
- Encryption at rest: default to relying on OS full-disk encryption and offer SQLCipher as an opt-in "locked workspace" (BSD-style licence with an attribution screen), since it changes the SQLite build and must be tested with sqlite-vec.
- Sidecars multiply signing work: every bundled executable (llama-server, Tesseract, Python) must be signed and notarised with the app, and unsigned sidecar DLLs are exactly what Smart App Control blocks. This is another reason to keep the default bundle to one Rust binary plus PDFium and ONNX Runtime libraries.
- Signing path for a no-budget open-source project: Windows via SignPath Foundation if the licence choice qualifies (see section 8), otherwise Artifact Signing at about 10 dollars a month, otherwise ship unsigned with checksums, winget and clear instructions and accept SmartScreen warnings and Smart App Control blocks. macOS has no free equivalent: budget the 99 dollars a year, or ship ad-hoc signed builds with a documented `xattr`-removal or Homebrew route and expect friction.

### Gaps
- Whether Stronghold is formally deprecated was not confirmed on the pages read.
- Country and tenure eligibility for Artifact Signing individual validation was not on the FAQ; it must be checked in the quickstart prerequisites for the author's country.
- No measured Tauri bundle sizes were found. The Tauri blog index was blocked, so 2026 announcements other than 2.12 were not read.
- The exact SQLCipher clause count and the rusqlite `bundled-sqlcipher` feature were not confirmed from a fetched page.
- Whether Microsoft Store publication is free for individuals and acceptable for a sidecar-carrying Tauri app was not confirmed.
- The standard macOS "Open Anyway" flow for un-notarised apps in macOS 26 was not described in the source read.

## 8. Open-source licensing for the app itself and obligations from bundled components

### Takeaway
Comparable local-AI and finance projects split three ways: permissive (Jan Apache-2.0, AnythingLLM MIT, Dexter MIT, Ollama and llama.cpp MIT), copyleft with a commercial option (OpenBB AGPL), and source-available with brand or non-compete terms (Open WebUI, fair source). For this project Apache-2.0 is the lowest-friction choice (explicit patent grant, compatible with free code-signing programmes and corporate policies), while AGPL plus a contributor agreement is the standard route if the author wants to force competitors to share changes and sell exceptions.

### Cited Findings
- Licence mechanics: MIT has no explicit patent grant; Apache 2.0 includes an explicit patent licence from contributors; GPL is strong copyleft at project level; AGPL extends that to network use; MPL 2.0 is weak copyleft at file level; SSPL is source-available and rejected by OSI; BUSL restricts commercial use until a timed conversion to open source; dual licensing pairs an open licence with a commercial one — [TechCrunch licence guide](https://techcrunch.com/2025/01/12/open-source-licenses-everything-you-need-to-know/)
- Fair Source (Sentry's term) allows reading, running, modifying and distributing code subject to a simple non-compete with eventual conversion to open source; Sentry moved from BSD to BSL and then to its own FSL, and presents Fair Source as distinct from open source — [Sentry blog, 17 Mar 2026](https://blog.sentry.io/fair-source-software-in-the-ai-age)
- OpenBB moved its main repository to AGPL on 15 May 2024 and offers a commercial licence for those who modify and distribute or host without sharing source — [OpenBB blog](https://openbb.co/blog/license-change-openbb-platform-goes-agpl/)
- Open WebUI was BSD-3-Clause through v0.6.5; from v0.6.6 (19 Apr 2025) the licence forbids removing or altering its branding except for deployments of 50 or fewer users, written permission or a paid enterprise licence; new contributions need a CLA; the project itself says the newer licence is not OSI-approved — [Open WebUI licence](https://docs.openwebui.com/license.md). Flag: not open source by OSI's definition.
- Jan changed from AGPL to Apache-2.0 in May 2025; AnythingLLM is MIT; LocalAI is MIT; vLLM is Apache-2.0; LM Studio's app is proprietary — [OpenAlternative](https://openalternative.co/blog/best-local-llm-tools)
- Zed removed AGPL from its core repository in 2026 in favour of GPL-3.0, citing corporate bans on AGPL software (Google's is named); its GPUI framework stays Apache 2.0 — [AlphaSignal, 28 May 2026](https://alphasignal.ai/news/zed-drops-agpl-to-unblock-enterprise-developers-banned-from-using-it)
- Dexter is MIT — [Dexter README](https://cdn.jsdelivr.net/gh/virattt/dexter@main/README.md)
- Tauri's official SQL plugin is licensed MIT or MIT/Apache 2.0 under The Tauri Programme within The Commons Conservancy — [tauri-plugin-sql on docs.rs](https://docs.rs/crate/tauri-plugin-sql/2.4.0)
- SignPath Foundation's free signing requires an OSI-approved licence without commercial dual-licensing and no proprietary components — [SignPath Foundation terms](https://signpath.org/terms)
- Components with obligations or restrictions: PyMuPDF AGPL-3.0 and pdftext GPL-3.0 — [pdf_oxide README](https://docs.rs/crate/pdf_oxide/0.3.77/source/README.md); Surya and Marker weights under a modified OpenRAIL-M with a 5 million dollar cap — [Surya README](https://raw.githubusercontent.com/datalab-to/surya/HEAD/README.md), [marker-pdf on PyPI](https://pypi.org/project/marker-pdf/); MinerU custom licence — [WikiDocs licence table](https://wikidocs.net/441164); Jina embeddings and reranker CC BY-NC — [Agentpedia](https://agentpedia.codes/blog/best-embedding-and-reranker-models-for-rag-agents-2026); CrabNebula's LLM plugin PolyForm Noncommercial — [CrabNebula docs](https://docs.crabnebula.dev/plugins/llm/); SQLCipher attribution — [Zetetic](https://www.zetetic.net/sqlcipher/license)
- Model weights are licensed separately from code: Docling states its MIT licence covers the codebase while models keep their own licences — [Docling on PyPI](https://pypi.org/pypi/docling); the same split applies to Surya, Marker and LiteParse's ecosystem — [LlamaIndex](https://www.llamaindex.ai/agents/liteparse-vs-chandra-marker-and-surya-open-source-parsing-and-commercial-use.md)

### Inferences
- Comparison for this project (not legal advice):
  - MIT: simplest, no patent grant, anyone can close and resell. Author can sell a commercial edition freely.
  - Apache-2.0: as permissive, adds patent grant and patent-retaliation clause, NOTICE handling; preferred by enterprises. Author can add proprietary modules (open core). Compatible with SignPath only if no proprietary components ship in the signed build and there is no commercial dual licence.
  - MPL-2.0: changes to existing files must be published, new files can be proprietary; a middle path that protects the core without scaring corporate users; includes a patent grant. Linking into a larger proprietary app is allowed.
  - AGPL-3.0: strongest protection against closed forks and hosted clones; needs a CLA (not just DCO) if the author wants to sell exceptions or a commercial edition; triggers corporate bans (the Zed case) and conflicts with SignPath's "no commercial dual-licensing" rule if exceptions are sold.
  - FSL/BSL-style: protects against competitors directly but is not open source, forfeits OSI-only programmes such as SignPath and invites the kind of backlash Open WebUI saw; conversion clauses delay rather than remove the restriction.
- A local-only desktop app gains little from AGPL's network clause, since there is no hosted service to protect; GPL-3.0 or MPL-2.0 gives the same copyleft effect for distributed binaries. The realistic choice is Apache-2.0 with a trademark policy (protect the name and logo separately, which is what Open WebUI tried to do through the licence) versus MPL-2.0 if file-level reciprocity is wanted.
- Contributor terms: DCO sign-off is enough for a pure Apache/MIT/MPL project. A CLA or copyright assignment is needed only if the author wants the right to relicense or dual-license contributions later; decide this before the first outside contribution.
- Keeping the dependency set permissive is achievable with the stack in sections 4-5. Projects avoid copyleft and restricted components by (1) choosing permissive equivalents (PDFium for MuPDF, PaddleOCR family for Surya), (2) never bundling weights and letting users download models under the model's own licence with the licence shown, and (3) talking to optional tools over a process boundary or HTTP (OpenAI-compatible endpoint, MCP) instead of linking them. Point 3 reduces but does not automatically remove copyleft obligations if the app distributes the GPL/AGPL binary itself; not distributing it is the clean answer.
- If SQLCipher is shipped, add its licence text to an About/licences screen; generate a third-party licence listing from the Cargo and npm trees for the same screen.

### Gaps
- Tauri core's own licence was not read directly in this run (only an official plugin's licence was seen).
- The FSL's exact terms (conversion period and target licence) were not on the Sentry page read.
- OpenBB's contributor-agreement practice and whether its current product line still uses AGPL in late 2026 were not checked.
- No legal source on aggregation versus derivative work for sidecar-bundled AGPL binaries was consulted.
- Dexter's use of the Agent Skills format was not confirmed by its README.

## 9. Privacy and "local-only" engineering patterns

### Takeaway
Credible local-only claims come from enforcement plus disclosure: one network choke point in the Rust core with a deny-by-default allowlist and a user-visible log, a documented list of every feature that can touch the network, no telemetry, and verifiable releases (signed, with SBOM and provenance). Every convenience in this stack that auto-downloads something (models, runtimes, updates, catalogues) is a place where such claims quietly break.

### Cited Findings
- MCP's local-server guidance recommends knowing each process's expected destinations, running with no network where none is needed, and otherwise an egress proxy or firewall with a domain allowlist that logs attempts outside it; it also warns that listening on 127.0.0.1 is not an authentication boundary and that local HTTP components need real authentication and origin validation — [MCP local server security](https://modelcontextprotocol.io/docs/2026-07-28/tutorials/security/local-server-security.md)
- Tauri capabilities constrain the webview, not the Rust core — [Tauri capabilities](https://v2.tauri.app/security/capabilities/)
- Ollama documents a local-only switch (`disable_ollama_cloud` / `OLLAMA_NO_CLOUD=1`) and states that locally run prompts are not visible to it — [Ollama FAQ](https://docs.ollama.com/faq.md#how-do-i-disable-ollama-cloud-features)
- LM Studio publishes an explicit page separating what works offline (chat, document chat, local server) from what connects (model search and download, runtime downloads, update checks at launch) — [LM Studio offline docs](https://lmstudio.ai/docs/app/offline.md)
- A review of Jan repeats the "never phones home" claim while also noting that v0.7.9 fetches the model catalogue at start-up — [Jan review](https://dev.to/jovan_chan_9500711396d4e6/jan-ai-review-2026-13ei)
- Implicit network use in candidate components: fastembed downloads models from Hugging Face on first use unless given local files — [fastembed on docs.rs](https://docs.rs/crate/fastembed/6.0.1); Foundry Local downloads models on first run — [Foundry Local GA blog](https://devblogs.microsoft.com/foundry/foundry-local-ga/); oar-ocr has an optional auto-download feature — [oar-ocr on docs.rs](https://docs.rs/crate/oar-ocr); the Tauri updater contacts its endpoints over enforced TLS — [Tauri updater plugin](https://v2.tauri.app/plugin/updater/)
- SignPath's programme requires that any transmission of user data be described in a privacy policy, shown at install and be possible to disable — [SignPath Foundation terms](https://signpath.org/terms)
- A 2026 Rust supply-chain recipe: pin the toolchain, commit `Cargo.lock`, build with `--locked`, set `SOURCE_DATE_EPOCH`, strip path leaks, keep build scripts deterministic and offline, rebuild twice and compare hashes, gate dependencies with cargo-vet (review) and cargo-audit (known CVEs), publish a CycloneDX SBOM from cargo-cyclonedx, and sign artefacts keylessly with cosign recorded in Rekor — [Kunal Ganglani, Rust reproducible builds](https://www.kunalganglani.com/blog/rust-reproducible-builds-sbom.md)
- The MCP guidance also treats SBOMs and build attestations as the way to answer "which machines run the affected version" and notes regulatory pressure such as the EU Cyber Resilience Act — [MCP local server security](https://modelcontextprotocol.io/docs/2026-07-28/tutorials/security/local-server-security.md)

### Inferences
- Pattern for the app: a single `EgressGate` in Rust that every outbound request must pass (LLM endpoints, model downloads, updater, MCP HTTP servers); default policy allows loopback only; any other host needs an explicit allowlist entry created by a user action; every attempt, allowed or denied, is appended to an egress log table shown in the UI with host, purpose, bytes and time. Lint the Rust tree in CI so that no crate constructs its own HTTP client outside the gate, and disable auto-download features (`fastembed` user-defined models, oar-ocr without `auto-download`).
- An "offline mode" toggle should hard-deny everything except loopback, and update checks should be manual by default so a fresh install makes zero network requests. State this as a testable guarantee and ship an integration test that runs the app under a network-denied sandbox.
- Loopback is not automatically safe: a "local" endpoint URL may point to a LAN or cloud host, so the UI should label endpoints as loopback, LAN or internet and treat the last two as egress.
- Any app-managed llama-server should bind to 127.0.0.1 on a random port with an API key, since other local processes and browser pages can reach loopback ports.
- Communicating guarantees credibly: a short "what connects and when" page modelled on LM Studio's, the visible egress log, no analytics SDKs in the dependency tree (provable from the SBOM), signed releases with checksums and build provenance from public CI, and reproducible-build instructions. Avoid absolute slogans that a start-up catalogue fetch would falsify.
- Code signing changes the final bytes, so reproducibility claims should target the unsigned artefacts and publish their hashes alongside the signed ones.

### Gaps
- No source specific to GitHub artifact attestations, cargo-auditable or SLSA levels for Tauri bundles was read; the recipe cited is a general Rust one.
- No published example of a Tauri app implementing a user-visible egress log was found.
- Whether WebView2/WKWebView make any background network requests of their own (for example SmartScreen or component updates) in a default Tauri app was not researched.

## 10. Recommended default stack (one primary and one fallback per layer)

### Takeaway
Keep the shipped app to one Rust binary plus PDFium, ONNX Runtime and SQLite, with everything generative reached through an OpenAI-compatible endpoint that is either the user's own runtime or an on-demand llama-server; every recommended component is MIT, Apache-2.0 or BSD-style. All choices below are this researcher's synthesis from the findings in sections 1-9.

### Cited Findings
- llama-server offers chat with schema-constrained output, tools, embeddings, reranking, multimodal input, router mode and `/props` capability reporting under MIT — [llama-server README](https://raw.githubusercontent.com/ggml-org/llama.cpp/HEAD/tools/server/README.md); [Inference engine matrix](https://kooshapari.github.io/hwLedger/research/03-inference-engine-matrix)
- Red Hat recommends llama.cpp-based tools for single-user laptops — [Red Hat Developer](https://developers.redhat.com/articles/2026/06/15/llamacpp-vs-vllm-choosing-right-local-llm-inference-engine)
- fastembed (Apache-2.0) runs permissive multilingual embedders and bge-reranker-v2-m3 in-process with offline loading — [fastembed on docs.rs](https://docs.rs/crate/fastembed/6.0.1)
- FTS5 plus sqlite-vec plus RRF in one SQLite file is fast and accurate at up to hundreds of thousands of documents on a laptop — [arXiv 2608.24060](https://arxiv.org/pdf/2608.24060)
- PaddleOCR-family models and Docling are permissively licensed, and PaddleOCR-VL-1.6 and GLM-OCR lead the permissive entries on OmniDocBench v1.6 — [WikiDocs licence table](https://wikidocs.net/441164); [OmniDocBench README](https://raw.githubusercontent.com/opendatalab/OmniDocBench/HEAD/README.md)
- rmcp 3.12.1 targets MCP 2026-07-28 with a child-process client transport — [rmcp on docs.rs](https://docs.rs/crate/rmcp/3.12.1)
- Tauri 2.13.1 is current; its updater needs only a static JSON on GitHub Releases — [Tauri core releases](https://v2.tauri.app/release/core/); [Tauri updater plugin](https://v2.tauri.app/plugin/updater/)
- keyring 4.2.0 is the maintained cross-platform OS credential-store crate — [keyring on docs.rs](https://docs.rs/crate/keyring/4.2.0)

### Inferences
Layer by layer (primary, then fallback, then reason):
- App shell: Tauri 2.13.x with Rust 1.92+, React/TypeScript; no fallback needed. Reason: current stable line with tray, sidecar path resolution and permission handler.
- LLM access: any OpenAI-compatible endpoint detected and probed (Ollama, LM Studio, llama-server, Jan, LocalAI); fallback the existing deterministic no-model mode. Reason: already built, no account, user keeps their runtime.
- Managed runtime (opt-in): app-downloaded llama-server from upstream releases (CPU, Vulkan or CUDA build chosen by hardware), bound to loopback with a key, run in router mode; fallback guided set-up of Ollama with `OLLAMA_NO_CLOUD=1` and a raised context length. Reason: widest API surface, MIT, crash-isolated, no C++ in the app build, nothing heavy in the installer.
- Default chat/extraction models (downloaded by the user, licence shown): tier (a) Gemma 4 E4B or Qwen3.5-4B/9B; tier (b) Gemma 4 12B, fallback Granite 4.1 8B; tier (c) Qwen3.8-27B, fallback Gemma 4 31B or Granite 4.1 30B; Arabic specialist Fanar-2-27B. Reason: published tool-use and document scores, long context, Apache-2.0 for the Qwen and Granite picks; Gemma licence to be re-verified.
- Embeddings: in-process `ort`/fastembed with a small multilingual model on CPU; fallback the endpoint's `/v1/embeddings` (bge-m3 or Qwen3-Embedding-0.6B). Reason: works with no runtime installed, permissive, offline-loadable.
- Reranking (optional): bge-reranker-v2-m3 in-process; fallback llama-server `/v1/rerank` with Qwen3-Reranker-0.6B. Reason: Apache 2.0 and multilingual.
- Store and search: rusqlite with FTS5 and sqlite-vec (binary first pass, int8/float rescoring, RRF); fallback BLOB vectors with in-Rust brute force and FTS5-only. Reason: one file, backup-friendly, no ANN tuning, survives sqlite-vec API churn.
- PDF: pdfium-render with a bundled PDFium library; fallback pdf_oxide. Reason: permissive, character boxes for citations, rendering for OCR and page previews.
- OCR: PP-OCR ONNX models through `ort`; fallback Tesseract as an optional download with English and Arabic data. Reason: Apache 2.0, CPU-friendly, no Python.
- Hard pages and tables (opt-in): PaddleOCR-VL-1.6 or GLM-OCR through the model endpoint if runnable there; fallback Docling as an optional Python sidecar (also gives XBRL/iXBRL and Office formats). Reason: best permissive accuracy; Docling is MIT but heavy, so keep it out of the default bundle.
- XBRL/iXBRL: built-in Rust iXBRL fact extractor; fallback Arelle CLI (Apache 2.0) or Docling's XBRL input for validation-grade parsing.
- Agents and tools: built-in Rust tools plus rmcp client over stdio with consent, pinning and per-server secrets; fallback no external servers. Skills: SKILL.md loader reading app resources and `~/.agents/skills/`; fallback built-in skills only.
- Scheduling: OS scheduler entry invoking a headless job mode of the same binary; fallback tray plus autostart with an in-process scheduler.
- Secrets: keyring-core with the Windows, macOS and Secret Service stores; fallback session-only keys held in memory when no keychain exists (headless Linux).
- Encryption at rest: OS full-disk encryption by default; opt-in SQLCipher Community Edition with attribution.
- Updates: Tauri updater against GitHub Releases `latest.json`, manual check by default and routed through the egress gate; fallback manual download with published checksums.
- Signing: Windows SignPath Foundation if eligible, fallback Azure Artifact Signing; macOS Developer ID plus notarisation, fallback ad-hoc signing with documented steps.
- Licence: Apache-2.0 with DCO and a separate trademark policy; fallback MPL-2.0 if file-level reciprocity is wanted. AGPL plus CLA only if selling licence exceptions becomes the business model, accepting the loss of SignPath eligibility and some corporate users.
- Privacy: single Rust egress gate, loopback-only default, visible egress log, no telemetry, SBOM and signed provenance per release.

### Gaps
- None of the recommended combinations was built or measured in this run: bundle size, cold-start time, CPU embedding throughput on a small Windows laptop and `ort` version alignment between fastembed and any OCR crate all need a spike.
- Arabic performance of the default embedder, FTS5 tokeniser, OCR model and small chat models is the least-verified part of the stack and needs a small bilingual evaluation set of real financial filings before defaults are fixed.
- Pages blocked during research and therefore unread: https://v2.tauri.app/blog/ (Tauri blog index) and https://github.com/asg017/sqlite-vec/releases (sqlite-vec release notes).
