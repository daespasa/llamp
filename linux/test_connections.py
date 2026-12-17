import base64
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import connections as api


class ConnectionsTest(unittest.TestCase):
    def test_ticket(self):
        self.assertEqual(api.branch_ticket("feature/demo-101-revision"), "DEMO-101")
        self.assertEqual(api.branch_ticket("main"), "")

    def test_jira_query_is_encoded(self):
        with (
            patch.object(api, "HOST", "demo"),
            patch.object(api, "READER") as reader,
            patch("connections.subprocess.run") as run,
        ):
            reader.read_bytes.return_value = b"unreviewed"
            with self.assertRaises(ValueError):
                api.issues("demo")
            run.assert_not_called()
            query = "test; $(exit)"
            run.return_value.returncode = 0
            run.return_value.stdout = b'[{"key":"TEST-1"},{"key":"../unsafe"}]'
            with patch.object(
                api, "REVIEWED", api.hashlib.sha256(b"unreviewed").hexdigest()
            ):
                self.assertEqual(api.issues(query, True), [{"key": "TEST-1"}])
            args = run.call_args.args[0]
            self.assertNotIn(query, " ".join(args))
            self.assertEqual(
                json.loads(base64.urlsafe_b64decode(args[-1] + "===")),
                {"query": query, "sprint": True},
            )

    def test_vault(self):
        with (
            tempfile.TemporaryDirectory() as tmp,
            patch.object(api, "project_id", return_value="test"),
        ):
            vault = Path(tmp) / "Notas"
            project = vault / "10-Proyectos/test"
            project.mkdir(parents=True)
            note = project / "Estado.md"
            note.write_text("demo")
            (vault / "otra nota.md").write_text("otra")
            outside = Path(tmp) / "privado.md"
            outside.write_text("fuera")
            (project / "enlace.md").symlink_to(outside)
            names, scoped = api.notes("demo", vault=vault)
            self.assertTrue(scoped)
            self.assertEqual(names, ["10-Proyectos/test/Estado.md"])
            self.assertEqual(api.read_note(names[0], vault), "demo")
            self.assertEqual(
                api.notes("demo", "otra", False, vault)[0], ["otra nota.md"]
            )
            self.assertIn("otra%20nota.md", api.note_url("otra nota.md", vault))
            with self.assertRaises(ValueError):
                api.read_note("10-Proyectos/test/enlace.md", vault)
