# Contributing

Issues and pull requests are welcome.

- Pure logic lives in `src/tz.rs`, `src/cmd.rs`, `src/store.rs` and `src/view.rs`
  and is unit-tested on the host (`cargo test`). `src/lib.rs` is only the glue to
  the Ferrocord plugin ABI.
- Before sending a PR run:
  `cargo fmt --check`, `cargo clippy --target wasm32-unknown-unknown --lib -- -D warnings`,
  `cargo clippy --all-targets -- -D warnings`, `./build.sh && cargo test`
  (`rustup target add wasm32-unknown-unknown`, and `zip`, are needed).
- Adding or fixing a zone: edit the `ZONES` table in `src/tz.rs` (IANA name,
  standard offset in minutes, DST rule if any) and add a transition test around
  the real change instants. Rules are today's rules, not history.
- Keep the permission list minimal (`plugin.toml`); a new permission needs a
  reason in the PR and a README line.
- Never send messages without an explicit user action, and never store more
  about people than a user id, a display name and a zone.
- Conventional Commits (`feat:`, `fix:`, `docs:`, `test:`, `chore:`).
- Branch from `development` as `feat/*` or `fix/*` and open the PR against `development`.
  The version is bumped automatically (see the Git workflow section in `CLAUDE.md`), never by hand.
