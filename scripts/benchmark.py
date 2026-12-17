#!/usr/bin/env python3
"""Measure local snapshot API latency against an existing genuine sample."""
import argparse
import hashlib
import json
import platform
import statistics
import time
from datetime import datetime, timezone
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import urlopen


def fetch(url):
    with urlopen(url, timeout=120) as response:
        return json.load(response)


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("date", help="Snapshot date in YYYY-MM-DD format")
    parser.add_argument("--api", default="http://127.0.0.1:8787")
    parser.add_argument("--runs", type=int, default=7)
    parser.add_argument("--profile", choices=("debug", "release"), required=True,
                        help="Build profile of the running API")
    args = parser.parse_args()
    datetime.strptime(args.date, "%Y-%m-%d")
    if args.runs < 1:
        parser.error("--runs must be positive")
    paths = [Path(f"data/raw/snapshots/{name}_{args.date}.parquet")
             for name in ("positions", "account_values")]
    for path in paths:
        if not path.is_file():
            parser.error(f"Missing local source file {path}")
    root = f"{args.api.rstrip('/')}/api/v1/snapshots/{args.date}"
    summary = fetch(f"{root}/summary")
    accounts = fetch(f"{root}/accounts?limit=1")
    if not accounts["items"]:
        parser.error("Snapshot has no accounts")
    query = urlencode({"account": accounts["items"][0]["account"]})
    endpoints = [("Snapshot summary", f"{root}/summary"),
                 ("Position page (100 rows)", f"{root}/positions?limit=100"),
                 ("Account ranking (50 rows)", f"{root}/accounts?limit=50"),
                 ("Wallet analytics", f"{root}/analytics?{query}")]
    results = []
    for label, url in endpoints:
        fetch(url)  # Warm the endpoint before measuring.
        samples = []
        for _ in range(args.runs):
            start = time.perf_counter()
            fetch(url)
            samples.append((time.perf_counter() - start) * 1000)
        ordered = sorted(samples)
        p95 = ordered[min(len(ordered) - 1, (95 * len(ordered) + 99) // 100 - 1)]
        results.append((label, statistics.median(samples), p95))
    print("# Local snapshot benchmark\n")
    print(f"Measured {datetime.now(timezone.utc):%Y-%m-%d %H:%M UTC} on {platform.system()} {platform.machine()} with the {args.profile} API build.")
    print(f"Snapshot `{args.date}` contains {summary['position_count']:,} positions across {summary['account_count']:,} accounts and {summary['market_count']:,} markets.\n")
    print("## Source files\n")
    for path in paths:
        print(f"- `{path.name}` ({path.stat().st_size:,} bytes), SHA-256 `{sha256(path)}`")
    print(f"\n## HTTP latency\n\nOne warmup and {args.runs} measured requests per endpoint, including JSON decoding. Each request opens its own DuckDB connection. Times depend on hardware, build profile and filesystem cache.\n")
    print("| Endpoint | Median (ms) | p95 (ms) |\n| --- | ---: | ---: |")
    for label, median, p95 in results:
        print(f"| {label} | {median:.1f} | {p95:.1f} |")


if __name__ == "__main__":
    main()
