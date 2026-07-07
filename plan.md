# Build your own Pomodoro Clock

A pomodoro timer is a time management tool that alternates focused work sessions with short breaks. In this challenge you'll build one from scratch in Rust, starting as a CLI tool and evolving into a full Linux daemon with desktop notifications and runtime command control.

**What you'll build:**

- **Part 1** — A CLI timer that accepts splits as arguments, counts down with visual feedback, and supports pause/resume/skip via keyboard
- **Part 2** — A daemon that runs in the background, communicates via Unix sockets, sends desktop notifications, and accepts commands like `pause`, `skip`, `add-split`, `status`

**Prerequisites:** Basic Rust familiarity (variables, functions, `match`, `Option`/`Result`). You'll learn everything else along the way.

---

## Part 1 — The CLI Pomodoro

---

### Stage 1: Parse command-line arguments

**Difficulty:** Very Easy · ~5–10 min

**Goal:** Accept `rspom <work_minutes> <break_minutes>` (e.g. `rspom 40 10`). Validate that exactly two positive integers are provided. Print them back to confirm parsing works.

**What you'll learn:**
- `std::env::args()` — read CLI arguments
- `str::parse::<u64>()` — convert strings to numbers
- `match` for error handling

**Dependencies added:** none (stdlib only)

**Test it:**
```
$ cargo run -- 40 10
Work: 40 min, Break: 10 min
$ cargo run -- abc 10
Error: "abc" is not a valid number
$ cargo run -- 40
Error: expected 2 arguments, got 1
```

---

### Stage 2: Countdown with split alternation

**Difficulty:** Easy · ~15–20 min

**Goal:** Implement a second-by-second countdown loop. Alternate between work and break. When work finishes, automatically switch to break. Exit after break finishes.

**What you'll learn:**
- `std::thread::sleep(Duration::from_secs(1))` — pause execution for 1 second
- `loop` / `while` for the main timer loop
- Formatting seconds into `MM:SS`
- `\r` (carriage return) to overwrite the same terminal line
- Structuring a simple state machine (work → break → done)

**Dependencies added:** none (stdlib only)

**Test it:**
```
$ cargo run -- 0 1
 Work   00:01 remaining
 Work   00:00 remaining
 Break  00:01 remaining
 Break  00:00 remaining
--- Session complete! ---
```

---

### Stage 3: Progress bar and session info

**Difficulty:** Medium · ~20–30 min

**Goal:** Replace the raw `MM:SS` with a polished display: a progress bar `[####····]`, session counter (`Work #1`, `Break #1`, `Work #2`…), and a final summary.

**What you'll learn:**
- Terminal escape codes: `\x1b[2K` (clear entire line), `\x1b[1A` (move cursor up)
- Refactoring into a `struct PomodoroSession` with methods
- Calculating progress percentage

**Dependencies added:** none (stdlib only)

**Test it:**
```
$ cargo run -- 0 3
 Work #1  [###·······]  00:03  ████████████░░░░░░  50%
 Break #1 [·······###]  00:03  ░░░░░░████████████  50%
--- Session complete! ---
Work: 3s | Break: 3s | Total: 6s
```

---

### Stage 4: Interactive keyboard controls

**Difficulty:** Medium · ~30–45 min

**Goal:** Listen for key presses without blocking the countdown. Support `p` = pause/resume, `s` = skip to next split, `q` = quit. Show `[PAUSED]` indicator.

**What you'll learn:**
- `std::sync::mpsc::channel` — send messages across threads
- `std::thread::spawn` — run stdin reader on a separate thread
- `Arc<AtomicBool>` / `Arc<Mutex<TimerState>>` — shared mutable state between threads
- Raw terminal input (`std::io::stdin().lock().read_line`) — or the `termion`/`crossterm` crate for single-key reads
- How to handle pause: store remaining time, sleep until unpaused

**Dependencies added:**

| Crate | Version | Purpose |
|-------|---------|---------|
| `crossterm` | `0.28` | Cross-platform terminal control (raw mode, single key input, cursor movement) |

*Alternative: `termion` (Unix-only, simpler). `crossterm` is preferred because it works on all platforms.*

**Test it:**
```
$ cargo run -- 2 1
 Work #1  [#####········]  00:01
[PAUSED]  p=resume q=quit s=skip
 Work #1  [#####········]  00:01
 Work #1  [##########···]  00:00  →  Break #1 starts automatically
 Break #1 [·····#########]  00:00
--- Session complete! ---
```

