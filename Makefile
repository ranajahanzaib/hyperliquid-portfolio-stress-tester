.PHONY: setup ingestion-setup ingestion-test data-sample ingest data-full dev api test build lint

PYTHON ?= .venv/bin/python
INGEST_ARGS ?=
CONFIRM_FULL ?= 0

setup: ingestion-setup
	corepack pnpm install
	cargo build

ingestion-setup:
	python3 -m venv .venv
	.venv/bin/python -m pip install -r requirements-ingestion.txt

dev:
	@echo "Start the API and web app in separate terminals: make api and pnpm dev"

api:
	cargo run

data-sample:
	python3 scripts/data_sample.py

ingest:
	$(PYTHON) scripts/ingest.py ingest $(INGEST_ARGS)

data-full:
	$(PYTHON) scripts/ingest.py ingest --full $(if $(filter 1,$(CONFIRM_FULL)),--confirm-full,) $(INGEST_ARGS)

ingestion-test:
	$(PYTHON) -m unittest discover -s tests -p "test_ingest.py"

test: ingestion-test
	cargo test

lint:
	pnpm lint
	pnpm typecheck

build:
	cargo build --release
	pnpm build
