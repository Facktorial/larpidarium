# Releasing

A release is a GitHub release with a ready-to-run `larpidarium` for Linux (x86_64), macOS (Apple
silicon) and Windows, built by `.github/workflows/release.yml`. The binary carries its web pages,
templates and writers inside; each archive also has `README.md`, `LICENSE`, `CHANGELOG.md` and the
examples `lost-abbey` and `guide`. PDFs still need [tectonic](https://tectonic-typesetting.github.io).

Versions follow [SemVer](https://semver.org); before 1.0 a new minor version may change the TOML
format (say so in the changelog).

## Steps

1. Everything for the release is merged on `main` and `CHANGELOG.md` lists it under
   `## Unreleased`.
2. `scripts/release-prep.sh 0.1.0`: sets the version in `Cargo.toml` (and `Cargo.lock`) and turns
   `## Unreleased` into `## [0.1.0] - <today>`.
3. `just ci`.
4. Commit, tag, push:
   ```sh
   git commit -am "chore: release 0.1.0"
   git tag v0.1.0
   git push && git push origin v0.1.0
   ```
5. The `release` workflow checks that the tag matches the version and that the changelog has the
   section, builds the three archives, and publishes the release with the changelog section as
   notes and a `SHA256SUMS` file.

To try the builds without publishing: Actions → release → Run workflow (archives are attached to
the run as artifacts).

## If something fails

- **Tag does not match:** delete the tag (`git tag -d v0.1.0 && git push origin :v0.1.0`), fix the
  version, tag again.
- **A platform fails to build:** the others still upload; fix, then re-run the failed job, or
  delete the release and the tag and tag again.
