# 0010: Optional local AI with `mistral.rs`

- **Status**: Proposed
- **Date**: 2026-12-21

## Context and problem

KAAP wants to offer reading assistance features, in particular the translation and summary of mails, without ever sending the content of messages off the user's machine. Since mails are encrypted at rest and decrypted locally, any AI feature must respect the same local-first and strict privacy principles. The integration must also stay compatible with the 100% Rust cross-platform target (Linux, Windows, macOS) and must neither weigh down nor penalize modest machines.

## Decision

The implementation of this feature is planned after a working mail client is obtained (synchronization, encrypted storage and display operational), according to the following principles:

1. **Optional feature disabled by default**: local AI is inactive at installation and must be enabled explicitly by the user in the settings.
2. **`mistral.rs` inference engine**: use of `mistral.rs` (pure Rust, based on `candle`), leveraging the quantized `GGUF` formats, with execution on CPU by default and GPU acceleration (CUDA or Metal) when it is available. This choice preserves a 100% Rust stack and simple builds on the three desktop systems.
3. **Hexagonal port and isolated adapter crate**: definition of a port in `kaap-core` (for example a `LanguageModel` trait exposing `translate` and `summarize` returning a stream of tokens) and implementation of the engine in a future `kaap-ai` adapter crate. Neither `kaap-core` nor `kaap-domain` may import `kaap-ai`, a rule that will have to be enforced by `xtask check-arch`.
4. **Target model**: multilingual model of 3 to 4 billion parameters, quantized to 4 bits (about 2 to 3 GB). The exact choice of the model is postponed to implementation time.
5. **On-demand download with no inclusion in the installer**: the model weights are never shipped in the binary or in the installer. They are downloaded on demand into the local data folder after the model license is explicitly displayed to the user and with systematic verification of the SHA-256 fingerprint.
6. **Two-step hardware gate before activation**:
   - quick check of resources through `sysinfo` (available RAM and number of CPU cores);
   - real micro-benchmark of a short generation measuring the throughput in tokens per second, ranking the machine in three levels: `fast`, `slow but usable`, or `unavailable on this PC`.
7. **Asynchronous execution and memory management**: inference runs off the interface thread to preserve UI responsiveness, with progressive display of the generated token stream and automatic unloading of the model from memory after a period of inactivity.

## Alternatives considered

### `llama.cpp` through Rust bindings
- **Pros**: often higher throughput in CPU-only inference and broad compatibility with the `GGUF` ecosystem.
- **Cons**: introduces a C/C++ dependency and a native build chain (CMake, C++ compiler) to maintain on Linux, Windows and macOS, against the pure Rust strategy of KAAP.

### OpenAI-compatible remote API
- **Pros**: no CPU/GPU load and no local disk footprint, fast implementation and large models accessible.
- **Cons**: sends decrypted mail bodies to third-party servers, in direct contradiction with the privacy promise and the local-first principle of KAAP (option rejected).

### Model embedded in the installer
- **Pros**: feature available offline from the first launch with no later download step.
- **Cons**: brings the installer size to several gigabytes for all users, including those who do not enable AI (option rejected).

## Consequences

- No mail content leaves the machine during translation or summary operations.
- The binary weight and compile times added by `mistral.rs` and `candle` will have to be watched (possibly behind an optional Cargo feature).
- The license of each model redistributed or pointed to for download will have to be checked case by case, some open models imposing usage or redistribution restrictions incompatible with the project.

## Validation criteria

Points to verify before moving this ADR to the Accepted status and integrating `kaap-ai` into the workspace:

1. `cargo deny check` accepts `mistral.rs`, `candle` and all of their transitive dependencies (licenses and security advisories).
2. The full build is green in CI on the three target OSes (Ubuntu, Windows, macOS).
3. The throughput measured in tokens per second during the micro-benchmark is judged usable on a reference desktop machine without a dedicated GPU.
4. The license of the chosen model allows its redistribution by on-demand download with display of its terms.