---

## Part 2 — The Daemon

---

### Stage 5: Unix domain socket server

**Difficulty:** Medium · ~30–40 min

**Goal:** Split the program into two modes: `rspom daemon` (background server) and `rspom start 40 10` / `rspom pause` / etc. (client). The daemon listens on a Unix socket (`/tmp/rspom.sock`), runs the timer, and accepts JSON commands from clients.

**What you'll learn:**
- `std::os::unix::net::UnixListener` and `UnixStream` — create & connect to Unix sockets
- `serde` + `serde_json` — serialize/deserialize commands as JSON
- Enum-based command protocol (`Command::Start { work, break }`, `Command::Pause`, …)
- Reading/writing to sockets with `BufReader`/`BufWriter`
- Thread-per-connection or single-threaded command dispatch
- `clap` for subcommand-based CLI (`rspom daemon`, `rspom start`, …)

**Dependencies added:**

| Crate | Version | Purpose |
|-------|---------|---------|
| `serde` | `1` (features = `["derive"]`) | Derive `Serialize`/`Deserialize` on command/response types |
| `serde_json` | `1` | JSON encoding/decoding over the Unix socket |
| `clap` | `4` (features = `["derive"]`) | Subcommand argument parsing (`daemon`, `start`, `pause`, etc.) |

**Test it:**
```
# Terminal 1: start daemon
$ cargo run -- daemon
Daemon started (PID 12345)

# Terminal 2: send commands
$ cargo run -- start 40 10
{"status":"ok","message":"Timer started: 40 min work → 10 min break"}

$ cargo run -- status
{"status":"ok","state":"running","current_split":"work","remaining_secs":2340}

$ cargo run -- pause
{"status":"ok","message":"Paused"}

$ cargo run -- stop
{"status":"ok","message":"Daemon shutting down"}
```

---

### Stage 6: Daemonize (fork to background)

**Difficulty:** Hard · ~45–60 min

**Goal:** On `rspom daemon`, fork the process, detach from the terminal, write a PID file (`/tmp/rspom.pid`), and redirect I/O to a log file. Provide `rspom daemon stop` that reads the PID file and sends `SIGTERM`.

**What you'll learn:**
- `nix::unistd::fork()` — Unix process forking
- `libc::setsid()` — create a new session (detach from terminal)
- Double-fork pattern to fully daemonize
- Redirecting stdin/stdout/stderr to `/dev/null` or a log file
- `nix::sys::signal::kill()` — send signals
- `signal_hook` — catch `SIGTERM`/`SIGINT` for graceful shutdown
- PID file conventions (lock, stale check, race conditions)

**Dependencies added:**

| Crate | Version | Purpose |
|-------|---------|---------|
| `nix` | `0.29` | Safe Rust wrappers for `fork()`, `setsid()`, `kill()`, `open()` |
| `signal-hook` | `0.3` | Register signal handlers (SIGTERM, SIGINT) for graceful shutdown |
| `libc` | `0.2` | Raw FFI bindings (used by nix under the hood, sometimes needed directly for `umask(0)`) |

**Test it:**
```
$ cargo run -- daemon
# (no output — forked to background)
$ ps aux | grep rspom
user  12345  ...  rs-pomodoro daemon
$ cat /tmp/rspom.pid
12345
$ cargo run -- daemon stop
Daemon (PID 12345) stopped
$ ps aux | grep rspom
# (no process)
```

---

### Stage 7: Desktop notifications

**Difficulty:** Medium · ~20–30 min

**Goal:** When a work or break split finishes, fire a desktop notification. Use `notify-rust` for native notifications, falling back to `notify-send` if the crate isn't suitable.

**What you'll learn:**
- `notify-rust::Notification` — creating and showing desktop notifications
- `std::process::Command` — calling external programs (`notify-send`)
- Optionally: DBus notification spec with `zbus`

**Dependencies added:**

| Crate | Version | Purpose |
|-------|---------|---------|
| `notify-rust` | `4` | Desktop notifications via D-Bus (Linux), works on all major DEs |

**Test it:**
```
# Daemon running with timer active
$ cargo run -- start 0 1
# After 1 second → a desktop notification pops up:
#   "Break over! Time to work."
```

