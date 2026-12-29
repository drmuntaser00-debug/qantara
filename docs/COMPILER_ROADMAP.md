# Qantara Compiler Engineering Roadmap

## Product contract

Qantara is a multi-backend compiler. Python is the first source language; Rust, WebAssembly, native executables, LLVM, and C are planned compilation targets. "Full Python compatibility" is the long-term compatibility objective, not a claim about the current implementation.

A backend is considered supported only when it passes the shared semantic and conformance suites for its declared capability level.

## Target architecture

```text
Source files
  -> Frontend (lexer, parser, AST, source locations, diagnostics)
  -> Semantic analysis (symbols, scopes, imports, type inference, validation)
  -> Typed, backend-independent IR
  -> IR verification
  -> Optimization passes
  -> Backend interface
       -> Rust source backend
       -> C backend
       -> LLVM IR backend
       -> WebAssembly backend
       -> Native executable packaging/linking
  -> Runtime and standard-library compatibility layer
```

The native target is a delivery format, not a separate language backend: it should initially package a verified backend output (Rust/C/LLVM) and its runtime dependencies.

## Engineering principles

1. Preserve Python evaluation order, short-circuiting, operand-returning boolean operators, exception behavior, and observable side effects.
2. Never silently emit code with different semantics. Reject unsupported constructs with source-located diagnostics until implemented.
3. Keep parsing, semantic analysis, IR, optimization, runtime, and backend concerns separate.
4. Make the IR explicit about values, control flow, exceptions, ownership/lifetimes, and calls. Do not let a backend infer missing source-language semantics.
5. Keep runtime behavior centralized and tested against CPython rather than duplicating approximations in each backend.
6. Treat external packages as optional integrations with pinned, audited versions and documented licensing; keep a minimal core build where practical.

## Milestones and exit criteria

### M0 — Baseline and repository hygiene
- Record the baseline commit and CI state.
- Normalize version metadata, contribution rules, formatting, linting, and reproducible builds.
- CI must test the compiler library, CLI, fixtures, and generated programs.

### M1 — Semantic correctness
- Fix known differences in expression semantics, truthiness, short-circuiting, evaluation order, and value types.
- Expand differential tests to compare stdout, stderr, exit status, and expected exceptions with CPython.
- Add regression fixtures for every corrected behavior.

### M2 — Frontend and diagnostics
- Replace line-oriented lexical assumptions with a tokenizer that handles physical/logical lines, indentation, comments, escaped and triple-quoted strings, and bracket-aware continuation.
- Expand the parser incrementally against the Python grammar.
- Track source spans through AST nodes and produce stable diagnostic codes.

### M3 — Semantic model and typed IR
- Introduce scopes, symbol tables, import/package resolution, explicit dynamic/unknown types, and a validation pass.
- Lower AST to typed IR with explicit control flow and exception edges.
- Add IR verifier tests and serialization/debug dumps.

### M4 — Python runtime compatibility
- Implement Python-compatible object/value semantics, arbitrary-precision integers, strings, containers, iteration, descriptors/classes, generators, exceptions, imports, and core builtins.
- Define a compatibility matrix for the standard library and third-party package interop.
- Test behavior against supported CPython versions.

### M5 — Rust and native delivery
- Make Rust the first production backend.
- Add deterministic native executable packaging, target triples, linking, runtime bundling, and reproducible artifacts.
- Validate debug and optimized builds.

### M6 — C backend
- Lower the shared IR to portable C with a documented runtime ABI.
- Compile and execute the same conformance corpus with supported C toolchains.

### M7 — LLVM backend
- Lower IR to verified LLVM IR; validate with LLVM verifier.
- Support target triples, data layouts, optimization levels, and native linking.

### M8 — WebAssembly backend
- Define WASI and browser-hosted profiles separately.
- Validate module imports/exports, memory limits, filesystem access, and runtime behavior.
- Run conformance tests in supported WASM runtimes.

### M9 — Optimizer and developer tooling
- Add safe constant folding, dead-code elimination, control-flow simplification, and later data-flow optimizations.
- Add source maps, structured diagnostics, debugger hooks, language-server support, and profiling.
- Every optimization must pass semantic equivalence tests.

## Test strategy

- Unit tests for lexer, parser, semantic analysis, IR, runtime, and each backend.
- Differential tests against CPython for output, errors, exit status, and side-effect ordering.
- Property-based and grammar-based generation plus fuzzing for parser/runtime robustness.
- Regression fixtures for every fixed bug.
- Cross-platform CI for Linux, macOS, and Windows where supported.
- Backend conformance tests must run the same source corpus against every backend.
- Benchmarks must record compile time, execution time, peak memory, and artifact size; performance never overrides semantic correctness.

## Current known limitation

The initial boolean-operator correction supports same-type operands and preserves operand-returning and short-circuit behavior. Mixed-type `and/or` expressions remain explicitly rejected until the dynamic value runtime is available. This is an intentional diagnostic, not full Python compatibility.
