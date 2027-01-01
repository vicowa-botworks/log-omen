# log-omen — development entry points.
#
# make verify is the gate: fmt check + clippy (-D warnings) + tests.
# Keep it green at every step; CI runs the same three.

CARGO ?= cargo

.PHONY: all build release fmt fmt-check clippy test verify run check-config clean help

all: build

## Compile (debug).
build:
	$(CARGO) build --workspace

## Compile (release, with debug info per workspace profile).
release:
	$(CARGO) build --workspace --release

## Format all code.
fmt:
	$(CARGO) fmt --all

## Fail if anything is unformatted (CI gate).
fmt-check:
	$(CARGO) fmt --all --check

## Lint; warnings are errors (CI gate).
clippy:
	$(CARGO) clippy --all-targets --all-features -- -D warnings

## Unit + integration tests (CI gate).
test:
	$(CARGO) test --workspace

## The gate: fmt-check + clippy + test. Run before every push.
verify: fmt-check clippy test

## Run the monitor against the default config.
run:
	$(CARGO) run --workspace -- run

## Validate the default config and print the masked summary.
check-config:
	$(CARGO) run --workspace -- check-config

clean:
	$(CARGO) clean

help:
	@grep -E '^## ' Makefile | sed 's/^## /  /'