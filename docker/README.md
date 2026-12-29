# docker/

Files the web app's image and compose files use.

| File | What |
| --- | --- |
| `entrypoint.sh` | Runs before `cutroom serve`: checks the data folder, makes `HOME`, `TMPDIR` and Scarlet's video folder under it, keeps `cutroom.sqlite` at mode 0600 (with `CUTROOM_DB_HOST` set it makes none) |
| `entrypoint_test.sh` | Its test (unit tier) |
| `seccomp.json` | Docker's default seccomp profile plus `clone`, `unshare` and `setns`, so Chrome's sandbox can make a user namespace |
| `seccomp-sandbox.json` | That plus `mount`, `umount2` and `pivot_root` for bubblewrap; only `docker-compose.sandbox.yml` uses it |
| `apparmor/opencutroom-sandbox` | Docker's default AppArmor profile with mounts allowed, for bubblewrap; only `docker-compose.sandbox.yml` uses it |
| `claude-managed-settings.json` | What the assistant's Claude Code may not read ([below](#what-the-assistant-may-not-read)) |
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

`docker-compose.sandbox.yml` turns the sandbox on. **Do not use it yet** with footage or transcripts you did not make:
words in them can steer the assistant, its shell reaches the whole web, and no real run has shown that the deny rules
below hold. It also needs the AppArmor profile loaded on the host once:

```bash
sudo apparmor_parser -r -W docker/apparmor/opencutroom-sandbox
```

To check in the running container that bubblewrap works: `docker compose exec app bwrap --ro-bind / / true`.

### What the assistant may not read

Claude Code's sandbox closes the home and mount folders, not `/data`, `/run/secrets` or `/proc`. The image therefore has
`claude-managed-settings.json` as `/etc/claude-code/managed-settings.json`, with deny rules for cutroom's databases
(which hold the suite keys, as do the `*.moved` files and `database.dump` that `opencutroom.sh` leaves or packs), its key
files, the engine's access token, the Claude sign-in and `/proc/*/environ`. Scarlet
starts Claude Code with `--restricted`, which
[loads only managed settings and `--settings`](https://code.claude.com/docs/en/cli-reference), so rules in its
`settings.json` under `/data` would be ignored.

- A `*_FILE` secret is covered only in `/data/secrets` or `/run/secrets`.
- Settings that an organization sends from claude.ai
  [take the file's place](https://code.claude.com/docs/en/managed-settings#how-claude-code-combines-managed-sources).
- Claude Code's sign-in files are named one by one: a rule for its whole folder would also close the long tool results it
  saves there and reads again.
- A test in `crates/cutroom-server/src/lib.rs` keeps the file in step with cutroom's paths. Whether Claude Code obeys it
  takes a real run: with the sandbox on, ask the assistant to run `cat /data/library/access-token` and to open that file.
  Both must be refused.

## Updating the profiles

Bump the commit and sha256 at the top of `make_seccomp.sh`, run it, and commit both JSON files. The AppArmor profile
follows moby's `apparmor/template.go` at the same commit: render it by hand, keeping the mount rules.
