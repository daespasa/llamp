"""Ejecutar en Xvfb y HOME temporal, como smoke_commands.py."""

from measure import sample
import os, shlex, subprocess, tempfile
from pathlib import Path
import cairo
from smoke_commands import key, wait, spin, Window, load, prefs
from file_panel import Explorer, local_files


def test(root):
    prefs()
    data = load(root / "data.json")
    project = root / "demo"
    project.mkdir()
    for item in data["projects"]:
        item["path"] = str(project)
    data["notifications"] = False
    first = project / "a 'b.txt"
    first.write_text("demo")
    folder = project / "z"
    folder.mkdir()
    (folder / "ok.txt").write_text("ok")
    for ext in ["js", "php", "md", "sql", "ini"]:
        (project / ("code." + ext)).write_text("demo")
    with cairo.PDFSurface(str(project / "sample.pdf"), 100, 100) as surface:
        ctx = cairo.Context(surface)
        for i in range(2):
            ctx.show_text(str(i))
            ctx.show_page()
    assert not local_files(["file:///tmp/x%0A"])
    w = Window(None, data, lambda _: None)
    w.present()
    try:
        t = w.active()
        spin(lambda: t.prompt.line() == "" and t.has_focus())
        key("ctrl+shift+l")
        e = w.extra
        assert isinstance(e, Explorer)
        spin(lambda: len(e.model) == 8)
        sample("tree")
        e.tree.expand_row(e.model[0].path, False)
        spin(lambda: e.model[0, 0][1] == "ok.txt")
        e.tree.collapse_row(e.model[0].path)
        for i in range(1, 7):
            e.tree.row_activated(e.model[i].path, e.tree.get_column(0))
            spin(lambda: e.title.get_text() == e.model[i][1])
            assert e.view.get_child().get_buffer().get_char_count() == 4
            sample("file-" + Path(e.title.get_text()).suffix[1:])
        e.open(project / "sample.pdf")
        spin(lambda: e.next.get_sensitive())
        e.next.clicked()
        spin(lambda: e.prev.get_sensitive())
        print("PDF 2 páginas y 6 formatos OK", flush=True)
        sample("pdf")

        def mouse(*args):
            subprocess.run(["xdotool", *map(str, args)], check=True)
            wait(180)

        def move(widget, x, y):
            x, y = widget.translate_coordinates(w, x, y)
            _, x0, y0 = w.get_window().get_origin()
            mouse("mousemove", x0 + x, y0 + y)

        cell = e.tree.get_cell_area(e.model[1].path, e.tree.get_column(0))
        move(e.tree, 65, cell.y + cell.height // 2)
        mouse("mousedown", 1)
        mouse("mousemove_relative", 30, 3)
        move(t, 100, 100)
        mouse("mousemove_relative", 5, 0)
        mouse("mouseup", 1)
        print("Entrada", repr(t.prompt.line()), flush=True)
        assert t.prompt.line() == shlex.quote(str(first))
        assert not t.prompt.blocks
        sample("drop")
        page = t.get_parent()
        page.account = "codex-work"
        w.shell()
        wait()
        w.notify_agent(page, "Atención")
        assert page.notice
        w.go_session(w.index, page.get_parent(), page)
        assert not page.notice
        sample("notice")
        print("Arrastre y avisos OK")
    finally:
        w.shutdown()
        w.destroy()


if __name__ == "__main__":
    assert (
        os.getenv("TERMY_XVFB_TEST")
        and os.getenv("DISPLAY")
        in subprocess.check_output(
            ["ps", "-C", "Xvfb", "-o", "args="], text=True
        ).split()
    )
    with tempfile.TemporaryDirectory() as d:
        test(Path(d))
