# Ingestion runbook

## Load a sample

1. Start the local API with `make api`.
2. Run `make data-sample` from the repository root.
3. The script discovers a date with matching positions, account values, and candles. It displays the estimated download size and free disk space before requesting the files.
4. Open the dashboard, select that date, and choose **Load historical analytics**.

The API stores files under `data/raw/`. It checks the source checksum when supplied, computes a local SHA-256, inspects the Parquet schema, and reports the row count. A failed schema check retains the raw file for inspection. Check the response before using it.

## Source and limits

Discovery uses the source repository's mutable `main` revision. Individual downloads have a 2 GB limit. Interrupted downloads may leave a `.partial` file. The current downloader starts again when retried. Remove an abandoned partial file after the request has stopped.

Full resumable ingestion, pinned manifests, deduplication, and partitioned warehouse output remain unimplemented. The `make ingest` target explains the available sample workflow and does not start a bulk download.

See [dataset provenance](dataset.md) for source fields and [API](api.md) for the download endpoint.
