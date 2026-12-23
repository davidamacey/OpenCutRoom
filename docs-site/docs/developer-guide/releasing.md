# Releasing

There is no release yet. A release follows the same steps as the sibling apps.

1. **Version.** Put the new number in `VERSION`. The image tag (`davidamacey/opencutroom:<VERSION>`) and the server's reported version come from it and the crates' version.
2. **Changelog.** Move the `[Unreleased]` entries of `CHANGELOG.md` under the new version and date (Keep a Changelog).
3. **Release round.** On one pinned commit: both hook stages on every file, the unit tier, the image build and its Trivy gate, a fresh install with `./setup-opencutroom.sh --yes` and `./opencutroom.sh start`, and the browser tier against it. Fix every red at its cause and run the round again.
4. **Image gate.** `scripts/release/trivy_gate.sh image davidamacey/opencutroom:<VERSION>` fails on HIGH and CRITICAL findings unless `scripts/release/trivy-allowlist.txt` names them with a reason. The `image` workflow runs the same gate weekly and on every change to what goes into the image.
5. **Tag.** An annotated tag, `git tag -a v<VERSION>`, then a GitHub release that publishes at once, from `gh`.
6. **Images.** Push the scanned image to Docker Hub. From then on `./setup-opencutroom.sh --prod` and `docker-compose.prod.yml` use it.
7. **Licences.** The image and desktop builds make the third-party licence files and stop on a licence `deny.toml` does not allow ([About and licences](../about.md)). Before publishing a macOS or Windows package, keep the FFmpeg source its written offer promises (`scripts/licenses/ffmpeg.txt`): the FFmpeg 9.0.2 tarball and the builders' library sources, ready to send for three years.
8. **Desktop.** `scripts/build_desktop.sh` (Linux, macOS) and `scripts/build_desktop.ps1` (Windows) build the packages into `apps/desktop/dist/`; attach them to the release. Signing is described in `apps/desktop/README.md`.
9. **Docs.** The `docs` workflow publishes this site from `main`.
