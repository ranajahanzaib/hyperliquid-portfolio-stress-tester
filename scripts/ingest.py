#!/usr/bin/env python3
"""Discover, download and normalize pinned Hyperliquid Reservoir partitions."""
from __future__ import annotations

import argparse
import concurrent.futures as futures
import contextlib
import datetime as dt
import fcntl
import hashlib
import io
import json
import os
from pathlib import Path
import re
import shutil
import sys
import tempfile
import time
from urllib.parse import quote

import httpx
import polars as pl
import pyarrow as pa
import pyarrow.dataset as ds
import pyarrow.parquet as pq

REPOSITORY = "Hydromancer/hyperliquid-reservoir"
HUB = "https://huggingface.co"
KINDS = ("positions", "account_values", "candles_1m")
PATTERN = re.compile(r"^(snapshots/(positions|account_values)|candles_1m/(candles_1m))_(\d{4}-\d{2}-\d{2})\.parquet$")
CONTRACTS = {
    "positions": {"user": "string", "market": "string", "size": "number", "notional": "number",
                  "entry_price": "number", "liquidation_price": "number", "leverage_type": "string",
                  "leverage": "number", "funding_pnl": "number", "account_value": "number", "account_mode": "string"},
    "account_values": {"user": "string", "dex": "string", "collateral_token": "string",
                       "account_value": "number", "total_long_notional": "number",
                       "total_short_notional": "number", "account_mode": "string", "is_unified": "bool",
                       "pm_ratio": "number", "pm_avail_by_branch": "list", "pm_total_account_value": "number"},
    "candles_1m": {"minute": "timestamp", "coin": "string", "dex": "string", "asset_class": "string",
                   "open": "number", "high": "number", "low": "number", "close": "number", "volume": "number"},
}
KEYS = {
    "positions": ["user", "market"],
    "account_values": ["user", "dex", "collateral_token", "account_mode"],
    "candles_1m": ["minute", "coin", "dex", "asset_class"],
}
RESERVED = {"source_path", "source_revision", "source_sha256", "snapshot_date", "candle_date", "venue", "account"}


def digest(path: Path) -> str:
    result = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            result.update(chunk)
    return result.hexdigest()


