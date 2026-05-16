# Cardputer Sim — common workflows.
#
# Defaults to host (sim) builds. Device builds need the esp Rust toolchain;
# install once with `make esp-setup`, then use `make flash APP=…`.

.PHONY: help build test test-quiet fmt fmt-check clippy coverage \
        sim quickstart clock piano snake headless \
        flash dbuild esp-setup \
        wasm web clean

# Default target: print help.
help:
	@echo "Cardputer Sim — make targets"
	@echo
	@echo "  Build & test"
	@echo "    build           cargo build (host, default-members)"
	@echo "    test            cargo test (all host crates)"
	@echo "    fmt             rustfmt every file in place"
	@echo "    fmt-check       fail if anything is not rustfmt-clean"
	@echo "    clippy          cargo clippy, -D warnings"
	@echo "    coverage        cargo llvm-cov --summary-only"
	@echo
	@echo "  Run on the sim"
	@echo "    sim             default windowed demo (apps/cardsim)"
	@echo "    quickstart      rust-app-quickstart"
	@echo "    clock           rust-clock"
	@echo "    piano           rust-piano"
	@echo "    snake           rust-snake"
	@echo "    headless        capture PNG frames via frontend-headless"
	@echo
	@echo "  Run on the device (ESP32-S3 Cardputer)"
	@echo "    esp-setup       cargo install espup espflash + espup install"
	@echo "    dbuild APP=…    cargo +esp build --features device for an app"
	@echo "    flash APP=…     cargo +esp run --features device (espflash + monitor)"
	@echo
	@echo "  Web"
	@echo "    wasm            wasm-pack build crates/frontend-wasm"
	@echo "    web             wasm + serve web/ on :8080"
	@echo
	@echo "    clean           cargo clean"

# ─── host build + test ───────────────────────────────────────────────────────

build:
	cargo build

test:
	cargo test

# Quiet variant for CI/local rapid iteration.
test-quiet:
	cargo test --quiet

fmt:
	cargo fmt --all

fmt-check:
	cargo fmt --all -- --check

clippy:
	cargo clippy --all-targets -- -D warnings

coverage:
	cargo llvm-cov --summary-only

# ─── sim runs ────────────────────────────────────────────────────────────────

sim:
	cargo run -p cardsim

quickstart:
	cargo run -p rust-app-quickstart

clock:
	cargo run -p rust-clock

piano:
	cargo run -p rust-piano

snake:
	cargo run -p rust-snake

headless:
	cargo run -p headless-snapshot

# ─── device build + flash ────────────────────────────────────────────────────

# One-time esp toolchain install. After it finishes, source the env script
# (or `make flash` will do it for you).
esp-setup:
	cargo install espup espflash
	espup install
	@echo
	@echo "Toolchain installed. Add the following to your shell rc:"
	@echo "  source ~/export-esp.sh"

# Build for ESP32-S3 without flashing. Usage: `make dbuild APP=rust-app-quickstart`
dbuild:
ifndef APP
	$(error APP is unset — usage: make dbuild APP=rust-app-quickstart)
endif
	. ~/export-esp.sh && cargo +esp dbuild -p $(APP)

# Build + flash + serial-monitor. Usage: `make flash APP=rust-app-quickstart`
flash:
ifndef APP
	$(error APP is unset — usage: make flash APP=rust-app-quickstart)
endif
	. ~/export-esp.sh && cargo +esp flash -p $(APP)

# ─── web ─────────────────────────────────────────────────────────────────────

wasm:
	wasm-pack build crates/frontend-wasm --target web --out-dir ../../web/pkg

web: wasm
	@echo "Open http://localhost:8080"
	python3 -m http.server -d web 8080

# ─── housekeeping ────────────────────────────────────────────────────────────

clean:
	cargo clean
