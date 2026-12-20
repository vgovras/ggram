.DEFAULT_GOAL := help
SHELL := /bin/sh

# compose.yaml uses userns_mode: keep-id, so the host uid is also the container uid
export CONTAINER_USER := $(shell id -u):$(shell id -g)

COMPOSE := podman compose
PERF_RECORD := perf record -e cpu-clock:u -g --user-callchains -F 999
# make profile-report PERF_DATA=/cargo-target/perf-bench.data reads the make bench-profile run
PERF_DATA ?= /cargo-target/perf.data
RUN := $(COMPOSE) run --rm app

.PHONY: help build run shell cargo fmt fmt-check lint fast-check test check clean env appimage pot po profile profile-report bench shots icons bench-profile audit

help: ## List targets
	@grep -E '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*## "}; {printf "  \033[36m%-12s\033[0m %s\n", $$1, $$2}'

build/tdlib/include: scripts/tdlib.sh
	$(RUN) scripts/tdlib.sh
	@touch $@

build: ## Build the dev image
	$(COMPOSE) build app

run: build/tdlib/include po ## Build and start ggram (needs API_ID and API_HASH in .env); GSK_RENDERER=ngl make run picks a GTK renderer
	$(COMPOSE) run --rm $(if $(GSK_RENDERER),-e GSK_RENDERER=$(GSK_RENDERER)) app cargo run

shell: ## Open a shell in the dev container
	$(RUN) sh

cargo: build/tdlib/include ## Run any cargo command: make cargo ARGS="add serde"
	$(RUN) cargo $(ARGS)

fmt: ## Format with rustfmt
	$(RUN) cargo fmt

fmt-check: ## Check formatting
	$(RUN) cargo fmt --check

lint: build/tdlib/include ## clippy, warnings are errors
	$(RUN) sh -c 'cargo clippy --all-targets -- -D warnings && cargo clippy --all-targets --features bench -- -D warnings'

audit: ## Check Cargo.lock against the RustSec advisory database
	$(RUN) sh -c 'command -v cargo-audit >/dev/null || cargo install cargo-audit --locked; cargo audit'

test: build/tdlib/include ## Unit tests
	$(RUN) sh -c 'cargo test'

fast-check: build/tdlib/include ## fmt-check and lint, no tests
	$(RUN) sh -c 'cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo clippy --all-targets --features bench -- -D warnings'

check: build/tdlib/include ## fmt-check, lint (no unit tests)
	$(RUN) sh -c 'cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo clippy --all-targets --features bench -- -D warnings'

pot: ## Regenerate po/ggram.pot from the gettext() strings of po/POTFILES
	$(RUN) sh -c 'xgettext --language=Rust --from-code=UTF-8 --package-name=ggram --sort-by-file --keyword=gettext --keyword=ngettext:1,2 --keyword=pgettext:1c,2 -f po/POTFILES -o po/ggram.pot'

po: ## Merge po/uk.po into the template and compile build/locale, where the dev build finds the catalogs
	$(RUN) sh -c 'msgmerge --update --quiet po/uk.po po/ggram.pot && mkdir -p build/locale/uk/LC_MESSAGES && msgfmt --check -o build/locale/uk/LC_MESSAGES/ggram.mo po/uk.po'

appimage: build/tdlib/include ## Release build packed as dist/ggram-x86_64.AppImage (API_ID/API_HASH from .env are baked in)
	$(RUN) scripts/appimage.sh

profile: build/tdlib/include ## Run ggram under perf (user-space call graphs); close the window to stop, then make profile-report
	$(COMPOSE) -f compose.yaml -f compose.profile.yaml run --rm app sh -c 'cargo build && $(PERF_RECORD) -o /cargo-target/perf.data /cargo-target/debug/ggram'

profile-report: ## Hottest functions of the last make profile
	$(RUN) perf report -i $(PERF_DATA) --stdio --no-children --sort dso,symbol --percent-limit 0.7

bench: build/tdlib/include ## Layout benchmark on a headless compositor: p50/p95/max layout ms per frame. GGRAM_BENCH=cross make bench runs matching scenarios
	$(COMPOSE) run --rm -e GGRAM_BENCH=$(or $(GGRAM_BENCH),layout) -e GGRAM_BENCH_MEDIA=$(GGRAM_BENCH_MEDIA) app scripts/bench.sh

icons: ## Regenerate data/icons from the design's icon paths (stroke → filled outline)
	$(RUN) sh scripts/icons/build.sh

shots: build/tdlib/include ## Screenshots of the bench window (chats, contacts, settings, narrow) in build/shots
	$(COMPOSE) run --rm -e GGRAM_BENCH=shots app scripts/bench.sh

bench-profile: build/tdlib/include ## make bench under perf; then make profile-report PERF_DATA=/cargo-target/perf-bench.data
	$(COMPOSE) -f compose.yaml -f compose.profile.yaml run --rm -e GGRAM_BENCH=$(or $(GGRAM_BENCH),layout) -e BENCH_RUNNER="$(PERF_RECORD) -m 32 -o /cargo-target/perf-bench.data" app scripts/bench.sh

clean: ## Remove containers and volumes (cargo cache, build output, TDLib session)
	$(COMPOSE) down -v --remove-orphans

env: ## Show .env keys with masked values: KEY=*** (or KEY=<empty>)
	@test -f .env || { echo ".env not found (copy .env.example)"; exit 1; }
	@awk -F= '/^[[:space:]]*(#|$$)/ { next } { print $$1 "=" ($$0 ~ /^[^=]*=$$/ ? "<empty>" : "***") }' .env
