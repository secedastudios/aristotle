.PHONY: setup pull build run dev check clean test db-reset db-init db-drop db-seed docker docker-down docker-logs

# ── Setup ──

setup: pull
	cp -n .env.example .env || true
	cargo build

pull:
	ollama pull qwen3.5:27b
	ollama pull nomic-embed-text

# ── Build ──

build:
	cargo build --release

check:
	cargo check

clean:
	cargo clean

# ── Run ──

run:
	cargo run --release

dev:
	RUST_LOG=aristotle=debug,tower_http=debug cargo run

# ── Database (assumes SurrealDB is already running) ──

db-reset: db-drop db-init

db-init:
	surreal import --endpoint http://localhost:8000 --username root --password root --namespace aristotle --database aristotle schema.surql

db-drop:
	echo "REMOVE TABLE jobs; REMOVE TABLE chunks; REMOVE TABLE entities; REMOVE TABLE scene_entity;" | \
		surreal sql --endpoint ws://localhost:8000 --username root --password root --namespace aristotle --database aristotle --hide-welcome

db-seed:
	@echo "No seed data configured"

# ── Docker (full stack) ──

docker:
	docker compose up --build -d

docker-down:
	docker compose down

docker-logs:
	docker compose logs -f aristotle

# ── Test ──

test:
	cargo test

test-upload:
	curl -X POST http://localhost:3000/api/v1/jobs -F "file=@$(FILE)"

test-status:
	curl -s http://localhost:3000/api/v1/jobs/$(ID) | python3 -m json.tool

test-health:
	curl -s http://localhost:3000/healthcheck | python3 -m json.tool
