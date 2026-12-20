import argparse
import datetime as dt
import hashlib
import fcntl
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import httpx
import pyarrow as pa
import pyarrow.parquet as pq

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import ingest


class IngestionTests(unittest.TestCase):
    def test_schema_drift_and_selection(self):
        original = {"size": {"type": "double", "nullable": False}}
        added = {**original, "new": {"type": "string", "nullable": True}}
        self.assertEqual(ingest.compare_schema("positions", original, added), ["Added column new"])
        with self.assertRaisesRegex(ValueError, "schema drift"):
            ingest.compare_schema("positions", original, {"size": {"type": "string", "nullable": False}})
        args = argparse.Namespace(full=False, date=[], start=None, end=None, kind=[])
        files = [{"date": "2025-12-15", "kind": "positions"},
                 {"date": "2025-12-16", "kind": "positions"}]
        self.assertEqual(ingest.select_files(files, args), files[:1])

    def test_download_resumes_partial_and_checks_hash(self):
        payload = b"a" * (1024 * 1024) + b"b" * 123
        file = {"path": "snapshots/positions_2025-12-15.parquet", "bytes": len(payload),
                "sha256": hashlib.sha256(payload).hexdigest()}
        seen = []

        class Interrupted(httpx.SyncByteStream):
            def __iter__(self):
                yield payload[:1024 * 1024]
                raise httpx.ReadError("interrupted")

        def handler(request):
            seen.append(request.headers.get("range"))
            if len(seen) == 1:
                return httpx.Response(200, stream=Interrupted())
            return httpx.Response(206, headers={"Content-Range": f"bytes 1048576-{len(payload)-1}/{len(payload)}"},
                                  content=payload[1024 * 1024:])

        with tempfile.TemporaryDirectory() as tmp, httpx.Client(transport=httpx.MockTransport(handler)) as client:
            with patch.object(ingest.time, "sleep"):
                checksum = ingest.download(client, "a" * 40, file, Path(tmp), None)
            self.assertEqual(checksum, file["sha256"])
            self.assertEqual(seen, [None, "bytes=1048576-"])
            self.assertEqual((Path(tmp) / ("a" * 40) / file["path"]).read_bytes(), payload)

    def test_local_normalization_is_idempotent_and_scopes_are_separate(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "source" / "snapshots"
            source.mkdir(parents=True)
            rows = [
                {"user": "a", "market": "BTC", "size": 1.0, "notional": 100.0, "entry_price": 100.0,
                 "liquidation_price": 80.0, "leverage_type": "cross", "leverage": 2,
                 "funding_pnl": 0.0, "account_value": 100.0, "account_mode": "cross"},
                {"user": "a", "market": "BTC", "size": 1.0, "notional": 100.0, "entry_price": 100.0,
                 "liquidation_price": 80.0, "leverage_type": "cross", "leverage": 2,
                 "funding_pnl": 0.0, "account_value": 100.0, "account_mode": "cross"},
                {"user": "b", "market": "xyz:ETH", "size": -1.0, "notional": 50.0, "entry_price": 50.0,
                 "liquidation_price": None, "leverage_type": "cross", "leverage": 2,
                 "funding_pnl": 0.0, "account_value": 100.0, "account_mode": "cross"},
            ]
            pq.write_table(pa.Table.from_pylist(rows), source / "positions_2025-12-15.parquet")
            data = root / "data"
            command = [sys.executable, str(Path(ingest.__file__).resolve()), "ingest",
                       "--local-root", str(source.parent), "--data-dir", str(data), "--reserve-gb", "0"]
            def run(extra=()):
                return subprocess.run([*command, *extra], check=True, text=True, capture_output=True).stdout

            run()
            self.assertIn("Unchanged", run())
            run(("--market", "BTC"))
            manifests = [json.loads(p.read_text()) for p in (data / "manifests").glob("progress-*.json")]
            self.assertEqual(len(manifests), 2)
            entries = [next(iter(m["files"].values())) for m in manifests]
            self.assertEqual(sorted(e["rows"] for e in entries), [1, 2])
            self.assertEqual(sorted(e["duplicates_removed"] for e in entries), [1, 1])
            for entry in entries:
                self.assertTrue(all((data / path).exists() for path in entry["outputs"]))
                self.assertTrue(entry["checksum_verified"])
            self.assertEqual(len(list((data / "warehouse").glob("*/*/positions"))), 2)

    def test_failed_normalization_records_error_and_resumes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "source" / "snapshots"
            source.mkdir(parents=True)
            row = {"user": "a", "market": "BTC", "size": -2.0, "notional": 100.0,
                   "entry_price": 50.0, "liquidation_price": 40.0, "leverage_type": "cross",
                   "leverage": 2, "funding_pnl": 0.0, "account_value": 100.0, "account_mode": "cross"}
            pq.write_table(pa.Table.from_pylist([row, row]), source / "positions_2025-12-15.parquet")
            args = argparse.Namespace(data_dir=root / "data", local_root=source.parent, date=[],
                start=None, end=None, venue=[], market=[], kind=[], full=False, confirm_full=False,
                reserve_gb=0, workers=1, plan=False, inspect=False)
            with patch.object(ingest, "normalize_file", side_effect=ValueError("interrupted")):
                with self.assertRaisesRegex(ValueError, "interrupted"):
                    ingest.run(args)
            progress = next((args.data_dir / "manifests").glob("progress-*.json"))
            entry = next(iter(json.loads(progress.read_text())["files"].values()))
            self.assertTrue(entry["downloaded"])
            self.assertEqual(entry["error"], "interrupted")
            ingest.run(args)
            entry = next(iter(json.loads(progress.read_text())["files"].values()))
            self.assertTrue(entry["normalized"])
            self.assertNotIn("error", entry)
            self.assertEqual(entry["duplicates_removed"], 1)
            self.assertEqual(entry["rows"], 1)

    def test_concurrent_ingestion_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            (data / "manifests").mkdir()
            args = argparse.Namespace(data_dir=data)
            with (data / "manifests" / ".ingestion.lock").open("a") as lock:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                with self.assertRaisesRegex(RuntimeError, "Another ingestion"):
                    ingest.run(args)


if __name__ == "__main__":
    unittest.main()
