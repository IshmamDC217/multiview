# multiview: instructions for Claude

This repo is pulled onto many machines (Windows, macOS, Linux, SteamOS, anything else). On whichever one
you are on, your job is usually: **make this device pass its role's checks in `docs/SPEC.md`**.

1. Ask the user which role(s) this device has if they did not say: `sender` (its screen goes on the
   wall), `hub` (runs the server and compositor), `viewer` (shows the wall on a TV). One device can have
   several.
2. Read `docs/SPEC.md` (the contract and the rules for agents) and the matching `docs/platforms/*.md`.
3. `python3 multiview.py info`, then `python3 multiview.py doctor --role <role>`, fix, repeat.
4. Install the login service for each role, then `doctor --role <role> --final` must exit 0.

Hard rules (details in SPEC.md, "Rules for an agent"):
- Never edit the checks in `mvkit/doctor.py` or loosen the stream contract to get a pass.
- Per-device settings only in `multiview.local.json` (gitignored). Do not commit or push; tell the user
  what changed in tracked files so they can commit it and pull it on the other machines.
- Stdlib-only Python: do not add pip dependencies to the app.

Code map: `multiview.py` CLI; `mvkit/capture.py` capture recipes + pipeline; `encoders.py` H.264
encoder choice; `hub.py` MediaMTX + compositor; `sender.py`, `viewer.py`; `doctor.py` the checks;
`discovery.py` LAN beacon; `config.py` defaults.
