# Run the same checks as CI.
check:
    cargo fmt --check
    cargo clippy --all-targets
    cargo test

fmt:
    cargo fmt

snap:
    cargo test
    @echo "Review snapshots with: cargo insta review"

doc:
    cargo doc --no-deps
