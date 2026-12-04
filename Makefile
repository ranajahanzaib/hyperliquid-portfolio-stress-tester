.PHONY: setup data-sample ingest dev api test build lint
setup:
	corepack pnpm install
	cargo build

dev:
	@echo "Start the API and web app in separate terminals: make api and pnpm dev"

api:
	cargo run

data-sample:
	python3 scripts/data_sample.py

ingest:
	@echo "Use make data-sample for the explicit small profile. Full normalized ingestion is not implemented; no bulk download is started."

test:
	cargo test

lint:
	pnpm lint
	pnpm typecheck

build:
	cargo build --release
	pnpm build
