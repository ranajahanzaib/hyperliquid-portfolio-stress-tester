# Deployment runbook

## Native

Install Rust stable, Node.js LTS, and Corepack. Run `make setup`, then start `make api` and `pnpm dev` in separate terminals. Open `http://localhost:3000`.

The API reads `STRESSLAB_API_BIND`, `STRESSLAB_API_PORT`, `STRESSLAB_WEB_ORIGINS`, and `STRESSLAB_SCENARIO_DB` from its process environment. It does not load `.env` automatically. Set `NEXT_PUBLIC_STRESSLAB_API_URL` before building the web application when changing the API address.

## Docker Compose

```sh
docker compose up --build
```

Compose publishes the web and API ports on loopback and stores the API data directory in the `stresslab-data` volume. The API container runs as a non-root user. Open `http://localhost:3000` and use the data panel to ingest a selected date.

Stop services with `docker compose down`. The named volume persists across restarts. Back up the volume before removing it, including the scenario database and downloaded source files.

## Operations

Check `GET /health` for API liveness. This endpoint does not establish that a snapshot is available. Keep the API on a trusted network and restrict access to the download route. Set allowed web origins explicitly if the web address changes.
