use std::{
    env, fmt,
    num::ParseIntError,
    sync::{Arc, mpsc::channel},
    thread::{self, current, sleep},
    time::Duration,
};

use crossterm::{
    event::{Event, KeyCode, poll, read},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode},
};

#[derive(Debug)]
enum ArgError {
    NoSuficientArgs(usize),
    WorkMinutesNotFound(ParseIntError),
    BreakMinutesNotFound(ParseIntError),
}

impl fmt::Display for ArgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArgError::NoSuficientArgs(x) => write!(f, "expected  2 arguments got {x}"),
            ArgError::WorkMinutesNotFound(e) => write!(f, "work minutes not found {e}"),
            ArgError::BreakMinutesNotFound(e) => write!(f, "break minutes not found {e}"),
        }
    }
}

struct PomodoroSession {
    session_id: u64,
    work_time: u64,
    break_time: u64,
}

fn main() -> Result<(), ArgError> {
    enable_raw_mode().unwrap();
    let mut session_counter = 0;
    let args: Vec<String> = env::args().collect();

    if args.len() < 3 {
        return Err(ArgError::NoSuficientArgs(args.len()));
    }

    let work_break_seconds: (u64, u64) = (
        args[1]
            .parse::<u64>()
            .map_err(ArgError::WorkMinutesNotFound)?,
        args[2]
            .parse::<u64>()
            .map_err(ArgError::BreakMinutesNotFound)?,
    );

    let mut sessions: Vec<PomodoroSession> = Vec::new();

    session_counter += 1;
    sessions.push(PomodoroSession {
        session_id: session_counter,
        work_time: work_break_seconds.0,
        break_time: work_break_seconds.1,
    });

    let (sender, receiver) = channel();
    let keep_alive = Arc::new(());
    let keep_alive_clone = Arc::clone(&keep_alive);

    let handle = thread::spawn(move || {
        execute!(std::io::stdout()).unwrap();

        while Arc::strong_count(&keep_alive_clone) > 1 {
            if poll(Duration::from_millis(100)).unwrap_or(false) {
                let _ = match read().unwrap() {
                    Event::Key(event) => sender.send(event.code),
                    _ => Ok(()),
                };
            }
        }
    });

    println!("");

    for session in sessions {
        let mut work_time = session.work_time;
        let mut break_time = session.break_time;
        let mut paused = false;

        while work_time > 0 {
            match receiver.try_recv() {
                Ok(key) => match key {
                    KeyCode::Char('p') => toggle_pause(&mut paused),
                    KeyCode::Char('q') => {
                        disable_raw_mode().unwrap();
                        println!("Exiting...");
                        break;
                    }
                    _ => {}
                },
                _ => {}
            }
            avance_time(paused, &mut work_time, session.session_id, session.work_time, "Work".to_string());
        }
        println!();

        while break_time > 0 {
            match receiver.try_recv() {
                Ok(key) => match key {
                    KeyCode::Char('p') => toggle_pause(&mut paused),
                    KeyCode::Char('q') => {
                        disable_raw_mode().unwrap();
                        println!("Exiting...");
                        break;
                    }
                    _ => {}
                },
                _ => {}
            }
            avance_time(paused, &mut break_time, session.session_id, session.break_time, "Break".to_string());
        }
        disable_raw_mode().unwrap();
        println!("--- Session Complete! ---");
        println!(
            "Work: {}s | Break {}s | Total: {}s",
            session.work_time,
            session.break_time,
            session.work_time + session.break_time
        );
    }
    drop(keep_alive);
    handle.join().unwrap();

    Ok(())
}

fn toggle_pause(paused: &mut bool) {
    *paused = !*paused;
    if *paused == true {
        println!("\r[PAUSED]  p=resume q=quit s=skip\r");
    } else {
        println!("");
    }
}

fn avance_time(paused: bool, current_seconds: &mut u64, session_id: u64, total_seconds: u64, label: String) {
    if paused != true {
        sleep(Duration::from_secs(1));
        *current_seconds -= 1;
        println!(
            "\r\x1b[1A{} #{} [{}] {}\r",
            label,
            session_id,
            create_graph(*current_seconds, total_seconds),
            format_mm_ss(*current_seconds)
        );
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
