# PairLink multi-language build & verification
#   make wasm       Rust  -> public/pairlink_core.wasm (needs rustup + wasm32-unknown-unknown)
#   make test-rust  Rust unit tests (NIST/CRC vectors)
#   make crosscheck Rust/WASM = TypeScript = C = Python on thousands of generated cases
#   make test-api   Python end-to-end test of the signaling API (server must be running)
#   make test-e2e   Two real Chromium "phones" through the whole flow (needs playwright)
BASE ?= http://127.0.0.1:3000

.PHONY: wasm test-rust crosscheck test-api test-e2e verify

wasm:
	cd native/rust && cargo build --release --target wasm32-unknown-unknown
	cp native/rust/target/wasm32-unknown-unknown/release/pairlink_core.wasm public/pairlink_core.wasm

test-rust:
	cd native/rust && cargo test

crosscheck:
	node tools/crosscheck.mjs 800

test-api:
	python3 tools/e2e_api_test.py $(BASE)

test-e2e:
	node tools/browser-e2e.mjs $(BASE)

verify: test-rust wasm crosscheck
