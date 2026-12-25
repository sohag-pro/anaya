# Grid sentinel

A small daemon that polls a Tuya smart plug over the LAN (tinytuya, protocol 3.5) and posts its
readings to Anaya's `POST /api/power/ingest`. The plug sits on raw grid power, outside the battery
backup, so when the grid fails it stops answering and Anaya opens an outage. The daemon only reads
the plug and posts. Outage and voltage detection, alerts and retention all live in Anaya.

## Install

Run it on any always-on machine on the same LAN as the plug. Keep it outside the app's deploy
directory if your deploy replaces that directory.

```bash
sudo install -d -o anaya -g anaya /opt/grid-sentinel
cp grid_sentinel.py requirements.txt grid-sentinel.service /opt/grid-sentinel/
cd /opt/grid-sentinel
python3 -m venv .venv
./.venv/bin/pip install -r requirements.txt
```

### Settings

The plug's device id and local key come from the tinytuya wizard (`python -m tinytuya wizard`). The
ingest token must match `GRID_INGEST_TOKEN` in Anaya's environment. Write the env file with mode 600:

```bash
umask 077
cat > /opt/grid-sentinel/grid-sentinel.env <<'ENV'
GRID_INGEST_URL=https://anaya.example.com/api/power/ingest
GRID_INGEST_TOKEN=<same as GRID_INGEST_TOKEN in Anaya>
GRID_DEVICE=smart-plug-ac
GRID_PLUG_IP=192.168.1.50
GRID_PLUG_ID=<device id from the wizard>
GRID_PLUG_KEY=<local key from the wizard>
GRID_INTERVAL=2
GRID_BATCH=5
ENV
chmod 600 /opt/grid-sentinel/grid-sentinel.env
```

Secrets never go in the repository. Only the env file holds the plug key and the ingest token.

### Run under systemd

```bash
sudo cp grid-sentinel.service /etc/systemd/system/grid-sentinel.service
sudo systemctl daemon-reload
sudo systemctl enable --now grid-sentinel
journalctl -u grid-sentinel -f
```

## On the Anaya side

Set `GRID_INGEST_TOKEN` and any threshold overrides (see `.env.example`) in Anaya's environment and
restart the app. The Power screen fills in as readings arrive.

## Operating notes

- Reserve the plug's address in the router so `GRID_PLUG_IP` stays valid. If it moves, update the
  env file and restart.
- Pairing the plug again in Smart Life changes its local key. Run the wizard again, update
  `GRID_PLUG_KEY` and restart.
- Run one poller per plug. Two pollers fight over the plug's single session.
- When Anaya is unreachable, for example because the outage took the internet down too, readings
  queue in `spool.jsonl` and flush on the next successful post, 500 per request, so the outage's
  timeline survives. Anaya ignores replays it has already seen.
- `python3 -I test_grid_sentinel.py` checks the pure helpers.
