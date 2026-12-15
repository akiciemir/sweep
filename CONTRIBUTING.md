# Contributing

1. Fork the repository and create a branch from `main`.
2. Make the change. Keep it small and focused.
3. Run the checks before committing:

   ```powershell
   cargo fmt
   cargo clippy --all-targets -- -D warnings
   cargo test
   ```

4. Add a test for new behavior. The scanner, duplicate finder, treemap layout and cleanup rules are plain functions with tests next to them; tests work in temporary folders and must never remove anything outside them. Anything that removes files goes through `shell::recycle`, never `std::fs::remove_*`, and every path offered for removal must pass `protect::Guard`.
5. Keep `README.md` (English) and `README.tr.md` (Turkish) in step.
6. Use [Conventional Commits](https://www.conventionalcommits.org/) for commit messages, for example `fix: skip junctions in the cleanup size count`.
7. Open a pull request that says what changed and why.

By contributing, you agree that your contribution is licensed under GPL-3.0.
