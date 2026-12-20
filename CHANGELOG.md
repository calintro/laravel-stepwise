# Changelog

All notable changes to `laravel-stepwise` are documented here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html). Until 1.0, a minor release
(such as 0.2) may contain breaking changes.

## [Unreleased]

## [0.4.0] - 2026-12-20

The version skips 0.3 so that `laravel-stepwise` and `laravel-rust` share the same minor version.

### Changed

- **Breaking:** requires Laravel for Rust 0.4 (`laravel-rust`, `laravel-rust-workflow`, and
  `laravel-rust-console` 0.4). Applications still on `laravel-rust` 0.2 should stay on
  `laravel-stepwise` 0.2.
- The console recognizes a CSRF token mismatch by the `X-CSRF-Error: token-mismatch` response
  header, since Laravel for Rust 0.3 answers it with `403` instead of `419`.

Stepwise's own API, routes, and configuration are unchanged.

### Upgrading

Bump `laravel-rust` to 0.4 in your application (see its bundled upgrade guide), then:

```sh
cargo add laravel-stepwise@0.4
```

## [0.2.0] - 2026-12-03

### Changed

- **Breaking:** requires Laravel for Rust 0.2 (`laravel-rust`, `laravel-rust-workflow`, and
  `laravel-rust-console` 0.2). Applications still on `laravel-rust` 0.1 should stay on
  `laravel-stepwise` 0.1.
- Declared the minimum supported Rust version (`rust-version = "1.99"`), inherited from
  `laravel-rust` 0.2.

Stepwise's own API, routes, and configuration are unchanged.

### Upgrading

Bump `laravel-rust` to 0.2 in your application (see its bundled upgrade guide), then:

```sh
cargo add laravel-stepwise@0.2
```

## [0.1.0] - 2026-12-02

Initial release: the operational web console for Laravel Rust Durable Workflows, with run
listing and filters, a run inspector with a step timeline, retry / cancel / resume / wake overdue
/ prune actions, a fail-closed authorization gate, read-only mode, secret redaction, and a
self-contained embedded SPA.

[Unreleased]: https://github.com/calintro/laravel-stepwise/compare/v0.4.0...HEAD
[0.4.0]: https://github.com/calintro/laravel-stepwise/compare/v0.2.0...v0.4.0
[0.2.0]: https://github.com/calintro/laravel-stepwise/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/calintro/laravel-stepwise/releases/tag/v0.1.0
