import os

if os.environ.get("LLAMP_RENDERER") == "compact":
    from compact_terminal import Terminal
else:
    from vte_terminal import Terminal
