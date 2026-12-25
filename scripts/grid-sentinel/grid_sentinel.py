#!/usr/bin/env python3
"""Grid sentinel: poll a Tuya smart plug over the LAN and push readings to
Anaya's Power ingest endpoint, POST /api/power/ingest.

The plug is on raw grid power, outside the battery backup. When the grid fails
it stops answering, which Anaya reads as an outage. This daemon only reads the
plug and posts; outage and voltage detection, alerts and retention live in Anaya.

Config is entirely via environment (see README.md). The module imports cleanly
without tinytuya/requests so the pure helpers can be unit-tested; those libs
are imported lazily inside the poll/post paths.
"""
import json
import os
import sys
import time

# DP map (Smart Plug AC, product cz, protocol 3.5):
# 1=switch_1(bool) 18=cur_current(mA) 19=cur_power(scale1) 20=cur_voltage(scale1)
# 26=fault(bitmap, 0=OK). Voltage and power are raw tenths, so divide by 10.
MEASURE_DPS = [18, 19, 20]


def _tenths(v):
    return None if v is None else round(float(v) / 10.0, 1)


def _int(v):
    return None if v is None else int(v)


def build_reading(dps, ok, ts, seq):
    """Map a tinytuya dps dict (string keys) to an Anaya reading. dps may be
    None/empty when the plug did not answer (ok=False)."""
    r = {"ts": ts, "seq": seq, "ok": bool(ok)}
    if ok and dps:
        r["voltage"] = _tenths(dps.get("20"))
        r["current_ma"] = _int(dps.get("18"))
        r["power_w"] = _tenths(dps.get("19"))
        sw = dps.get("1")
        r["switch"] = bool(sw) if sw is not None else None
        r["fault"] = _int(dps.get("26"))
    return r


def spool_append(path, readings):
    """Persist readings we failed to POST, one JSON object per line."""
    with open(path, "a", encoding="utf-8") as f:
        for r in readings:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")


def spool_load(path, limit=5000):
    """Read and clear the spool, returning up to `limit` readings (oldest first)."""
    if not os.path.exists(path):
        return []
    out = []
    with open(path, "r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if line:
                try:
                    out.append(json.loads(line))
                except ValueError:
                    pass
    try:
        os.remove(path)
    except OSError:
        pass
    return out[-limit:]


# Anaya accepts at most this many readings per request.
MAX_BATCH = 500


def chunks(readings, size=MAX_BATCH):
    """Split a backlog into pages the endpoint accepts, oldest first."""
    return [readings[i:i + size] for i in range(0, len(readings), size)]


def post_batch(url, token, device, readings):
    """POST a batch; raises on any non-2xx or transport error."""
    import requests

    resp = requests.post(
        url,
        json={"device": device, "readings": readings},
        headers={"Authorization": "Bearer " + token},
        timeout=10,
    )
    resp.raise_for_status()
    return resp.json()


def _env(name, default=None, required=False):
    v = os.environ.get(name, default)
    if required and not v:
        sys.stderr.write(f"grid-sentinel: missing required env {name}\n")
        sys.exit(2)
    return v


def main():
    import tinytuya

    url = _env("GRID_INGEST_URL", required=True)
    token = _env("GRID_INGEST_TOKEN", required=True)
    device = _env("GRID_DEVICE", "smart-plug-ac")
    ip = _env("GRID_PLUG_IP", required=True)
    dev_id = _env("GRID_PLUG_ID", required=True)
    key = _env("GRID_PLUG_KEY", required=True)
    interval = float(_env("GRID_INTERVAL", "2"))
    batch_size = int(_env("GRID_BATCH", "5"))
    spool = _env("GRID_SPOOL", os.path.join(os.path.dirname(os.path.abspath(__file__)), "spool.jsonl"))

    dev = tinytuya.Device(dev_id, ip, key, version=3.5, persist=True)
    dev.set_socketTimeout(max(2, int(interval)))

    state = {}  # merged dps
    batch = []
    seq = 0
    primed = False
    print(f"grid-sentinel: polling {device} at {ip} every {interval}s, posting to {url}", flush=True)

    while True:
        start = time.time()
        ts = time.strftime("%Y-%m-%dT%H:%M:%S%z")
        seq += 1
        ok = False
        try:
            if not primed:
                s = dev.status()
                if isinstance(s, dict) and "dps" in s:
                    state.update(s["dps"])
                    primed = True
            # Force a fresh meter read, then merge whatever comes back.
            dev.updatedps(MEASURE_DPS, nowait=True)
            time.sleep(0.5)
            s = dev.status()
            if isinstance(s, dict) and "dps" in s:
                state.update(s["dps"])
                ok = True
            else:
                primed = False  # reconnect/prime next cycle
        except Exception as e:  # noqa: BLE001: any failure means the plug is unreachable
            primed = False
            sys.stderr.write(f"grid-sentinel: poll error: {e}\n")

        batch.append(build_reading(state if ok else None, ok, ts, seq))

        if len(batch) >= batch_size:
            pages = chunks(spool_load(spool) + batch)
            for index, page in enumerate(pages):
                try:
                    post_batch(url, token, device, page)
                except Exception as e:  # noqa: BLE001: keep the readings and retry next cycle
                    left = [r for rest in pages[index:] for r in rest]
                    spool_append(spool, left)
                    sys.stderr.write(f"grid-sentinel: post failed ({e}); spooled {len(left)}\n")
                    break
            batch = []

        time.sleep(max(0.0, interval - (time.time() - start)))


if __name__ == "__main__":
    main()
