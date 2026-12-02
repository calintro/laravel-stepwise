# Stepwise (`laravel-stepwise`)

The operational console for **Laravel Rust** Durable Workflows.

Inspect running, waiting, overdue, failed, and completed workflow runs directly inside your Laravel Rust application — zero external infrastructure, database-agnostic via Laravel's official `ErasedStore`, and embedded UI assets via `laravel::embed!`.

> **Status:** Early development (`0.1.x`, targeting `laravel-rust 0.1.4`).

## Planned Features (v0.1.0)

- **Zero-config UI embed:** Register `StepwiseServiceProvider` in `with_providers` and get `/workflows` with embedded frontend assets (no Node, Inertia, or MiniJinja required in the host app).
- **Store-agnostic:** Uses `laravel::workflow::Manager::store()` (`ErasedStore`) — works with PostgreSQL, SQLite, MySQL, Memory, or custom stores.
- **Operational Visibility:** Filter runs by status, workflow name, and `workflow_attributes` (e.g., `tenant=acme`), view detailed step/sleep/wait timelines, outputs, errors, and overdue runs.
- **Safe Actions:** Explicit authorization gate (denied in production by default), configurable sensitive field redaction, plus Retry, Cancel (with reason), and manual Resume for `wait_for` tokens.

## License

Dual-licensed under either [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
