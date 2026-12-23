# S1-C: settings, logging, background jobs (DeepSeek)

**Objective:** implement the three stubs in `cw-core` using only the standard library, `serde` and `toml`.

**May edit:** `crates/core/src/settings.rs`, `logging.rs`, `jobs.rs`.
**Must not edit:** anything else. Keep every public name and signature.

**Required behaviour**
- `Settings::load`: missing file gives defaults; a damaged file gives `AppError::Settings`; missing keys use defaults; unknown keys are ignored; zoom is limited to 90..=150.
- `Settings::save`: create the folder; write a temporary file, then rename it over the old one (must work on Windows).
- `logging`: append to `computerworld.log` in the given folder, one line per message with UTC date, time and level. At `init`, if the file is over 1 MB, rename it to `computerworld.old.log`. Every failure is silently ignored. `log` before `init` does nothing. Thread safe.
- `jobs::spawn`: return immediately and run on a new thread. `progress` sends `Progress` and calls `wake`. Always send exactly one `Finished`, then call `wake`. A panic in `work` becomes `Finished(Err(AppError::InvalidInput(..)))`. Dropping the handle must not crash the job.

**Acceptance:** CI passes with tests for each rule above.

**Test:** tests use a unique folder under `std::env::temp_dir()` and remove it afterwards.
