# A second instance

Two instances on one machine need their own clone, name, data folder, and address or port:

```bash
git clone https://github.com/davidamacey/OpenCutRoom.git opencutroom2
cd opencutroom2
COMPOSE_PROJECT_NAME=opencutroom2 CUTROOM_DATA_DIR="$HOME/opencutroom2-data" CUTROOM_BIND_ADDR=127.0.0.2 \
    ./setup-opencutroom.sh --build
./opencutroom.sh start
```

Setup names the `CUTROOM_*` variables it found in your environment and asks before writing them: answer `y`. `COMPOSE_PROJECT_NAME` is always written.

`--build` builds the image from the clone. Leave it out to use the published image.

- `COMPOSE_PROJECT_NAME` names the containers (the app is `<name>-app`), so the two do not replace each other.
- Two instances cannot publish the same address and port. The example gives the second its own address: `127.0.0.2` is a second loopback address on Linux, reached at `http://127.0.0.2:5673`. On a home network, give each a different address of the machine.
- Or give it its own port on the same address: put `CUTROOM_PORT=5683` (any free port) in place of `CUTROOM_BIND_ADDR=127.0.0.2`, and open `http://127.0.0.1:5683`. Browsers do not keep cookies apart by port, so in one browser, signing in to one instance then signs you out of the other; separate addresses (or browser profiles) avoid that.
- Each has its own [database](database.md): its own `<name>_pgdata` volume and its own password in its `secrets/`.
- They can share the footage folder (it is mounted read-only), but never the data folder.
- The second one gets its own password.
