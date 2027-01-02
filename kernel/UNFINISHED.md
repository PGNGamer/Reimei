# Shelved, unfinished: Windows programs on the from-scratch kernel

Stopped on 2027-01-02, when Reimei went back to its Linux base.

- `core/`, `abi/`, `sdk/`: files in memory, page control, per-thread GS and fault delivery. Compiles; never run.
- `apps/windows/`: loader, memory, threads, exceptions, maths, printf. About half written, never compiled, not in the workspace. Missing: `kernel32`, `crt`, `stdio`, `user`, `gdi`, `console`, `advapi`, `msi`, `cab`.
- Nothing starts an .exe or installs an .msi. The sound work on `claude/project-thread-0t13oq` (6c75c04) is not merged here; it conflicts at the end of `Shared` in `abi/src/lib.rs` and in the module list of `sdk/src/lib.rs`.
