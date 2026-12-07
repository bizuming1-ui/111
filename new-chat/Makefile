# PairLink multi-language build & verification
#   make wasm       Rust -> native/pairlink_core.wasm -> src/generated/wasm.ts   (needs rustup + wasm32-unknown-unknown)
#   make test-rust  Rust unit tests (NIST / CRC vectors)
#   make crosscheck Rust/WASM = TypeScript = C = Python on thousands of generated cases (writes evidence JSON)
#   make verify     all of the above
.PHONY: wasm test-rust crosscheck verify
wasm:
	cd native/rust && cargo build --release --target wasm32-unknown-unknown
	cp native/rust/target/wasm32-unknown-unknown/release/pairlink_core.wasm native/pairlink_core.wasm
	node tools/embed-wasm.mjs
test-rust:
	cd native/rust && cargo test
crosscheck:
	node tools/crosscheck.mjs 1500
verify: test-rust wasm crosscheck
