//! AEROLITH: a Wayland compositor with its desktop built in.

mod actions;
mod backend;
mod capture;
mod cursor;
mod handlers;
mod idle;
mod input;
mod ipc;
mod lock;
mod pacing;
mod priority;
mod render;
mod shell_host;
mod spawn;
mod state;
mod texture;
mod watch;
mod xwayland;

use std::path::PathBuf;
use std::process::ExitCode;

use aerolith_config::Config;
use smithay::reexports::calloop::EventLoop;
use smithay::reexports::wayland_server::Display;
use tracing::{error, info};

use backend::Backend;
use state::Aerolith;

const HELP: &str = "\
AEROLITH, a Wayland desktop.

  aerolith-wm                    start on this virtual terminal, or in a window
                                 if a desktop is already running
  aerolith-wm --nested           always in a window
  aerolith-wm --config FILE      use another config file
  aerolith-wm --check-config     read the config and list what is wrong
  aerolith-wm --headless 1920x1080@60[,...]
                                 without any display, for tests
  aerolith-wm msg ...            control the running session (msg --help)
  aerolith-wm --version";

#[derive(PartialEq)]
enum Where {
    Auto,
    Nested,
    Headless(Vec<(i32, i32, i32)>),
}

fn parse_outputs(text: &str) -> Option<Vec<(i32, i32, i32)>> {
    text.split(',')
        .map(|one| {
            let (size, hz) = one.split_once('@').unwrap_or((one, "60"));
            let (w, h) = size.split_once('x')?;
            let (w, h, hz) = (w.parse().ok()?, h.parse().ok()?, hz.parse().ok()?);
            ((64..=16384).contains(&w) && (64..=16384).contains(&h) && (1..=1000).contains(&hz))
                .then_some((w, h, hz))
        })
        .collect()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "msg") {
        return match ipc::client(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("{err}");
                ExitCode::FAILURE
            }
        };
    }
    let mut place = Where::Auto;
    let mut config = Config::default_path();
    let mut check = false;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--nested" => place = Where::Nested,
            "--headless" => match args.next().as_deref().and_then(parse_outputs) {
                Some(outputs) => place = Where::Headless(outputs),
                None => return usage("--headless needs sizes such as 1920x1080@60"),
            },
            "--config" => match args.next() {
                Some(path) => config = PathBuf::from(path),
                None => return usage("--config needs a file"),
            },
            "--check-config" => check = true,
            "--version" => {
                println!("aerolith-wm {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "-h" | "--help" => {
                println!("{HELP}");
                return ExitCode::SUCCESS;
            }
            other => return usage(&format!("unknown option {other}")),
        }
    }
    if check {
        return check_config(&config);
    }

    let filter = tracing_subscriber::EnvFilter::try_from_env("AEROLITH_LOG")
        .unwrap_or_else(|_| "info,smithay=warn,zbus=warn,cosmic_text=warn,usvg=error".into());
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        .init();

    match run(place, config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            error!("{err}");
            ExitCode::FAILURE
        }
    }
}

fn usage(problem: &str) -> ExitCode {
    eprintln!("{problem}\n\n{HELP}");
    ExitCode::from(2)
}

fn check_config(path: &std::path::Path) -> ExitCode {
    let (_, problems) = Config::load(path);
    if problems.is_empty() {
        println!("{}: no problems", path.display());
        return ExitCode::SUCCESS;
    }
    for p in problems {
        match p.line {
            Some(line) => println!("{}:{line}: {}", path.display(), p.message),
            None => println!("{}: {}", path.display(), p.message),
        }
    }
    ExitCode::FAILURE
}

fn run(place: Where, config: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    give_memory_back();
    raise_file_limit();
    let mut event_loop: EventLoop<'static, Aerolith> = EventLoop::try_new()?;
    let handle = event_loop.handle();
    // Before any thread starts, so that all of them leave signals to this one.
    watch::signals(&handle)?;

    let inside = ["WAYLAND_DISPLAY", "DISPLAY"]
        .iter()
        .any(|v| std::env::var_os(v).is_some_and(|v| !v.is_empty()));
    let backend = match place {
        Where::Headless(outputs) => Backend::Headless(Box::new(backend::headless::Headless::new(
            &handle, outputs,
        )?)),
        Where::Nested => Backend::Winit(Box::new(backend::winit::Winit::new(&handle)?)),
        Where::Auto if inside => Backend::Winit(Box::new(backend::winit::Winit::new(&handle)?)),
        Where::Auto => Backend::Tty(Box::new(backend::tty::Tty::new(&handle)?)),
    };
    let display = Display::<Aerolith>::new()?;
    let mut state = Aerolith::new(
        display,
        handle.clone(),
        event_loop.get_signal(),
        backend,
        config,
    )?;
    backend::start(&mut state)?;
    watch::config(&handle, &state.config_path);
    state.idle.reset();
    state.start_xwayland();
    if state.backend.is_real_session() {
        priority::raise();
    }
    info!(
        version = env!("CARGO_PKG_VERSION"),
        display = state.socket_name,
        "ready"
    );

    event_loop.run(None, &mut state, Aerolith::after_dispatch)?;

    info!("ending the session");
    state.session_ended();
    Ok(())
}

/// Pictures go back to the system as soon as they are freed. By default the
/// allocator learns from the first large one to keep them: some 70 MB.
fn give_memory_back() {
    #[cfg(target_env = "gnu")]
    // SAFETY: only changes a setting, before any other thread exists.
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, 256 * 1024);
    }
}

/// Every client needs several descriptors, every buffer one more.
fn raise_file_limit() {
    // SAFETY: plain libc calls on a local value.
    unsafe {
        let mut limit: libc::rlimit = std::mem::zeroed();
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) == 0 {
            limit.rlim_cur = limit.rlim_max;
            libc::setrlimit(libc::RLIMIT_NOFILE, &limit);
        }
    }
}
