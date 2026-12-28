# ============================================================================
# IME WL Converter - Cargo Makefile
# ============================================================================
# A cross-platform dictionary converter for Input Method Editors
# ============================================================================

# ============================================================================
# Configuration Variables
# ============================================================================

CARGO ?= cargo

# Host triple comes from rustc; set TARGET=<triple> to cross-build and package.
HOST_TRIPLE := $(shell rustc -vV | sed -n 's/^host: //p')
TARGET ?=
ifneq ($(strip $(TARGET)),)
    CARGO_TARGET_ARG := --target $(TARGET)
    RELEASE_DIR := target/$(TARGET)/release
    PACKAGE_TRIPLE := $(TARGET)
else
    CARGO_TARGET_ARG :=
    RELEASE_DIR := target/release
    PACKAGE_TRIPLE := $(HOST_TRIPLE)
endif

DIST_DIR ?= dist
CLI_BIN := target/release/imewlconverter
INTEGRATION_DIR := tests/integration
INTEGRATION_REPORT := $(INTEGRATION_DIR)/reports/test-results.xml
PACKAGE_SCRIPT := scripts/package.sh

# Colors for terminal output (ANSI escape codes)
COLOR_RESET := \033[0m
COLOR_BOLD := \033[1m
COLOR_RED := \033[31m
COLOR_GREEN := \033[32m
COLOR_YELLOW := \033[33m
COLOR_BLUE := \033[34m
COLOR_CYAN := \033[36m

# ============================================================================
# Phony Targets
# ============================================================================

.PHONY: help check-deps \
        build build-all build-release build-cli build-cli-release build-target \
        test test-release lint format integration-test gui-equivalence-test \
        run-cmd run-gui run-mac \
        package package-all app-mac verify-package \
        clean clean-all version info

.DEFAULT_GOAL := help

# ============================================================================
# Help
# ============================================================================

## help: Display this help message
help:
	@echo "$(COLOR_BOLD)$(COLOR_CYAN)════════════════════════════════════════════════════════════════$(COLOR_RESET)"
	@echo "$(COLOR_BOLD)$(COLOR_CYAN)  IME WL Converter - Makefile Commands (Cargo)$(COLOR_RESET)"
	@echo "$(COLOR_BOLD)$(COLOR_CYAN)════════════════════════════════════════════════════════════════$(COLOR_RESET)"
	@echo ""
	@echo "$(COLOR_BOLD)Build Commands:$(COLOR_RESET)"
	@echo "  $(COLOR_GREEN)make build$(COLOR_RESET)                - Build all workspace crates (alias of build-all)"
	@echo "  $(COLOR_GREEN)make build-all$(COLOR_RESET)            - Build all workspace crates"
	@echo "  $(COLOR_GREEN)make build-release$(COLOR_RESET)        - Build all workspace crates (release)"
	@echo "  $(COLOR_GREEN)make build-cli$(COLOR_RESET)            - Build the CLI binary"
	@echo "  $(COLOR_GREEN)make build-cli-release$(COLOR_RESET)    - Build host-native release CLI (integration tests)"
	@echo "  $(COLOR_GREEN)make build-target$(COLOR_RESET)         - Build release CLI + GUI for TARGET (or host)"
	@echo ""
	@echo "$(COLOR_BOLD)Test Commands:$(COLOR_RESET)"
	@echo "  $(COLOR_GREEN)make test$(COLOR_RESET)                 - Run all workspace unit tests"
	@echo "  $(COLOR_GREEN)make test-release$(COLOR_RESET)         - Run all workspace unit tests (release)"
	@echo "  $(COLOR_GREEN)make integration-test$(COLOR_RESET)     - Build release CLI and run integration tests"
	@echo "  $(COLOR_GREEN)make gui-equivalence-test$(COLOR_RESET) - Check GUI manifest drift + run 187 GUI equivalence cases"
	@echo ""
	@echo "$(COLOR_BOLD)Code Quality Commands:$(COLOR_RESET)"
	@echo "  $(COLOR_GREEN)make lint$(COLOR_RESET)                 - Check formatting + clippy (cargo fmt --check / clippy)"
	@echo "  $(COLOR_GREEN)make format$(COLOR_RESET)               - Format Rust sources (cargo fmt --all)"
	@echo ""
	@echo "$(COLOR_BOLD)Run Commands:$(COLOR_RESET)"
	@echo "  $(COLOR_GREEN)make run-cmd$(COLOR_RESET)              - Run the CLI (ARGS=\"...\" passes arguments)"
	@echo "  $(COLOR_GREEN)make run-gui$(COLOR_RESET)              - Run the desktop GUI"
	@echo "  $(COLOR_GREEN)make run-mac$(COLOR_RESET)              - Alias of run-gui"
	@echo ""
	@echo "$(COLOR_BOLD)Package Commands:$(COLOR_RESET)"
	@echo "  $(COLOR_GREEN)make package$(COLOR_RESET)              - Build release CLI + GUI and package via scripts/package.sh"
	@echo "  $(COLOR_GREEN)make package-all$(COLOR_RESET)          - Alias of package (set TARGET=<triple> to cross-build)"
	@echo "  $(COLOR_GREEN)make app-mac$(COLOR_RESET)              - Create macOS .app bundle via the shared packaging script"
	@echo ""
	@echo "$(COLOR_BOLD)Maintenance Commands:$(COLOR_RESET)"
	@echo "  $(COLOR_GREEN)make clean$(COLOR_RESET)                - Remove build artifacts (cargo clean) and dist/"
	@echo "  $(COLOR_GREEN)make clean-all$(COLOR_RESET)            - clean plus generated .app bundles"
	@echo "  $(COLOR_GREEN)make check-deps$(COLOR_RESET)           - Check required Rust toolchain components"
	@echo ""
	@echo "$(COLOR_BOLD)Info Commands:$(COLOR_RESET)"
	@echo "  $(COLOR_GREEN)make version$(COLOR_RESET)              - Print the CLI version (injected by build.rs)"
	@echo "  $(COLOR_GREEN)make info$(COLOR_RESET)                 - Display toolchain and build information"
	@echo ""
	@echo "$(COLOR_BOLD)Environment Variables:$(COLOR_RESET)"
	@echo "  $(COLOR_YELLOW)CARGO$(COLOR_RESET)                    - Cargo executable (default: cargo)"
	@echo "  $(COLOR_YELLOW)TARGET$(COLOR_RESET)                   - Target triple for build-target/package (default: host)"
	@echo "  $(COLOR_YELLOW)DIST_DIR$(COLOR_RESET)                 - Package output directory (default: dist)"
	@echo "  $(COLOR_YELLOW)ARGS$(COLOR_RESET)                     - Extra arguments for make run-cmd"
	@echo ""
	@echo "$(COLOR_BOLD)Examples:$(COLOR_RESET)"
	@echo "  make build && make test && make lint"
	@echo "  make integration-test"
	@echo "  make package TARGET=aarch64-apple-darwin   # cross-build + package"
	@echo ""
	@echo "$(COLOR_CYAN)════════════════════════════════════════════════════════════════$(COLOR_RESET)"

# ============================================================================
# Dependency Checking
# ============================================================================

## check-deps: Check required Rust toolchain components
check-deps:
	@command -v $(CARGO) >/dev/null 2>&1 || { echo "$(COLOR_RED)Error: cargo not found$(COLOR_RESET)"; exit 1; }
	@$(CARGO) fmt --version >/dev/null 2>&1 || { echo "$(COLOR_RED)Error: rustfmt (cargo fmt) not found$(COLOR_RESET)"; exit 1; }
	@$(CARGO) clippy --version >/dev/null 2>&1 || { echo "$(COLOR_RED)Error: clippy (cargo clippy) not found$(COLOR_RESET)"; exit 1; }
	@echo "$(COLOR_GREEN)Rust toolchain: $$($(CARGO) --version)$(COLOR_RESET)"

# ============================================================================
# Build Targets
# ============================================================================

## build: Build all workspace crates (alias of build-all)
build: build-all

## build-all: Build all workspace crates
build-all:
	@echo "$(COLOR_BLUE)Building workspace...$(COLOR_RESET)"
	@$(CARGO) build --workspace
	@echo "$(COLOR_GREEN)Build completed$(COLOR_RESET)"

## build-release: Build all workspace crates in release mode
build-release:
	@$(CARGO) build --workspace --release

## build-cli: Build the CLI binary
build-cli:
	@$(CARGO) build -p imewl-app --bin imewlconverter

## build-cli-release: Build host-native release CLI used by integration tests
build-cli-release:
	@$(CARGO) build --release -p imewl-app

## build-target: Build release CLI + GUI for TARGET (or host)
build-target:
	@$(CARGO) build --release $(CARGO_TARGET_ARG) -p imewl-app -p imewl-gui

# ============================================================================
# Test Targets
# ============================================================================

## test: Run all workspace unit tests
test:
	@$(CARGO) test --workspace

## test-release: Run all workspace unit tests in release mode
test-release:
	@$(CARGO) test --workspace --release

## integration-test: Build release CLI and run integration tests (JUnit XML report)
integration-test: build-cli-release
	@test -x $(CLI_BIN) || { echo "$(COLOR_RED)Error: CLI not found: $(CLI_BIN)$(COLOR_RESET)"; exit 1; }
	@echo "$(COLOR_BLUE)Running integration tests with $(CLI_BIN)...$(COLOR_RESET)"
	@cd $(INTEGRATION_DIR) && IMEWL_CLI="$(abspath $(CLI_BIN))" bash run-tests.sh --all --xml
	@echo "$(COLOR_GREEN)Integration tests completed (report: $(INTEGRATION_REPORT))$(COLOR_RESET)"

## gui-equivalence-test: GUI 等价性门禁（manifest 漂移检查 + 187 条共享层映射用例）
gui-equivalence-test:
	@bash $(INTEGRATION_DIR)/scripts/export-gui-manifest.sh
	@git diff --exit-code -- $(INTEGRATION_DIR)/gui-manifest.json || { \
		echo "$(COLOR_RED)Error: gui-manifest.json 与 test-config.yaml 不一致，请重新生成并提交$(COLOR_RESET)"; \
		exit 1; \
	}
	@$(CARGO) test -p imewl-gui --test gui_equivalence

# ============================================================================
# Code Quality Targets
# ============================================================================

## format: Format all Rust sources
format: check-deps
	@$(CARGO) fmt --all
	@echo "$(COLOR_GREEN)Code formatting completed$(COLOR_RESET)"

## lint: Check formatting and run clippy
lint: check-deps
	@$(CARGO) fmt --all -- --check
	@$(CARGO) clippy --workspace --all-targets -- -D warnings
	@echo "$(COLOR_GREEN)Formatting and clippy checks passed$(COLOR_RESET)"

# ============================================================================
# Run Targets
# ============================================================================

## run-cmd: Run the CLI (pass arguments with ARGS="...")
run-cmd:
	@$(CARGO) run -p imewl-app --bin imewlconverter -- $(ARGS)

## run-gui: Run the desktop GUI
run-gui:
	@$(CARGO) run -p imewl-gui --bin imewlconverter-gui

## run-mac: Alias of run-gui
run-mac: run-gui

# ============================================================================
# Packaging Targets
# ============================================================================

## package: Build release CLI + GUI and package via scripts/package.sh
package: build-target
	@mkdir -p $(DIST_DIR)
	@bash $(PACKAGE_SCRIPT) $(PACKAGE_TRIPLE) $(RELEASE_DIR) $(DIST_DIR)
	@$(MAKE) --no-print-directory verify-package DIST_DIR=$(DIST_DIR)
	@echo "$(COLOR_GREEN)Packaging completed: $(DIST_DIR)$(COLOR_RESET)"

## verify-package: Verify every archive in DIST_DIR contains LICENSE/NOTICE/THIRD_PARTY_NOTICES.md
verify-package:
	@set -e; 	for archive in $(DIST_DIR)/*.tar.gz; do 		[ -e "$$archive" ] || continue; 		for f in LICENSE NOTICE THIRD_PARTY_NOTICES.md; do 			tar -tzf "$$archive" | sed 's|^\./||' | grep -Fxq "$$f" || { echo "错误: $$archive 缺少 $$f"; exit 1; }; 		done; 	done; 	for archive in $(DIST_DIR)/*.zip; do 		[ -e "$$archive" ] || continue; 		for f in LICENSE NOTICE THIRD_PARTY_NOTICES.md; do 			unzip -Z1 "$$archive" | grep -Eq "(^|/)$$f$$" || { echo "错误: $$archive 缺少 $$f"; exit 1; }; 		done; 	done; 	echo "打包归档法律文件校验通过（LICENSE / NOTICE / THIRD_PARTY_NOTICES.md）"

## package-all: Alias of package (set TARGET=<triple> to cross-build)
package-all: package

## app-mac: Create macOS .app bundle via the shared packaging script
app-mac: package

# ============================================================================
# Clean Targets
# ============================================================================

## clean: Remove Cargo build artifacts and dist/
clean:
	@$(CARGO) clean
	@rm -rf $(DIST_DIR)
	@echo "$(COLOR_GREEN)Build artifacts cleaned$(COLOR_RESET)"

## clean-all: clean plus generated .app bundles
clean-all: clean
	@rm -rf *.app
	@echo "$(COLOR_GREEN)All generated files cleaned$(COLOR_RESET)"

# ============================================================================
# Information Targets
# ============================================================================

## version: Print the CLI version (injected by build.rs)
version:
	@$(CARGO) run --quiet -p imewl-app --bin imewlconverter -- --version

## info: Display toolchain and build information
info:
	@echo "$(COLOR_BOLD)$(COLOR_CYAN)IME WL Converter - Build Information$(COLOR_RESET)"
	@echo "$(COLOR_YELLOW)cargo:$(COLOR_RESET)        $$($(CARGO) --version)"
	@echo "$(COLOR_YELLOW)rustc:$(COLOR_RESET)        $$(rustc --version)"
	@echo "$(COLOR_YELLOW)host triple:$(COLOR_RESET)  $(HOST_TRIPLE)"
	@echo "$(COLOR_YELLOW)target:$(COLOR_RESET)       $(or $(TARGET),$(HOST_TRIPLE) (host))"
	@echo "$(COLOR_YELLOW)release dir:$(COLOR_RESET)  $(RELEASE_DIR)"
	@echo "$(COLOR_YELLOW)dist dir:$(COLOR_RESET)     $(DIST_DIR)"
	@echo "$(COLOR_YELLOW)CLI (tests):$(COLOR_RESET)  $(CLI_BIN)"
