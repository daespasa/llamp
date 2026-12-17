"""Integration checks exclusive to the compact renderer, on a private X display."""

import os
import subprocess
import tempfile
from pathlib import Path

assert os.getenv("TERMY_XVFB_TEST") and os.getenv("LLAMP_RENDERER") == "compact"
assert (
    os.getenv("DISPLAY")
    in subprocess.check_output(["ps", "-C", "Xvfb", "-o", "args="], text=True).split()
)

from terminal import Terminal
from smoke import spin
from widgets import Gdk, Gtk


def test(path):
    window = Gtk.Window()
    window.set_default_size(850, 480)
    statuses = []
    t = Terminal(str(path), ["/bin/cat"], 12, statuses.append)
    window.add(t)
    window.show_all()
    try:
        spin(lambda: t.pid and t.cols > 80)
        t.feed(
            b"\x1b[31mred\x1b[0m \x1b]8;;https://example.org\x07link\x1b]8;;\x07\r\n"
        )
        before = t.canvas.paint(0, 10, 21, (0, 0), 0)[0]
        t.feed("dades àéíòú\r\n".encode() + b"log row\r\n" * 20000)
        assert t.canvas.link(0, 4) == "https://example.org"
        assert before == t.canvas.paint(0, 10, 21, (0, 0), 0)[0]
        t.set_search("ÀÉÍÒÚ")
        t.search_find_previous()
        assert t.selected_text() == "àéíòú"
        t.copy()
        clip = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
        assert clip.wait_for_text() == "àéíòú"
        t.search_find_next()
        assert t.selected_text() == "àéíòú"
        t.select_all()
        assert t.selected_text().count("log row") == 20000
        spin(lambda: not t.trim_timer)
        t.feed(b"\x1b[?1049h\x1b[Hvim")
        assert t.canvas.lines(0, 1) == ["vim"]
        t.feed(b"\x1b[?1049l")
        assert t.canvas.lines(0, 2) == ["red link", "dades àéíòú"]
        t.feed(b"more\r\n" * 11000)
        _, row = t.get_cursor_position()
        t.feed(b"last command\r\n")
        assert t.get_cursor_position()[1] == row + 1
        assert t.text_range(row, row, None) == "last command"
        assert t.canvas.state()[2] == 30000
        t.feed(b"\x1b[3J")
        assert t.canvas.first_row() == 0
        assert t.canvas.state()[2] == 0
        assert t.canvas.link(0, 4) is None
        print("Compact archive, ANSI, links, UTF-8 search, selection and clipboard OK")
    finally:
        t.stop()
        window.destroy()
        spin(lambda: t.done)
    assert not statuses


with tempfile.TemporaryDirectory() as d:
    test(Path(d))


def test_restored_shells(root):
    from termy import Window, prefs, load, SHELL
    from compact_terminal import Startup

    prefs()
    config = load(root / "test.json")
    config["projects"] = [
        {"name": name, "group": "Demo", "path": str(root / name), "agents": []}
        for name in ("alpha", "beta")
    ]
    for p in config["projects"]:
        Path(p["path"]).mkdir()
    config.update(
        selected=1, restore=True,
        open_projects=[p["path"] for p in config["projects"]],
    )
    abandoned = Startup(config, SHELL)
    fd, pid, _ = abandoned.pty
    descriptor = Path(f"/proc/self/fd/{fd}")
    original = descriptor.readlink()
    abandoned.close()
    abandoned.close()
    spin(lambda: not Path(f"/proc/{pid}").exists())
    # GLib can reuse the descriptor number for a child watch.
    assert not descriptor.is_symlink() or descriptor.readlink() != original

    startup = Startup(config, SHELL)
    assert startup.take(0, startup.path, SHELL) is None
    assert startup.take(1, str(root / "alpha"), SHELL) is None
    assert startup.take(1, startup.path, ["/bin/false"]) is None
    early_pid = startup.pty[1]
    window = Window(None, config, lambda _: None, startup=startup)
    assert startup.pty is None
    window.present()
    try:
        spin(lambda: window.count(0) == window.count(1) == 1)
        tabs = [window.pages[i].get_nth_page(0).term for i in range(2)]
        spin(lambda: all(t.pid and t.prompt.line() == "" for t in tabs))
        assert tabs[0].pid != tabs[1].pid
        t = window.active()
        assert t is tabs[1] and t.pid == early_pid
        assert t.path == str(root / "beta")
        t.feed_child(b"seq 1 31000\r")
        spin(lambda: t.canvas.state()[2] == 30000 and t.prompt.line() == "")
        t.feed_child(b"echo after-limit\r")
        spin(lambda: t.prompt.blocks and t.prompt.blocks[0][3] == "after-limit")
        assert t.prompt.blocks[0][0] == "echo after-limit"
        print("Restored PTYs and command blocks after 30,000 lines OK")
    finally:
        window.shutdown()
        window.destroy()


with tempfile.TemporaryDirectory() as d:
    test_restored_shells(Path(d))