---

### Stage 8: Config file and session persistence

**Difficulty:** Medium · ~30–40 min

**Goal:** Support a config file at `~/.config/rspom/config.toml` with default splits. Allow commands to modify splits at runtime. Persist the session state to `~/.local/share/rspom/session.json` so it survives a daemon restart.

**What you'll learn:**
- `serde` + `toml` — parse TOML config files
- `dirs::config_dir()` / `dirs::data_dir()` — XDG directory conventions
- `std::fs` — create directories, read/write files
- Graceful handling of missing/corrupt files
- `anyhow` for ergonomic error propagation with context

**Dependencies added:**

| Crate | Version | Purpose |
|-------|---------|---------|
| `toml` | `0.8` | Parse/serialize TOML config files |
| `dirs` | `6` | Locate XDG config/data directories |
| `anyhow` | `1` | Error type with `bail!()`, `Context` trait, and backtrace support |

**Test it:**
```
$ cat ~/.config/rspom/config.toml
default_splits = [25, 5, 25, 5, 25, 5, 25, 15]

$ cargo run -- daemon
# reads config on startup, uses 25/5/25/5/25/5/25/15 as default splits

$ cargo run -- add-split 10
{"status":"ok","message":"Split of 10 min added"}

$ cargo run -- pause
# kill daemon with SIGKILL (simulate crash)

$ cargo run -- daemon
# resumes from session.json — timer continues where it left off
```

---

## Bonus stages

### Stage 9: CLI autocomplete

**Difficulty:** Medium · ~30 min

**Goal:** Generate shell completions for bash, zsh, fish using `clap_complete`.

**Dependencies:** `clap_complete = "4"`

### Stage 10: Systemd integration

**Difficulty:** Easy · ~10 min

**Goal:** Provide a systemd user service file so the daemon starts automatically on login and stays alive.

**Dependencies:** none (just a `.service` file)

### Stage 11: Tray icon

**Difficulty:** Hard · ~1 hr

**Goal:** Show a system tray icon that displays current state (work/break/paused) and lets you control the timer with a right-click menu.

**Dependencies:** `tray-item = "0.7"` or `libappindicator` via FFI

### Stage 12: History log

**Difficulty:** Medium · ~30 min

**Goal:** Log completed sessions to `~/.local/share/rspom/history.jsonl`. Support `rspom history` to show daily/weekly stats.

**Dependencies:** none (JSON Lines is just `write!` + `\n`, no extra crate needed)

---

## Complete dependency reference

Here is every crate you'll end up with, gathered across all stages:

```toml
[dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
toml = "0.8"
clap = { version = "4", features = ["derive"] }
crossterm = "0.28"
nix = "0.29"
signal-hook = "0.3"
libc = "0.2"
notify-rust = "4"
dirs = "6"
anyhow = "1"
```

## Rust concepts you'll learn along the way

| Concept | Stage | Why it's needed |
|---------|-------|----------------|
| `std::env::args()` | 1 | Read CLI arguments |
| `str::parse()` | 1 | Convert string to number |
| `match` / error handling | 1 | Validate input |
| `Duration`, `sleep()` | 2 | Timer ticks |
| `loop` / `while` | 2 | Countdown loop |
| Carriage return `\r` | 2 | Overwrite terminal line |
| `struct` with `impl` | 3 | Organise session logic |
| Terminal escape codes | 3 | Clear/update lines |
| `mpsc::channel` | 4 | Thread communication |
| `Arc`, `Mutex` | 4 | Shared mutable state |
| `std::thread::spawn` | 4 | Non-blocking input |
| `clap` derive API | 5 | Subcommand CLI |
| `serde` + `serde_json` | 5 | JSON protocol |
| Unix sockets | 5 | IPC between client & daemon |
| `BufReader`/`BufWriter` | 5 | Socket I/O |
| `nix::unistd::fork()` | 6 | Daemonization |
| `libc::setsid()` | 6 | Detach from terminal |
| Signal handling | 6 | Graceful shutdown |
| PID files | 6 | Track daemon process |
| `notify-rust` | 7 | Desktop notifications |
| `toml` parsing | 8 | Config files |
| XDG dirs (`dirs` crate) | 8 | Config/data directories |
| `anyhow` | 8 | Ergonomic error handling |
| State persistence | 8 | Resume after crash |
