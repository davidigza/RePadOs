# RePadOS

[Launcher v0.1.4](docs/launcher-014.md)

[Graphics Engine v0.1.3](docs/graphics-013.md) · [v0.1.2 hardware baseline](docs/graphics.md) · [Home screen preview](build/home.png)

J81 development infrastructure. Start with the [engineering review, hardware matrix and recovery plan](docs/j81.md). No hardware actions are automated.

From the project root on macOS with Git, Python 3.10+ and the four populated upstream checkouts including Hoolock history, run these offline checks.

```sh
python3 -IB scripts/doctor.py
python3 -IB scripts/check_sources.py
python3 -B -m unittest discover -s tests
```

Doctor prints JSON to stdout. Exit 1 means USB inventory unavailable or unsupported. Exit 0 means the registry was readable, even with no tablet. Tool paths indicate discovery only. No pairing, serial output, USB transfers or automatic logging. Review host paths before sharing. Source verification checks the index and working checkouts against [the reviewed snapshot](sources.lock.json). It does not authenticate binaries or fetch missing dependencies.
