use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
};
use windows::core::BOOL;

use crate::process::{Helper, data_folder};

/// Makes this executable ask the running app to start a program, instead of opening the app.
pub const START_FLAG: &str = "--start";
/// Tells the AI's commands where this executable is.
const APP_VARIABLE: &str = "BRUNOLLM_APP";
/// Tells this executable which running app to ask.
const INBOX_VARIABLE: &str = "BRUNOLLM_INBOX";
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// The programs that the AI started for the user. They go on after an answer, but never outlive the app.
#[derive(Default)]
pub struct Programs {
    started: Mutex<Vec<Program>>,
}

struct Program {
    name: String,
    helper: Helper,
}

/// A running program, as shown in the window and to the AI.
#[derive(Clone, Debug, PartialEq)]
pub struct Running {
    /// The first process, which identifies the program even after that process has ended.
    pub id: u32,
    pub name: String,
    pub has_window: bool,
}

#[derive(Serialize, Deserialize)]
struct Order {
    name: String,
    program: PathBuf,
    args: Vec<String>,
    folder: PathBuf,
}

type Answer = std::result::Result<u32, String>;

impl Programs {
    /// Starts taking orders from the AI's commands.
    pub fn listen() -> Arc<Self> {
        let programs = Arc::new(Self::default());
        let listener = Arc::clone(&programs);
        thread::spawn(move || {
            let Ok(inbox) = inbox() else {
                return;
            };
            // An earlier app may have had the same process ID.
            let _ = fs::remove_dir_all(&inbox);
            let _ = fs::create_dir_all(&inbox);
            loop {
                listener.take_orders(&inbox);
                thread::sleep(POLL_INTERVAL);
            }
        });
        programs
    }

    pub fn running(&self) -> Vec<Running> {
        let mut started = self.started.lock().unwrap();
        started.retain(|program| !program.helper.process_ids().is_empty());
        if started.is_empty() {
            return Vec::new();
        }
        let owners: Vec<u32> = windows().into_iter().map(|(_, owner)| owner).collect();
        started
            .iter()
            .map(|program| {
                let ids = program.helper.process_ids();
                Running {
                    id: program.helper.child.id(),
                    name: program.name.clone(),
                    has_window: owners.iter().any(|owner| ids.contains(owner)),
                }
            })
            .collect()
    }

    /// Asks a program to close, as its X button does. It may ask the user to save first.
    pub fn close(&self, id: u32) {
        let started = self.started.lock().unwrap();
        for program in started.iter().filter(|it| it.helper.child.id() == id) {
            program.close_windows();
        }
    }

    /// Ends a program and everything it started at once.
    pub fn force_close(&self, id: u32) {
        self.started
            .lock()
            .unwrap()
            .retain(|program| program.helper.child.id() != id);
    }

    /// Lets programs close normally for a moment, and then ends whatever is left.
    pub fn close_all(&self) {
        const PATIENCE: Duration = Duration::from_secs(3);
        let asked = Instant::now();
        for program in self.started.lock().unwrap().iter() {
            program.close_windows();
        }
        while asked.elapsed() < PATIENCE && self.running().iter().any(|it| it.has_window) {
            thread::sleep(POLL_INTERVAL);
        }
        self.started.lock().unwrap().clear();
        if let Ok(inbox) = inbox() {
            let _ = fs::remove_dir_all(inbox);
        }
    }

    fn take_orders(&self, inbox: &Path) {
        for entry in fs::read_dir(inbox).into_iter().flatten().flatten() {
            let file = entry.path();
            if file
                .extension()
                .is_none_or(|extension| extension != "order")
            {
                continue;
            }
            let answer: Answer = self.take_order(&file).map_err(|error| format!("{error:#}"));
            let _ = fs::remove_file(&file);
            let _ = write_whole(&file.with_extension("answer"), &answer);
        }
    }

    fn take_order(&self, file: &Path) -> Result<u32> {
        self.start(serde_json::from_slice(&fs::read(file)?)?)
    }

    fn start(&self, order: Order) -> Result<u32> {
        let mut command = Command::new(&order.program);
        command
            .args(&order.args)
            .current_dir(&order.folder)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let helper = Helper::spawn(&mut command)
            .with_context(|| format!("Could not start {}", order.program.display()))?;
        let id = helper.child.id();
        self.started.lock().unwrap().push(Program {
            name: order.name,
            helper,
        });
        Ok(id)
    }
}

