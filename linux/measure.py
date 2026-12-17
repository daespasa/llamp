"""Optional process-tree snapshots from the isolated desktop suites."""

import os


def sample(label):
    if os.getenv("LLAMP_MEASURE") != "1":
        return
    assert os.getenv("TERMY_XVFB_TEST") and os.getenv("DISPLAY")
    import psutil

    process = psutil.Process()
    pss = uss = 0
    for p in (process, *process.children(recursive=True)):
        try:
            info = p.memory_full_info()
            pss += info.pss
            uss += info.uss
        except psutil.NoSuchProcess:
            pass
    print("PSS", label, pss, flush=True)
    print("USS", label, uss, flush=True)
