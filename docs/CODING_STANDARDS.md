# Coding standards

- `cargo fmt`; `cargo clippy -- -D warnings` must pass. No `unsafe`.
- No `unwrap`, `expect` or `panic!` outside tests.
- Errors: return `cw_core::Result`. Messages shown to users are plain English.
- Names: `snake_case` files and functions, `CamelCase` types. One clear job per file, ideally under 300 lines.
- Colours and sizes come only from `cw_ui::tokens`.
- Logic is testable without a window; unit tests go in the same file.
- Never log customer details, ID numbers or passwords, and never store ID numbers or passwords.
  Customer name, phone, village and note are stored only in the billing records.
- No new dependencies. If one seems necessary, ask the lead and explain why.