impl Program {
    fn close_windows(&self) {
        let ids = self.helper.process_ids();
        for (window, owner) in windows() {
            if ids.contains(&owner) {
                // SAFETY: a window that is gone by now only makes this fail.
                let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
        }
    }
}

/// Lets the commands of an AI's tool start programs through this app.
pub fn allow_starting(command: &mut Command) -> Result<()> {
    command
        .env(APP_VARIABLE, env::current_exe()?)
        .env(INBOX_VARIABLE, inbox()?);
    Ok(())
}

/// Asks the running app to start a program, and returns what to tell the AI. The arguments are a name to
/// show, the program, and its own arguments.
pub fn order(args: impl Iterator<Item = OsString>) -> Result<String> {
    let inbox = env::var_os(INBOX_VARIABLE).context("Only works for commands run by BrunoLLM")?;
    let mut args = args.map(|arg| arg.to_string_lossy().into_owned());
    let (Some(name), Some(program)) = (args.next(), args.next()) else {
        bail!("Usage: {START_FLAG} <name> <program> [arguments]");
    };
    let order = Order {
        name,
        program: program.into(),
        args: args.collect(),
        folder: env::current_dir()?,
    };
    let id = send(Path::new(&inbox), &order)?;
    Ok(format!("Started as process {id}"))
}

fn send(inbox: &Path, order: &Order) -> Result<u32> {
    const PATIENCE: Duration = Duration::from_secs(10);
    let file = inbox.join(format!("{}.order", std::process::id()));
    write_whole(&file, order)?;
    let answer = file.with_extension("answer");
    let asked = Instant::now();
    while asked.elapsed() < PATIENCE {
        if let Ok(text) = fs::read(&answer) {
            let _ = fs::remove_file(&answer);
            return serde_json::from_slice::<Answer>(&text)?.map_err(|error| anyhow!(error));
        }
        thread::sleep(POLL_INTERVAL);
    }
    let _ = fs::remove_file(&file);
    bail!("BrunoLLM did not answer")
}

/// Writes a file so that nobody can read half of it.
fn write_whole(file: &Path, content: &impl Serialize) -> Result<()> {
    let unfinished = file.with_extension("unfinished");
    fs::write(&unfinished, serde_json::to_vec(content)?)?;
    fs::rename(unfinished, file)?;
    Ok(())
}

/// Each running app has its own, so that a program belongs to the app whose AI started it.
fn inbox() -> Result<PathBuf> {
    let app = std::process::id().to_string();
    Ok(data_folder()?.join("programs").join(app))
}

/// Every visible window with the process that owns it.
fn windows() -> Vec<(HWND, u32)> {
    unsafe extern "system" fn collect(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` is the vector below, which outlives the enumeration.
        unsafe {
            if IsWindowVisible(window).as_bool() {
                let mut owner = 0;
                GetWindowThreadProcessId(window, Some(&mut owner));
                (*(found.0 as *mut Vec<(HWND, u32)>)).push((window, owner));
            }
        }
        true.into()
    }
    let mut found: Vec<(HWND, u32)> = Vec::new();
    // SAFETY: `collect` is only called before this returns.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut found as isize)) };
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(program: &str, args: &[&str]) -> Order {
        Order {
            name: "Test".into(),
            program: program.into(),
            args: args.iter().map(|&arg| arg.into()).collect(),
            folder: env::temp_dir(),
        }
    }

    fn wait_until(condition: impl Fn() -> bool) {
        let started = Instant::now();
        while !condition() {
            assert!(started.elapsed() < Duration::from_secs(10), "took too long");
            thread::sleep(POLL_INTERVAL);
        }
    }

    #[test]
    fn lists_a_program_until_it_is_closed() {
        let programs = Programs::default();
        let id = programs
            .start(order("ping", &["-n", "30", "127.0.0.1"]))
            .unwrap();
        let expected = Running {
            id,
            name: "Test".into(),
            has_window: false,
        };
        assert_eq!(programs.running(), [expected]);
        programs.force_close(id);
        assert!(programs.running().is_empty());
    }

    #[test]
    fn forgets_a_program_that_ends_by_itself() {
        let programs = Programs::default();
        programs.start(order("cmd", &["/c", "exit"])).unwrap();
        wait_until(|| programs.running().is_empty());
    }

    #[test]
    fn takes_orders_and_reports_errors() {
        let inbox = env::temp_dir().join(format!("brunollm-test-{}", std::process::id()));
        fs::create_dir_all(&inbox).unwrap();
        let programs = Programs::default();
        thread::scope(|scope| {
            for (program, starts) in [("ping", true), ("no-such-program", false)] {
                let sent =
                    scope.spawn(|| send(&inbox, &order(program, &["-n", "30", "127.0.0.1"])));
                while !sent.is_finished() {
                    programs.take_orders(&inbox);
                    thread::sleep(POLL_INTERVAL);
                }
                assert_eq!(sent.join().unwrap().is_ok(), starts, "{program}");
            }
        });
        assert_eq!(programs.running().len(), 1);
        fs::remove_dir_all(inbox).unwrap();
    }

    #[test]
    #[ignore = "opens a window"]
    fn closes_a_window_normally() {
        let programs = Programs::default();
        let id = programs.start(order("charmap", &[])).unwrap();
        wait_until(|| programs.running().iter().any(|it| it.has_window));
        programs.close(id);
        wait_until(|| programs.running().is_empty());
    }
}
