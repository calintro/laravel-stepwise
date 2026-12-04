---
name: upgrading-laravel-rust
description: Upgrades Stepwise (the laravel-stepwise crate) to the latest (or a specified) laravel-rust release, reads that release's bundled upgrade guide, applies the breaking-change migrations that affect Stepwise, and verifies clippy, the test suite, and the demo example. Use when asked to upgrade, update, or bump Laravel for Rust / laravel-rust in this repository.
---

# Upgrading Laravel for Rust in Stepwise

Adapted from the official `upgrading-laravel-rust` skill
(`laravel/rust`, `0.x` branch, `.agents/skills/upgrading-laravel-rust/SKILL.md`). That skill is
written for applications; Stepwise is a library crate, so the steps below differ where noted.

Stepwise depends on three Laravel Rust crates that are released together and must always be on
the same version:

| Dependency key     | Crate                    |
| ------------------ | ------------------------ |
| `laravel-rust`     | `laravel-rust`           |
| `laravel_workflow` | `laravel-rust-workflow`  |
| `laravel_console`  | `laravel-rust-console`   |

`Cargo.lock` is gitignored (library crate), so the lockfile is never part of the change.

## 1. Record the Current Version

```sh
cargo pkgid laravel-rust
```

Note the starting version so you know which sections of the upgrade guide apply. Also check for
a local override (`[patch.crates-io]` in `Cargo.toml`, or `.cargo/config.toml` /
`.cargo/config.local.toml`). If one points at a local framework checkout, do not remove it unless
the user asks; read that checkout's `docs/upgrade.md` instead of the registry copy in step 3.

## 2. Upgrade the Three Crates Together

1. Find the latest published version (or use the version the user asked for):

   ```sh
   cargo search laravel-rust --limit 1
   ```

   Use `cargo search`, not `cargo info`: inside this repository `cargo info` reports the version
   already in `Cargo.lock`, not the latest release.

2. Update the requirement:
   - **Patch upgrade** within the same `0.x` series (for example `0.2.0` → `0.2.1`): no
     `Cargo.toml` change is needed.
   - **Minor upgrade** across `0.x` series (for example `0.2` → `0.3`): Cargo will not cross minor
     versions on its own. Change the `version` of **all three** dependencies in `Cargo.toml`
     (for example `version = "0.3"`), keeping `default-features = false` and any `features`.

3. Update the lockfile and confirm:

   ```sh
   cargo update -p laravel-rust -p laravel-rust-workflow -p laravel-rust-console
   cargo pkgid laravel-rust
   ```

## 3. Read the Installed Upgrade Guide

The official skill locates the docs with `writing-laravel-rust-apps/scripts/docs-path.sh`, which
does not exist in this repository. The guide ships inside the `laravel-rust` crate itself, so read
it straight from Cargo's registry, **after** the bump so you read the new release's guide:

```sh
cargo fetch
find "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/laravel-rust-<NEW_VERSION> -path '*/docs/upgrade.md'
```

Read `docs/upgrade.md` in full. The crate root also has an `UPGRADE.md`; use `docs/upgrade.md`,
which holds the per-version sections.

## 4. Apply the Changes That Affect Stepwise

1. Take every version section in the guide newer than the starting version, up to and including
   the new version, and work through them **from oldest to newest**.
2. For each item, search `src/`, `tests/`, `examples/`, and `Cargo.toml` with the item's search
   patterns and migrate every use. Skip items that do not apply.
3. Behavior and default changes (database, queue, HTTP limits, config) usually target
   applications. Decide whether each one changes what Stepwise does or shows (it reads and mutates
   runs through `laravel_workflow::ErasedStore`, serves an embedded SPA, and exposes a JSON API),
   and call out anything that could affect host applications.
4. The guide documents the public `laravel-rust` API, not the internal crates. Diff the workflow
   and console crate sources between the old and new versions to catch changes the guide does
   not mention:

   ```sh
   R="$(echo "${CARGO_HOME:-$HOME/.cargo}"/registry/src/index.crates.io-*)"
   diff -rq "$R/laravel-rust-workflow-<OLD>/src" "$R/laravel-rust-workflow-<NEW>/src"
   diff -rq "$R/laravel-rust-console-<OLD>/src" "$R/laravel-rust-console-<NEW>/src"
   ```

   The old version's sources are only present if it was fetched earlier; if missing, run
   `cargo fetch` on the pre-upgrade revision first or compare against crates.io.

## 5. Verify

```sh
cargo fmt --check
cargo clippy --all-targets
cargo test
cargo run --example demo -- route:list
```

There is no application binary, so the smoke check runs the `demo` example. It should list the
`/workflows` routes; the demo logs one deliberate `billing.reconcile` error while seeding, which
is expected. Fix any compile errors, Clippy warnings, or failing tests until everything passes.

Rebuild the frontend (`frontend/`, output in `dist/`) only if the upgrade required frontend
changes.

## 6. Update Stepwise's Own Metadata

- Update the **Compatibility** line near the top of `README.md` to the new `laravel-rust`
  version.
- A **minor** Laravel Rust upgrade raises Stepwise's minimum supported version, which breaks
  host apps still on the older series. That calls for a new Stepwise minor release: bump
  `version` in `Cargo.toml` and in `frontend/package.json` (run
  `npm version <X.Y.Z> --no-git-tag-version` in `frontend/` so `package-lock.json` follows).
  Confirm the version with the user before bumping. A patch upgrade needs no Stepwise release.
- If the new `laravel-rust` raises its `rust-version`, raise Stepwise's `rust-version` in
  `Cargo.toml` and `MSRV` in `.github/workflows/ci.yml` to match.
- Add an entry to `CHANGELOG.md`.

## 7. Summarize the Upgrade

Report to the user:

- The `laravel-rust` version upgraded from and to (`vX.Y.Z` → `vA.B.C`), and the Stepwise version
  if it changed.
- Each upgrade-guide item that applied, and the files changed.
- Behavior changes worth reviewing, and any changes found in the internal crate diffs.
- Verification results (`fmt`, `clippy`, `test`, demo smoke check).
