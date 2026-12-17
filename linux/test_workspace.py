import datetime as dt
import json
import subprocess
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import patch

import workspace as ws


class WorkspaceTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def test_clean_start(self):
        path = self.root / "workspace"
        data = ws.load(path)
        self.assertEqual(len(data["projects"]), 1)
        self.assertEqual(path.stat().st_mode & 0o777, 0o600)
        data["projects"][0]["name"] = "Nuevo"
        ws.save(data, path)
        self.assertEqual(ws.load(path)["projects"][0]["name"], "Nuevo")

    def test_migration(self):
        import os, sqlite3
        from contextlib import closing

        legacy = self.root / "io.github.daespasa.termy"
        local = legacy / "localstorage"
        local.mkdir(parents=True)
        project = dict(
            name="Demo",
            path=str(self.root),
            color="Menta",
            group="Equipo",
            agents=[dict(name="Review", instruction="Tests", effort="high")],
        )
        data = dict(
            projects=[project],
            account="codex-work",
            name="Demo",
            selected=str(self.root),
            devices=[dict(host="build", user="demo", port="2200")],
            restore=True,
            openProjects=[str(self.root)],
        )
        with closing(sqlite3.connect(local / "tauri_localhost_0.localstorage")) as db:
            db.execute("CREATE TABLE ItemTable (key TEXT,value BLOB)")
            db.execute(
                "INSERT INTO ItemTable VALUES (?,?)",
                ("termy-v1", json.dumps(data).encode("utf-16le")),
            )
            db.commit()
        with closing(sqlite3.connect(legacy / "commands.sqlite3")) as db:
            db.execute("CREATE TABLE flows(name TEXT)")
            db.execute("INSERT INTO flows VALUES ('test')")
            db.commit()
        config = self.root / "workspace.json"
        with patch.object(ws, "CONFIG", config), patch.dict(
            os.environ, XDG_DATA_HOME=str(self.root)
        ):
            saved = ws.load(config)
            self.assertEqual(saved["projects"][0]["agents"][0]["prompt"], "Tests")
            self.assertEqual(saved["projects"][0]["agents"][0]["effort"], "high")
            self.assertEqual(saved["devices"][0]["target"], "demo@build")
            self.assertEqual(saved["projects"][0]["color"], "mint")
            self.assertEqual(saved["default_account"], "codex-work")
            self.assertTrue(saved["restore"])
            saved["nickname"] = "New"
            ws.save(saved, config)
            self.assertEqual(ws.load(config)["nickname"], "New")
        with closing(sqlite3.connect(self.root / "termy/commands.sqlite3")) as db:
            self.assertEqual(db.execute("SELECT name FROM flows").fetchone()[0], "test")

    def test_limits(self):
        folder = self.root / "sessions" / dt.date.today().strftime("%Y/%m/%d")
        folder.mkdir(parents=True)
        event = {
            "timestamp": dt.datetime.now(dt.UTC).isoformat(),
            "type": "event_msg",
            "payload": {
                "type": "token_count",
                "rate_limits": {
                    "primary": {
                        "window_minutes": 300,
                        "used_percent": 75,
                        "resets_at": int(time.time()) + 600,
                    },
                    "secondary": {
                        "window_minutes": 10080,
                        "used_percent": 17,
                        "resets_at": 1,
                    },
                },
            },
        }
        file = folder / "test.jsonl"
        file.write_text(json.dumps(event) + "\ninvalid\n")
        _, windows = ws.quota(self.root)
        self.assertEqual([x[1] for x in windows], [25, None])
        event["payload"]["rate_limits"]["limit_id"] = "other"
        file.write_text(json.dumps(event))
        self.assertEqual(ws.quota(self.root), (None, []))

    def test_unchanged_files_are_not_reopened(self):
        folder = self.root / "sessions" / dt.date.today().strftime("%Y/%m/%d")
        folder.mkdir(parents=True)
        file = folder / "sample.jsonl"
        file.write_text("invalid")
        with patch.object(
            ws, "snapshots", return_value=[(1, [(300, 50, 100)])]
        ) as reader:
            with patch.object(ws, "time") as clock:
                clock.time.return_value = 10
                self.assertEqual(ws.quota(self.root)[1][0][1], 50)
            with patch.object(ws, "time") as clock:
                clock.time.return_value = 110
                self.assertIsNone(ws.quota(self.root)[1][0][1])
            reader.assert_called_once_with([file])
            file.write_text("changed size")
            ws.quota(self.root)
            self.assertEqual(reader.call_count, 2)

    def test_python_fallback(self):
        file = self.root / "sample.jsonl"
        file.write_text(
            '{"type":"event_msg","timestamp":"2026-01-01T00:00:00Z","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":10,"window_minutes":300,"resets_at":42}}}}'
        )
        native = ws.snapshots([file])
        with patch.object(ws, "READER", self.root / "missing"):
            self.assertEqual(ws.snapshots([file]), native)
            self.assertEqual(native[0][1], [(300, 90, 42)])

    def test_no_shell(self):
        text = 'Demo "$(echo hi)"\nNueva línea'
        cmd = ws.command(ws.DEFAULT, ws.new_agent("Test", text), "/tmp/a b.png")
        self.assertTrue(cmd[0].endswith("/" + ws.DEFAULT))
        self.assertEqual(json.loads(cmd[2].split("=", 1)[1]), text)
        self.assertEqual(cmd[-1], "/tmp/a b.png")
        with self.assertRaises(ValueError):
            ws.command("../x")

    def test_browser(self):
        self.assertEqual(ws.address("localhost:5000"), "http://localhost:5000")
        self.assertEqual(ws.address("example.org"), "https://example.org")
        for value in ["file:///etc/hosts", "data://test", "https://user@site", ""]:
            with self.assertRaises(ValueError):
                ws.address(value)

    def test_worktree(self):
        with patch.object(
            subprocess,
            "check_output",
            side_effect=["tema\n", "worktree /tmp\x00branch refs/heads/a\x00"],
        ):
            self.assertEqual(ws.git_info("/home"), ("tema", ["/home", "/tmp"]))
