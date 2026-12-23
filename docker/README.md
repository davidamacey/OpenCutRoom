# docker/

Files the web app's image and compose files use.

| File | What |
| --- | --- |
| `entrypoint.sh` | Runs before `cutroom serve`: checks the data folder, makes `HOME`, `TMPDIR` and Scarlet's video folder under it, keeps `cutroom.sqlite` at mode 0600 |
| `entrypoint_test.sh` | Its test (unit tier) |
| `seccomp.json` | Docker's default seccomp profile plus `clone`, `unshare` and `setns`, so Chrome's sandbox can make a user namespace |
| `seccomp-sandbox.json` | That plus `mount`, `umount2` and `pivot_root` for bubblewrap; only `docker-compose.sandbox.yml` uses it |
| `apparmor/opencutroom-sandbox` | Docker's default AppArmor profile with mounts allowed, for bubblewrap; only `docker-compose.sandbox.yml` uses it |
| `make_seccomp.sh` | Writes both seccomp files from a pinned, checksummed copy of [moby/profiles](https://github.com/moby/profiles) |

## The data folder

The compose file mounts `CUTROOM_DATA_DIR` with `create_host_path: false`, so a missing folder stops `docker compose
up` with an error, not a root-owned folder. Make it once:

```bash
install -d -o 1000 -g 1000 -m 700 "$CUTROOM_DATA_DIR"
```

If the folder exists but user 1000 cannot write it, the entrypoint prints the same command and waits; the container
shows as unhealthy instead of restarting in a loop.

## The assistant's shell sandbox

Scarlet's assistant runs Claude Code with its bubblewrap sandbox required. Docker's default seccomp and AppArmor
profiles refuse the mounts bubblewrap makes, so in the default setup the assistant runs **without shell tools**. That
is the safe state, and it stays the default.

`docker-compose.sandbox.yml` turns the sandbox on. At start cutroom writes Claude Code read-deny settings for its
databases (which hold the suite keys), its key files, the engine's access token, the Claude sign-in and
`/proc/*/environ` (`crates/cutroom-engine/src/providers/guard.rs`, build review B12). If the log says
`could not write the assistant read guard`, do not use the sandbox. It also needs the AppArmor profile loaded on the
host once:

```bash
sudo apparmor_parser -r -W docker/apparmor/opencutroom-sandbox
```

To check it in the running container: `docker compose exec app bwrap --ro-bind / / true`.

## Updating the profiles

Bump the commit and sha256 at the top of `make_seccomp.sh`, run it, and commit both JSON files. The AppArmor profile
follows moby's `apparmor/template.go` at the same commit: render it by hand, keeping the mount rules.
