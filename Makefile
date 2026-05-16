# Cardputer Sim — common workflows.
#
# Defaults to host (sim) builds. Device builds need the esp Rust toolchain;
# install once with `make esp-setup`, then use `make flash APP=…`.

.PHONY: help build test test-quiet fmt fmt-check clippy coverage \
        sim quickstart clock bauer piano snake wifi-status imu-level vumeter gallery headless \
        flash dbuild esp-setup erase monitor restore factory \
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
	@echo "    bauer           rust-bauer-clock — 24-style 7-segment timer"
	@echo "    piano           rust-piano"
	@echo "    snake           rust-snake"
	@echo "    wifi-status     rust-wifi-status (link state panel)"
	@echo "    imu-level       rust-imu-level (bubble level, Adv only)"
	@echo "    vumeter         rust-vumeter (animated bar following tones)"
	@echo "    gallery         rust-ui-gallery (every cardputer-ui component on one screen)"
	@echo "    headless        capture PNG frames via frontend-headless"
	@echo
	@echo "  Run on the device (ESP32-S3 Cardputer)"
	@echo "    esp-setup       cargo install espup espflash + espup install"
	@echo "    dbuild APP=…    cargo +esp build --features device for an app"
	@echo "    flash APP=…     cargo +esp run --features device (espflash + monitor)"
	@echo "    erase           wipe the chip's flash — leaves it UNBOOTABLE"
	@echo "                    until you 'make restore' or 'make flash APP=…'"
	@echo "    restore         flash rust-app-quickstart to revive a wiped chip"
	@echo "    factory         download + flash M5's original Cardputer User Demo"
	@echo "                    (the multi-app menu the device shipped with)"
	@echo "    monitor         espflash monitor (re-attach to serial without reflashing)"
	@echo
	@echo "  Web"
	@echo "    wasm            wasm-pack build crates/frontend-wasm"
	@echo "    web             wasm + serve web/ on :8080"
	@echo
	@echo "    clean           cargo clean"

# ─── host build + test ───────────────────────────────────────────────────────
#
# These also clear LIBCLANG_PATH so they survive a shell that's sourced
# ~/export-esp.sh. cpal (via coreaudio-sys / alsa-sys) bindgen's against
# the system clang at build time; the esp-clang in the esp toolchain
# doesn't have macOS/Linux SDK headers.

HOST_ENV := env -u LIBCLANG_PATH

build:
	$(HOST_ENV) cargo build

test:
	$(HOST_ENV) cargo test

# Quiet variant for CI/local rapid iteration.
test-quiet:
	$(HOST_ENV) cargo test --quiet

fmt:
	$(HOST_ENV) cargo fmt --all

fmt-check:
	$(HOST_ENV) cargo fmt --all -- --check

clippy:
	$(HOST_ENV) cargo clippy --all-targets -- -D warnings

coverage:
	$(HOST_ENV) cargo llvm-cov --summary-only

# ─── sim runs ────────────────────────────────────────────────────────────────
#
# Sim targets clear LIBCLANG_PATH so they keep working even in a shell that
# has sourced ~/export-esp.sh — the esp-clang doesn't have macOS / Linux
# system headers, so coreaudio-sys (via cpal) fails to bindgen otherwise.

SIM_ENV := env -u LIBCLANG_PATH

sim:
	$(SIM_ENV) cargo run -p cardsim

quickstart:
	$(SIM_ENV) cargo run -p rust-app-quickstart

clock:
	$(SIM_ENV) cargo run -p rust-clock

bauer:
	$(SIM_ENV) cargo run -p rust-bauer-clock

piano:
	$(SIM_ENV) cargo run -p rust-piano

snake:
	$(SIM_ENV) cargo run -p rust-snake

wifi-status:
	$(SIM_ENV) cargo run -p rust-wifi-status

imu-level:
	$(SIM_ENV) cargo run -p rust-imu-level -- --board=cardputer-adv

vumeter:
	$(SIM_ENV) cargo run -p rust-vumeter

gallery:
	$(SIM_ENV) cargo run -p rust-ui-gallery

headless:
	$(SIM_ENV) cargo run -p headless-snapshot

# ─── device build + flash ────────────────────────────────────────────────────

# One-time esp toolchain install. After it finishes, source the env script
# (or `make flash` will do it for you).
#
# espflash is pinned to ^3.3 because 4.x enforces an ESP-IDF App Descriptor
# header that our bare-metal esp-hal apps don't currently emit. The proper
# fix is to add `esp-bootloader-esp-idf` + `esp_app_desc!()`; until then,
# 3.x flashes our binaries unchanged. See docs/writing-apps.md for details.
esp-setup:
	cargo install espup
	cargo install espflash --version "^3.3" --locked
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

# Wipe the chip's flash entirely. Useful when you want to start clean, or
# to recover from a firmware that mis-configures the display / hangs early.
# After this, the chip has NO firmware at all — `make restore` brings it
# back, or use M5Burner to put M5Stack's launcher on.
erase:
	. ~/export-esp.sh && espflash erase-flash

# Revive a wiped (or stuck) Cardputer by flashing the quickstart demo. Use
# this after `make erase` to get a working chip back without leaving the
# project. Picks `rust-app-quickstart` because it's the smallest demo that
# exercises display + keyboard + speaker + time end-to-end.
restore:
	. ~/export-esp.sh && cargo +esp flash -p rust-app-quickstart

# Flash the M5Stack "Cardputer User Demo" — the factory-shipped firmware,
# i.e. the multi-app menu you saw when you first powered the device on.
#
# The .bin is the merged firmware image (bootloader + partition table + app
# at the correct offsets) hosted on M5Stack's M5Burner CDN. We cache it
# under `firmware/` after the first download.
#
# URL discovered from the M5Burner firmware-list API at
# `http://m5burner-api-fc-hk-cdn.m5stack.com/api/firmware`. Update the
# `FACTORY_FIRMWARE_HASH` constant below if M5Stack ships a newer revision.
FACTORY_FIRMWARE_HASH := 7c269fa466d3b5069e891ba6dce8fe8f
FACTORY_FIRMWARE_BIN  := firmware/cardputer-user-demo-$(FACTORY_FIRMWARE_HASH).bin

factory: $(FACTORY_FIRMWARE_BIN)
	@echo "Flashing M5 Cardputer User Demo (factory firmware)..."
	. ~/export-esp.sh && espflash write-bin 0x0 $(FACTORY_FIRMWARE_BIN)
	@echo
	@echo "Done. Reset the Cardputer (or unplug+replug) to boot the M5 launcher."

$(FACTORY_FIRMWARE_BIN):
	@mkdir -p firmware
	@echo "Downloading M5 Cardputer User Demo from M5Burner CDN..."
	curl -fL --progress-bar \
	    "https://m5burner.oss-cn-shenzhen.aliyuncs.com/firmware/$(FACTORY_FIRMWARE_HASH).bin" \
	    -o $@

# Attach the serial monitor without reflashing. Handy after a reset or to
# re-read serial output after Ctrl+C'ing out of a previous monitor session.
monitor:
	. ~/export-esp.sh && espflash monitor

# ─── web ─────────────────────────────────────────────────────────────────────

wasm:
	wasm-pack build crates/frontend-wasm --target web --out-dir ../../web/pkg

web: wasm
	@echo "Open http://localhost:8080"
	python3 -m http.server -d web 8080

# ─── housekeeping ────────────────────────────────────────────────────────────

clean:
	cargo clean
