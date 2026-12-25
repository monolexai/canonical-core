# Canonical core

Shared Rust types for OX conversations, messages and session journals.
Use this library to read or write a session without starting an agent or
connecting to a model provider.

## Build

```sh
cargo build --locked
```

The [Rust library](src/lib.rs) exposes the record types. The [examples](examples)
show how to construct journal entries and inspect snapshots. The separate
[WebAssembly package](wasm) wraps the same library.

When exchanging these types across crates, pin the same revision of
canonical-core in each consumer.

[OX guide](https://docs.monolex.ai/guides/ox) · [Apache-2.0](LICENSE)