def atomic_json(path: Path, value: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(mode="w", dir=path.parent, delete=False, encoding="utf-8") as stream:
        json.dump(value, stream, indent=2, sort_keys=True)
        stream.write("\n")
        stream.flush()
        os.fsync(stream.fileno())
        name = stream.name
    os.replace(name, path)


def read_json(path: Path, default: object):
    return json.loads(path.read_text()) if path.exists() else default


def parse_path(path: str):
    match = PATTERN.fullmatch(path)
    if not match:
        return None
    kind = match.group(2) or match.group(3)
    date = dt.date.fromisoformat(match.group(4)).isoformat()
    return kind, date


def request(client: httpx.Client, url: str, **kwargs) -> httpx.Response:
    for attempt in range(5):
        try:
            response = client.get(url, **kwargs)
            if response.status_code not in (429, 500, 502, 503, 504):
                response.raise_for_status()
                return response
            response.close()
        except httpx.TransportError:
            if attempt == 4:
                raise
        if attempt == 4:
            raise RuntimeError(f"Upstream unavailable: {url}")
        time.sleep(min(2 ** attempt, 16))
    raise RuntimeError("Request failed")


def discover(client: httpx.Client, revision: str) -> tuple[str, list[dict]]:
    api = f"{HUB}/api/datasets/{REPOSITORY}"
    resolved = request(client, f"{api}/revision/{quote(revision, safe='')}").json()["sha"]
    if not re.fullmatch(r"[a-f0-9]{40}", resolved):
        raise ValueError("The source did not return a commit SHA.")
    files = []
    for folder in ("snapshots", "candles_1m"):
        url = f"{api}/tree/{resolved}/{folder}?recursive=true&expand=true&limit=100"
        while url:
            response = request(client, url)
            for item in response.json():
                path = item.get("path", "")
                parsed = parse_path(path)
                if parsed:
                    size = item.get("size") or (item.get("lfs") or {}).get("size")
                    checksum = (item.get("lfs") or {}).get("oid")
                    if not isinstance(size, int) or size <= 0:
                        raise ValueError(f"Missing file size for {path}")
                    if checksum and not re.fullmatch(r"[a-f0-9]{64}", checksum):
                        raise ValueError(f"Invalid SHA-256 for {path}")
                    files.append({"path": path, "kind": parsed[0], "date": parsed[1],
                                  "bytes": size, "sha256": checksum})
            url = response.links.get("next", {}).get("url")
    return resolved, sorted(files, key=lambda f: f["path"])


def local_catalog(root: Path) -> tuple[str, list[dict]]:
    files = []
    for folder in ("snapshots", "candles_1m"):
        for path in sorted((root / folder).glob("*.parquet")):
            relative = path.relative_to(root).as_posix()
            parsed = parse_path(relative)
            if parsed:
                files.append({"path": relative, "kind": parsed[0], "date": parsed[1],
                              "bytes": path.stat().st_size, "sha256": digest(path)})
    fingerprint = hashlib.sha256(json.dumps(files, sort_keys=True).encode()).hexdigest()
    return f"local-{fingerprint}", files


def select_files(files: list[dict], args) -> list[dict]:
    if args.full and (args.date or args.start or args.end):
        raise ValueError("--full cannot be combined with date selectors.")
    if args.date and (args.start or args.end):
        raise ValueError("Use --date or a date range, not both.")
    for value in [*args.date, args.start, args.end]:
        if value:
            dt.date.fromisoformat(value)
    if args.start and args.end and args.start > args.end:
        raise ValueError("--start must be on or before --end.")
    dates = set(args.date)
    if not args.full and not dates and not args.start and not args.end:
        available = sorted({f["date"] for f in files if f["kind"] == "positions"})
        if not available:
            raise ValueError("No position snapshots found.")
        dates.add(available[0])
    selected = [f for f in files if (not args.kind or f["kind"] in args.kind)
                and (not dates or f["date"] in dates)
                and (not args.start or f["date"] >= args.start)
                and (not args.end or f["date"] <= args.end)]
    if not selected:
        raise ValueError("No source files match the selection.")
    missing = dates - {f["date"] for f in selected}
    if missing:
        raise ValueError(f"No source files for dates: {sorted(missing)}")
    return selected


def source_url(revision: str, path: str) -> str:
    return f"{HUB}/datasets/{REPOSITORY}/resolve/{revision}/{quote(path, safe='/')}?download=true"


class RangeReader(io.RawIOBase):
    """Seekable HTTP reader for Parquet footer inspection without fetching data pages."""
    def __init__(self, client: httpx.Client, url: str, size: int):
        self.client, self.url, self.size, self.position = client, url, size, 0

    def readable(self):
        return True

    def seekable(self):
        return True

    def tell(self):
        return self.position

    def seek(self, offset, whence=os.SEEK_SET):
        position = offset if whence == os.SEEK_SET else self.position + offset if whence == os.SEEK_CUR else self.size + offset
        if position < 0:
            raise ValueError("Negative seek")
        self.position = position
        return position

    def read(self, size=-1):
        end = self.size if size < 0 else min(self.size, self.position + size)
        if end <= self.position:
            return b""
        start = self.position
        # Stream so a server ignoring Range cannot download the whole file.
        with self.client.stream("GET", self.url, headers={"Range": f"bytes={start}-{end - 1}"}) as response:
            if response.status_code != 206:
                raise RuntimeError(f"Source does not support range reads ({response.status_code}).")
            if not response.headers.get("Content-Range", "").startswith(f"bytes {start}-{end - 1}/"):
                raise RuntimeError("Invalid source Content-Range.")
            data = response.read()
        if len(data) != end - start:
            raise RuntimeError("Incomplete Parquet footer range.")
        self.position = end
        return data

    def readinto(self, buffer):
        data = self.read(len(buffer))
        buffer[:len(data)] = data
        return len(data)


def type_matches(typ: pa.DataType, expected: str) -> bool:
    return {
        "string": pa.types.is_string(typ) or pa.types.is_large_string(typ),
        "number": pa.types.is_integer(typ) or pa.types.is_floating(typ) or pa.types.is_decimal(typ),
        "bool": pa.types.is_boolean(typ),
        "timestamp": pa.types.is_timestamp(typ),
        "list": pa.types.is_list(typ) or pa.types.is_large_list(typ),
    }[expected]


def inspect_schema(schema: pa.Schema, kind: str) -> dict:
    names = set(schema.names)
    collisions = names & RESERVED
    if collisions:
        raise ValueError(f"{kind}: reserved columns in source: {sorted(collisions)}")
    for name, expected in CONTRACTS[kind].items():
        if name not in names or not type_matches(schema.field(name).type, expected):
            raise ValueError(f"{kind}: missing or incompatible {name} (expected {expected}).")
    if kind == "candles_1m" and schema.field("minute").type.tz not in ("UTC", "Etc/UTC"):
        raise ValueError("Candle timestamps must explicitly use UTC.")
    return {field.name: {"type": str(field.type), "nullable": field.nullable} for field in schema}


def compare_schema(kind: str, baseline: dict, current: dict) -> list[str]:
    warnings = []
    for name in sorted(baseline.keys() & current.keys()):
        if baseline[name]["type"] != current[name]["type"]:
            raise ValueError(f"{kind}: schema drift in {name}: {baseline[name]['type']} -> {current[name]['type']}")
        if baseline[name]["nullable"] != current[name]["nullable"]:
            warnings.append(f"Nullability changed for {name}")
    warnings.extend(f"Added column {name}" for name in sorted(current.keys() - baseline.keys()))
    warnings.extend(f"Missing optional column {name}" for name in sorted(baseline.keys() - current.keys()))
    return warnings


def inspect_file(client, revision, file, local_root, raw_root):
    cached = raw_root / revision / file["path"]
    if cached.exists() and cached.stat().st_size == file["bytes"] and (
        not file["sha256"] or digest(cached) == file["sha256"]
    ):
        schema = pq.read_schema(cached)
    elif local_root:
        schema = pq.read_schema(local_root / file["path"])
    else:
        reader = RangeReader(client, source_url(revision, file["path"]), file["bytes"])
        schema = pq.ParquetFile(reader).schema_arrow
    return inspect_schema(schema, file["kind"])


def download(client: httpx.Client, revision: str, file: dict, raw_root: Path, local_root: Path | None) -> str:
    destination = raw_root / revision / file["path"]
    destination.parent.mkdir(parents=True, exist_ok=True)
    if destination.exists() and destination.stat().st_size == file["bytes"]:
        actual = digest(destination)
        if not file["sha256"] or actual == file["sha256"]:
            return actual
    partial = destination.with_suffix(".parquet.partial")
    for attempt in range(5):
        try:
            if local_root:
                with (local_root / file["path"]).open("rb") as src, partial.open("wb") as out:
                    shutil.copyfileobj(src, out, 1024 * 1024)
            else:
                offset = partial.stat().st_size if partial.exists() else 0
                if offset > file["bytes"]:
                    partial.unlink()
                    offset = 0
                if offset < file["bytes"]:
                    headers = {"Range": f"bytes={offset}-"} if offset else {}
                    with client.stream("GET", source_url(revision, file["path"]), headers=headers) as response:
                        response.raise_for_status()
                        if offset and response.status_code == 206:
                            if not response.headers.get("Content-Range", "").startswith(f"bytes {offset}-"):
                                raise RuntimeError("Invalid resume range.")
                            mode = "ab"
                        elif response.status_code == 200:
                            mode = "wb"
                        else:
                            raise RuntimeError(f"Unexpected download status {response.status_code}")
                        with partial.open(mode) as out:
                            for chunk in response.iter_bytes(1024 * 1024):
                                out.write(chunk)
            if not partial.exists() or partial.stat().st_size != file["bytes"]:
                raise RuntimeError("Downloaded size does not match the pinned catalog.")
            actual = digest(partial)
            if file["sha256"] and actual != file["sha256"]:
                partial.unlink()
                raise RuntimeError("Downloaded SHA-256 does not match the pinned catalog.")
            os.replace(partial, destination)
            return actual
        except (httpx.HTTPError, OSError, RuntimeError) as error:
            if attempt == 4:
                raise RuntimeError(f"{file['path']}: {error}") from error
            time.sleep(min(2 ** attempt, 16))
    raise RuntimeError("Download failed")


def normalized(raw: Path, file: dict, revision: str, checksum: str, args):
    kind = file["kind"]
    frame = pl.scan_parquet(raw)
    if kind == "positions":
        venue = pl.when(pl.col("market").str.contains(":")).then(
            pl.col("market").str.split(":").list.first()).otherwise(pl.lit("hyperliquid"))
        frame = frame.with_columns(venue.alias("venue"), pl.col("user").alias("account"))
    elif kind == "account_values":
        frame = frame.with_columns(
            pl.when(pl.col("dex") == "").then(pl.lit("hyperliquid")).otherwise(pl.col("dex")).alias("venue"),
            pl.col("user").alias("account"))
    else:
        frame = frame.filter(pl.col("asset_class").str.to_lowercase() == "perp").with_columns(
            pl.col("dex").alias("venue"), pl.col("coin").alias("market"),
            pl.col("minute").dt.date().alias("candle_date"))
    if kind != "candles_1m":
        frame = frame.with_columns(pl.lit(dt.date.fromisoformat(file["date"])).alias("snapshot_date"))
    if args.venue:
        frame = frame.filter(pl.col("venue").is_in(args.venue))
    if args.market and kind != "account_values":
        frame = frame.filter(pl.col("market").is_in(args.market))
    frame = frame.with_columns(pl.lit(file["path"]).alias("source_path"),
                               pl.lit(revision).alias("source_revision"),
                               pl.lit(checksum).alias("source_sha256"))
    return frame


def write_partitions(single: Path, destination: Path, columns: list[str], token: str) -> None:
    source = pq.ParquetFile(single)
    schema = source.schema_arrow
    partition = ds.partitioning(pa.schema([schema.field(name) for name in columns]), flavor="hive")
    ds.write_dataset(source.iter_batches(batch_size=32768), destination, schema=schema,
                     format="parquet", partitioning=partition,
                     basename_template=f"part-{token}-{{i}}.parquet",
                     max_open_files=32, max_partitions=65536)


def normalize_file(data: Path, raw: Path, file: dict, revision: str, checksum: str, args) -> dict:
    kind = file["kind"]
    token = hashlib.sha256(file["path"].encode()).hexdigest()[:20]
    # Keep filtered and unfiltered datasets separate across overlapping runs.
    filters = {"venues": sorted(set(args.venue)), "markets": sorted(set(args.market))}
    scope = hashlib.sha256(json.dumps(filters, sort_keys=True).encode()).hexdigest()[:16]
    date_column = "candle_date" if kind == "candles_1m" else "snapshot_date"
    with tempfile.TemporaryDirectory(prefix="normalize-", dir=data / ".staging") as tmp:
        tmp = Path(tmp)
        frame = normalized(raw, file, revision, checksum, args)
        if kind == "candles_1m":
            dates = frame.select(pl.col("candle_date").unique()).collect(engine="streaming")["candle_date"].to_list()
            if any(str(date) != file["date"] for date in dates):
                raise ValueError(f"{file['path']}: candle timestamps cross the named UTC date.")
        null_keys = frame.select(pl.any_horizontal([pl.col(k).is_null() for k in KEYS[kind]]).sum()).collect(engine="streaming").item()
        if null_keys:
            raise ValueError(f"{file['path']}: null deduplication keys.")
        before = frame.select(pl.len()).collect(engine="streaming").item()
        single = tmp / "normalized.parquet"
        frame.unique(subset=KEYS[kind], keep="first").sink_parquet(single, engine="streaming")
        rows = pq.ParquetFile(single).metadata.num_rows
        columns = [date_column, "venue"] + ([] if kind == "account_values" else ["market"])
        write_partitions(single, tmp / "processed", [date_column], token)
        write_partitions(single, tmp / "warehouse", columns, token)
        outputs = []
        for layer in ("processed", "warehouse"):
            target = data / layer / revision / scope / kind
            # A previous interrupted publication may have left files for this source.
            if target.exists():
                for old in target.rglob(f"part-{token}-*.parquet"):
                    old.unlink()
            staging = tmp / layer
            if staging.exists():
                for source in staging.rglob("*.parquet"):
                    dest = target / source.relative_to(staging)
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    os.replace(source, dest)
                    outputs.append(str(dest.relative_to(data)))
    return {"source_rows": pq.ParquetFile(raw).metadata.num_rows,
            "rows_before_dedup": before, "rows": rows, "duplicates_removed": before - rows,
            "outputs": sorted(outputs)}


def run(args) -> None:
    data = args.data_dir.resolve()
    manifests = data / "manifests"
    manifests.mkdir(parents=True, exist_ok=True)
    (data / ".staging").mkdir(parents=True, exist_ok=True)
    with (manifests / ".ingestion.lock").open("a") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as error:
            raise RuntimeError("Another ingestion is running for this data directory.") from error
        with httpx.Client(follow_redirects=True, timeout=httpx.Timeout(120, connect=30),
                          headers={"User-Agent": "StressLab-ingestion/1"}) as client:
            if args.local_root:
                args.local_root = args.local_root.resolve()
                revision, catalog = local_catalog(args.local_root)
            else:
                revision, catalog = discover(client, args.revision)
            files = select_files(catalog, args)
            selection = {"dates": sorted(args.date), "start": args.start, "end": args.end,
                         "venues": sorted(args.venue), "markets": sorted(args.market),
                         "kinds": sorted(args.kind), "full": args.full}
            plan = {"repository": REPOSITORY if not args.local_root else "local files",
                    "revision": revision, "selection": selection, "files": files}
            plan_id = hashlib.sha256(json.dumps(plan, sort_keys=True).encode()).hexdigest()[:20]
            plan_path = manifests / f"plan-{plan_id}.json"
            state_path = manifests / f"progress-{plan_id}.json"
            atomic_json(plan_path, plan)
            total = sum(f["bytes"] for f in files)
            free = shutil.disk_usage(data).free
            estimate = total * 3
            print(f"Revision {revision}\nFiles {len(files)} · download {total / 1e9:.3f} GB")
            print(f"Estimated raw and output space {estimate / 1e9:.3f} GB · free {free / 1e9:.3f} GB")
            print(f"Plan {plan_path}")
            if args.plan:
                return
            if args.full and not args.confirm_full:
                raise ValueError("Full ingestion requires --confirm-full after reviewing the plan.")
            if free < estimate + args.reserve_gb * 1e9:
                raise ValueError("Insufficient disk space for the estimate and reserve.")
            state = read_json(state_path, {"revision": revision, "files": {}})
            baselines = {kind: read_json(manifests / f"schema-{kind}.json", {}) for kind in KINDS}
            schemas = {}
            with futures.ThreadPoolExecutor(max_workers=args.workers) as pool:
                jobs = {pool.submit(inspect_file, client, revision, file, args.local_root, data / "raw"): file for file in files}
                for job in futures.as_completed(jobs):
                    file = jobs[job]
                    schemas[file["path"]] = job.result()
            for file in files:
                kind = file["kind"]
                schema = schemas[file["path"]]
                warnings = compare_schema(kind, baselines[kind], schema)
                baselines[kind].update(schema)
                entry = state["files"].setdefault(file["path"], {})
                entry["schema"] = schema
                entry["schema_warnings"] = warnings
            for kind, baseline in baselines.items():
                if baseline:
                    atomic_json(manifests / f"schema-{kind}.json", baseline)
            atomic_json(state_path, state)
            if args.inspect:
                print(f"Schema inspection complete. Progress {state_path}")
                return
            with futures.ThreadPoolExecutor(max_workers=args.workers) as pool:
                jobs = {pool.submit(download, client, revision, file, data / "raw", args.local_root): file for file in files}
                for job in futures.as_completed(jobs):
                    file = jobs[job]
                    entry = state["files"][file["path"]]
                    try:
                        entry["sha256"] = job.result()
                    except Exception as error:
                        entry["error"] = str(error)
                        atomic_json(state_path, state)
                        raise
                    entry.pop("error", None)
                    entry["checksum_verified"] = bool(file["sha256"])
                    entry["downloaded"] = True
                    atomic_json(state_path, state)
                    print(f"Downloaded {file['path']}")
            for file in files:
                entry = state["files"][file["path"]]
                if entry.get("normalized") and all((data / p).is_file() for p in entry.get("outputs", [])):
                    print(f"Unchanged {file['path']}")
                    continue
                raw = data / "raw" / revision / file["path"]
                try:
                    entry.update(normalize_file(data, raw, file, revision, entry["sha256"], args))
                except Exception as error:
                    entry["error"] = str(error)
                    atomic_json(state_path, state)
                    raise
                entry.pop("error", None)
                entry["normalized"] = True
                atomic_json(state_path, state)
                print(f"Normalized {file['path']}: {entry['rows']} rows")
            print(f"Complete. Progress {state_path}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    ingest = commands.add_parser("ingest")
    ingest.add_argument("--revision", default="main")
    ingest.add_argument("--data-dir", type=Path, default=Path("data"))
    ingest.add_argument("--local-root", type=Path, help="Use a local source tree instead of the hub.")
    ingest.add_argument("--date", action="append", default=[])
    ingest.add_argument("--start")
    ingest.add_argument("--end")
    ingest.add_argument("--venue", action="append", default=[])
    ingest.add_argument("--market", action="append", default=[])
    ingest.add_argument("--kind", choices=KINDS, action="append", default=[])
    ingest.add_argument("--workers", type=int, default=4)
    ingest.add_argument("--reserve-gb", type=float, default=1.0)
    ingest.add_argument("--full", action="store_true")
    ingest.add_argument("--confirm-full", action="store_true")
    ingest.add_argument("--plan", action="store_true")
    ingest.add_argument("--inspect", action="store_true")
    args = parser.parse_args()
    if not 1 <= args.workers <= 8 or args.reserve_gb < 0:
        parser.error("Workers must be 1 to 8 and reserve space must be nonnegative.")
    try:
        run(args)
    except (ValueError, RuntimeError, OSError, httpx.HTTPError, pa.ArrowException, pl.exceptions.PolarsError) as error:
        sys.exit(f"Ingestion failed: {error}")


if __name__ == "__main__":
    main()
