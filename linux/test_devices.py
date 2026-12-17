import tempfile
import unittest
from pathlib import Path

from devices import aliases, ssh_args


class DeviceTests(unittest.TestCase):
    def test_literal_hosts(self):
        with tempfile.TemporaryDirectory() as tmp:
            config = Path(tmp) / "config"
            self.assertEqual(aliases(config), [])
            config.write_text(
                'Host dev stage !test *.local # ignore\n  HostName other\nHOST=Dev "lab"\nMatch exec "ignored"\nHost * -x\n'
            )
            self.assertEqual(aliases(config), ["dev", "stage", "lab"])

    def test_destinations(self):
        self.assertEqual(ssh_args("dev"), ["/usr/bin/ssh", "--", "dev"])
        self.assertEqual(
            ssh_args("test@::1", "2222"),
            ["/usr/bin/ssh", "-p", "2222", "--", "test@::1"],
        )
        for host in ["", "-x", "test@-o", "a;echo", "a b", "a@b@c", "example:22"]:
            with self.assertRaises(ValueError):
                ssh_args(host)
        for port in ["0", "65536", "-1", "1 2"]:
            with self.assertRaises(ValueError):
                ssh_args("dev", port)
