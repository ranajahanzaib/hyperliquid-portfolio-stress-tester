#!/usr/bin/env python3
"""Download and validate the smallest date-aligned source sample."""
import json
import os
import shutil
import sys
from urllib.request import Request, urlopen

API = os.environ.get("STRESSLAB_API_URL", "http://127.0.0.1:8787")


def request(url: str, payload: dict | None = None) -> dict:
    data = json.dumps(payload).encode() if payload is not None else None
    req = Request(url, data=data, headers={"content-type": "application/json"})
    with urlopen(req, timeout=180) as response:
        return json.load(response)


try:
    catalog = request(f"{API}/api/v1/dataset/discover")
except Exception as error:
    sys.exit(f"Cannot reach StressLab API at {API}. Start it with `make api` first.\n{error}")

position_files = catalog["positions"]
if not position_files:
    sys.exit("No position snapshot files were found in the source catalog.")
first = min(position_files, key=lambda file: file["path"])
date = first["path"][-len("YYYY-MM-DD.parquet") : -len(".parquet")]
matching = []
for group in (catalog["positions"], catalog["account_values"], catalog["candles_1m"]):
    candidate = next((file for file in group if date in file["path"]), None)
    if candidate is None:
        sys.exit(f"Source catalog has no date-aligned file for {date}.")
    matching.append(candidate)

size = sum(file["bytes"] for file in matching)
free = shutil.disk_usage(".").free
print(f"Sample date: {date}")
for file in matching:
    print(f"  {file['bytes'] / 1_000_000:7.1f} MB  {file['path']}")
print(f"Estimated download: {size / 1_000_000:.1f} MB · available disk: {free / 1_000_000_000:.1f} GB")
if size > free:
    sys.exit("Insufficient free disk space for this sample.")

for file in matching:
    result = request(
        f"{API}/api/v1/dataset/download",
        {"path": file["path"], "sha256": file.get("sha256")},
    )
    print(f"Validated {result['rows']:,} rows · {result['sha256']} · {result['file']}")
