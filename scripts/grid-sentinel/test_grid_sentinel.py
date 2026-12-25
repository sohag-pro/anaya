#!/usr/bin/env python3
"""Standalone self-test for grid_sentinel pure helpers. Run isolated:

    python3 -I scripts/grid-sentinel/test_grid_sentinel.py

No tinytuya or requests needed: both are imported lazily.
"""
import os
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import grid_sentinel as gs  # noqa: E402


def test_build_reading_maps_dps():
    r = gs.build_reading({"20": 2312, "18": 243, "19": 151, "1": True, "26": 0}, True, "ts", 7)
    assert r["ok"] is True
    assert r["seq"] == 7
    assert r["voltage"] == 231.2, r
    assert r["current_ma"] == 243
    assert r["power_w"] == 15.1, r
    assert r["switch"] is True
    assert r["fault"] == 0


def test_build_reading_offline_has_no_measurements():
    r = gs.build_reading(None, False, "ts", 8)
    assert r == {"ts": "ts", "seq": 8, "ok": False}, r


def test_spool_round_trip_and_clear():
    fd, path = tempfile.mkstemp(suffix=".jsonl")
    os.close(fd)
    os.remove(path)
    try:
        assert gs.spool_load(path) == []
        gs.spool_append(path, [{"ts": "a", "seq": 1, "ok": True}, {"ts": "b", "seq": 2, "ok": False}])
        loaded = gs.spool_load(path)
        assert len(loaded) == 2
        assert loaded[0]["ts"] == "a" and loaded[1]["ok"] is False
        assert gs.spool_load(path) == []  # cleared after load
    finally:
        if os.path.exists(path):
            os.remove(path)


def test_backlogs_split_into_pages_the_endpoint_accepts():
    pages = gs.chunks(list(range(1201)))
    assert [len(p) for p in pages] == [500, 500, 201]
    assert pages[0][0] == 0 and pages[-1][-1] == 1200
    assert gs.chunks([]) == []


def main():
    tests = [v for k, v in sorted(globals().items()) if k.startswith("test_") and callable(v)]
    for t in tests:
        t()
        print(f"ok  {t.__name__}")
    print(f"\n{len(tests)} passed")


if __name__ == "__main__":
    main()
