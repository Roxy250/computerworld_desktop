# Coding standards

- `cargo fmt`; `cargo clippy -- -D warnings` must pass. No `unsafe`.
- No `unwrap`, `expect` or `panic!` outside tests.
- Errors: return `cw_core::Result`. Messages shown to users are plain English.
- Names: `snake_case` files and functions, `CamelCase` types. One clear job per file, ideally under 300 lines.
- Colours and sizes come only from `cw_ui::tokens`.
- Logic is testable without a window; unit tests go in the same file.
- Never log or store customer names, ID numbers or passwords.
- No new dependencies. If one seems necessary, ask the lead and explain why.
