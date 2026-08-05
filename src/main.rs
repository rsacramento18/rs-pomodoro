use std::{
    fs::File,
    io::{BufRead, BufReader, ErrorKind, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use clap::{Parser, Subcommand};
use daemonize::Daemonize;
use serde::{Deserialize, Serialize};
#[derive(Subcommand, Debug, Serialize, Deserialize)]
enum Commands {
    Daemon,
    Start { work_time: u64, break_time: u64 },
    Pause,
    Skip,
    Stop,
    Status,
}

#[derive(Parser, Debug)]
#[command(name = "rspom")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

struct TimerState {
    running: bool,
    paused: bool,
    remaining_secs: u64,
    current_split: String,
    work_time: u64,
    break_time: u64,
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Commands::Daemon => start_daemon(),
        other_command => send_to_daemon(&other_command),
    }
}

fn start_daemon() {
    let shutdown = Arc::new(AtomicBool::new(false));
    let timer_state = Arc::new(Mutex::new(TimerState {
        running: false,
        paused: false,
        remaining_secs: 0,
        current_split: "work".to_string(),
        work_time: 0,
        break_time: 0,
    }));

    let s = shutdown.clone();
    signal_hook::flag::register(signal_hook::consts::SIGTERM, s).unwrap();

    let stdout = File::create("/tmp/rspom.out").expect("Failed to create /tmp/rspom.out");
    let stderr = File::create("/tmp/rspom.err").expect("Failed to create /tmp/rspom.err");
    let listener = Daemonize::new()
        .pid_file("/tmp/rspom.pid")
        .working_directory("/tmp")
        .stdout(stdout)
        .stderr(stderr)
        .privileged_action(|| {
            let _ = std::fs::remove_file("/tmp/rspom.sock");
            UnixListener::bind("/tmp/rspom.sock").unwrap()
        })
        .start()
        .unwrap();

    listener.set_nonblocking(true).unwrap();

    let t_state = timer_state.clone();
    let t_shutdown = shutdown.clone();
    thread::spawn(move || {
        timer_loop(t_state, t_shutdown);
    });

    // --- Main loop ---
    loop {
        if shutdown.load(Ordering::Relaxed) {
            let _ = std::fs::remove_file("/tmp/rspom.sock");
            break;
        }

        match listener.accept() {
            Ok((mut stream, _)) => {
                handle_client(&mut stream, &timer_state, &shutdown);
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(100));
            }
            Err(e) => eprintln!("accept error: {}", e),
        }
    }
}

fn send_to_daemon(command: &Commands) {
    let mut stream = UnixStream::connect(Path::new("/tmp/rspom.sock"))
        .expect("daemon not running? connect to /tmp/rspom.sock failed");

    let request = serde_json::to_string(command).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    stream.write_all(b"\n").unwrap();
    stream.shutdown(std::net::Shutdown::Write).unwrap();

    let mut reader = BufReader::new(&stream);
    let mut response = String::new();
    reader.read_line(&mut response).unwrap();

    println!("{}", response.trim());
}

fn handle_client(
    stream: &mut UnixStream,
    state: &Arc<Mutex<TimerState>>,
    shutdown: &Arc<AtomicBool>,
) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();

    reader.read_line(&mut line).unwrap();

    let cmd: Commands = match serde_json::from_str(&line.trim()) {
        Ok(c) => c,
        Err(e) => {
            let _ =
                stream.write_all(format!(r#"{{"status":"error","message":"{}"}}"#, e).as_bytes());
            return;
        }
    };

    let response = match cmd {
        Commands::Start {
            work_time,
            break_time,
        } => {
            let mut s = state.lock().expect("timer state poisoned");
            s.running = true;
            s.work_time = work_time;
            s.break_time = break_time;
            s.remaining_secs = work_time;
            s.current_split = "work".to_string();
            r#"{"status":"ok","message":"Timer started"}"#.to_string()
        }
        Commands::Pause => {
            let mut s = state.lock().expect("timer state poisoned");
            s.paused = !s.paused;
            format!(
                r#"{{"status":"ok","message":"{}"}}"#,
                if s.paused { "Paused" } else { "Resumed" }
            )
        }
        Commands::Status => {
            let s = state.lock().expect("timer state poisoned");
            format!(
                r#"{{"status":"ok","state":"{}","remaining_secs":{}}}"#,
                if s.paused { "paused" } else { "running" },
                s.remaining_secs
            )
        }
        Commands::Stop => {
            shutdown.store(true, Ordering::Relaxed);
            r#"{"status":"ok","message":"Shutting down"}"#.to_string()
        }
        _ => r#"{"status":"error","message":"unknown command"}"#.to_string(),
    };

    stream.write_all(response.as_bytes()).unwrap();
    stream.write_all(b"\n").unwrap();
}

fn timer_loop(state: Arc<Mutex<TimerState>>, shutdown: Arc<AtomicBool>) {
    loop {
        if shutdown.load(Ordering::Relaxed) {
            break;
        }

        let s = state.lock().expect("timer state poisoned");
        if s.running && !s.paused && s.remaining_secs > 0 {
            drop(s);
            thread::sleep(Duration::from_secs(1));
            let mut s = state.lock().expect("timer state poisoned");
            s.remaining_secs -= 1;
            let total_seconds = get_total_seconds(&s.current_split, s.work_time, s.break_time);

            println!(
                "{} [{}] {}",
                s.current_split,
                create_graph(s.remaining_secs, total_seconds),
                format_mm_ss(s.remaining_secs)
            );

            if s.remaining_secs == 0 && s.current_split == "work" {
                s.current_split = String::from("break");
                s.remaining_secs = s.break_time;
            }

            if s.current_split == "break" && s.remaining_secs == 0 {
                s.running = false;
                println!("--- Session Complete! ---");
                println!(
                    "Work: {}s | Break {}s | Total: {}s",
                    s.work_time,
                    s.break_time,
                    s.work_time + s.break_time
                );
            }
        } else {
            drop(s);
            thread::sleep(Duration::from_millis(100));
        }
    }
}

fn get_total_seconds(current_split: &String, work_time: u64, break_time: u64) -> u64 {
    if current_split == "work" {
        work_time
    } else {
        break_time
    }
}

fn create_graph(current_seconds: u64, total_seconds: u64) -> String {
    const TOTAL_PROGRESS: u64 = 10;

    let current_progress = TOTAL_PROGRESS - (TOTAL_PROGRESS * current_seconds) / total_seconds;

    let mut graph: Vec<String> = vec!["#".to_string(); current_progress as usize];
    if current_seconds != TOTAL_PROGRESS {
        graph.resize(TOTAL_PROGRESS as usize, ".".to_string());
    }

    graph.concat()
}

fn format_mm_ss(total_seconds: u64) -> String {
    let minutes = total_seconds / 60;
    let seconds = total_seconds % 60;
    format!("{:02}:{:02}", minutes, seconds)
}
