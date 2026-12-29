//! Runs plugin calls in worker processes, so that a call that does not end can be ended.
//!
//! A worker is Kanso's own program started with [`WORKER_FLAG`]: Kanso's `main` hands such a
//! start to [`serve_if_asked`] before anything of the app begins, so a worker has no window and
//! nothing of the app but the sandbox. It reads calls on its standard input, writes what they
//! log and how they end on its standard output, one JSON document per line, and runs one call
//! at a time with [`run_hook_until`]. A plugin's requests leave from its worker, through the
//! same checks.
//!
//! [`WorkerPool`] is the other end, in Kanso. A call goes to an idle worker of its plugin, or
//! to a new one, and is waited for until its deadline at most: a worker whose call has not
//! ended by then is ended, and whatever kept the call going (one long built-in operation, a
//! stop the script swallowed, a full heap, a request a host holds) ends with it. A worker whose
//! call ended waits for the next call of its plugin, and is ended after [`IDLE_TIME`] without
//! one. A worker whose standard input closes, because Kanso was quit or died, stops at once,
//! even in the middle of a call; on Windows it is also in a job that Windows ends with Kanso, and
//! on a Mac it watches Kanso's process and ends with it.

use super::http::{HttpTransport, UreqTransport};
use super::runtime::{
    hook_error, lock, run_hook_until, took_longer, HookCall, HookError, HookOutput, LogSink, RunLimits,
    MAX_LOG_LINES,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// What Kanso's program is started with to be a worker, alone.
pub const WORKER_FLAG: &str = "--kanso-plugin-worker";
/// Bumped whenever the lines below change, so that a worker of another Kanso (a copy updated
/// while the old one ran) is not used.
const PROTOCOL: u32 = 1;
/// How a worker's first line starts, wherever it is in the line: the test program that stands
/// in for Kanso's in tests writes a line of its own first.
const HELLO_START: &str = r#"{"kansoPluginWorker":"#;
/// How long a worker whose call ended is kept for the next call of its plugin.
pub const IDLE_TIME: Duration = Duration::from_secs(60);
/// Idle workers kept per plugin: the calls of one plugin mostly come one after another.
const MAX_IDLE_PER_PLUGIN: usize = 1;
/// How often the process of a worker in a call is looked at, besides what it writes: a worker
/// that died is told by its process even when its output stays open (see [`start_process`]).
const WATCH_EVERY: Duration = Duration::from_millis(250);
/// How long what a worker wrote before its process ended is still waited for.
const LAST_LINES: Duration = Duration::from_millis(500);

/// A call, as Kanso sends it to a worker.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CallLine {
    plugin_id: String,
    code: String,
    hosts: Vec<String>,
    settings: BTreeMap<String, String>,
    storage: BTreeMap<String, String>,
    locale: String,
    app_version: String,
    hook: String,
    args: Value,
    limits: RunLimits,
    /// What was left until the call's deadline when it was sent.
    left: Duration,
}

/// What a worker writes.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum WorkerLine {
    /// Its first line, with [`PROTOCOL`]: tells a worker from any other program.
    KansoPluginWorker(u32),
    /// A log line of the call, as soon as it is written.
    Log(String),
    /// How the call ended.
    Ended(Ending),
}

#[derive(Debug, Serialize, Deserialize)]
struct Ending {
    ok: bool,
    /// The answer as JSON text, when `ok`: read by Kanso as deep as the worker read it, which
    /// it would not be one level further down in this line
    value: String,
    /// Why it failed, when not.
    message: String,
    storage: Option<BTreeMap<String, String>>,
}

type Output = Mutex<Box<dyn Write + Send>>;

fn write_line(output: &Output, line: &WorkerLine) -> std::io::Result<()> {
    let mut text = serde_json::to_string(line).map_err(std::io::Error::other)?;
    text.push('\n');
    let mut output = lock(output);
    output.write_all(text.as_bytes())?;
    output.flush()
}

/// When this program was started as a worker (with [`WORKER_FLAG`] alone), serves calls on its
/// standard input and output, with the real network, and returns the code to exit with once
/// its input closes; otherwise `None`. Kanso's `main` calls this before anything else.
pub fn serve_if_asked() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    let asked = args.next().is_some_and(|flag| flag == WORKER_FLAG) && args.next().is_none();
    asked.then(|| {
        #[cfg(target_os = "macos")]
        end_with_parent();
        serve(BufReader::new(std::io::stdin()), std::io::stdout(), |app_version: &str| {
            Arc::new(UreqTransport::new(&format!("Kanso/{app_version}"))) as Arc<dyn HttpTransport>
        })
    })
}

/// Ends this process with the one that started it, whatever it is doing. A worker hears Kanso quit
/// by its input closing, but a game started in the instant its pipe was made may hold the other end.
#[cfg(target_os = "macos")]
fn end_with_parent() {
    // SAFETY: a question without arguments.
    let parent = unsafe { libc::getppid() };
    let watch = move || {
        // SAFETY: plain calls; both structures live for the whole of them, and zero is a value for
        // every field.
        unsafe {
            let queue = libc::kqueue();
            let mut end: libc::kevent = std::mem::zeroed();
            end.ident = parent as usize;
            end.filter = libc::EVFILT_PROC;
            end.flags = libc::EV_ADD | libc::EV_ONESHOT;
            end.fflags = libc::NOTE_EXIT;
            let is_watched =
                queue >= 0 && libc::kevent(queue, &end, 1, std::ptr::null_mut(), 0, std::ptr::null()) == 0;
            // Gone before it was watched: the first process of the system takes its place
            if parent <= 1 || libc::getppid() != parent {
                libc::_exit(0);
            }
            // Its input still tells
            if !is_watched {
                return;
            }
            let mut told: libc::kevent = std::mem::zeroed();
            while libc::kevent(queue, std::ptr::null(), 0, &mut told, 1, std::ptr::null()) < 0 {
                if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
                    return;
                }
            }
            libc::_exit(0);
        }
    };
    let _ = std::thread::Builder::new().name("kanso-worker-parent".to_string()).spawn(watch);
}

/// Serves the calls read on `input`, one at a time, writing on `output`, until `input` ends or
/// `output` fails, and returns the code to exit with: the caller ends the process with it, a
/// call still running included. `network` is made once, for the app version of the first call.
pub fn serve(
    input: impl BufRead + Send + 'static,
    output: impl Write + Send + 'static,
    network: impl Fn(&str) -> Arc<dyn HttpTransport> + Send + 'static,
) -> i32 {
    let output: Arc<Output> = Arc::new(Mutex::new(Box::new(output)));
    if write_line(&output, &WorkerLine::KansoPluginWorker(PROTOCOL)).is_err() {
        return 1;
    }
    let (end, ended) = mpsc::channel::<()>();
    let (calls_in, calls) = mpsc::channel::<Result<CallLine, String>>();

    let input_end = end.clone();
    let reader = std::thread::Builder::new()
        .name("kanso-worker-input".to_string())
        .spawn(move || {
            for line in input.lines() {
                let Ok(line) = line else { break };
                // Kanso sends nothing but calls: one it cannot read is answered, not waited on
                let call = serde_json::from_str::<CallLine>(&line).map_err(|error| error.to_string());
                if calls_in.send(call).is_err() {
                    break;
                }
            }
            let _ = input_end.send(());
        });

    let calls_output = Arc::clone(&output);
    let runner = std::thread::Builder::new()
        .name("kanso-worker-calls".to_string())
        .spawn(move || {
            let mut transport: Option<Arc<dyn HttpTransport>> = None;
            for call in calls {
                let call = match call {
                    Ok(call) => call,
                    Err(reason) => {
                        let ending = Ending {
                            ok: false,
                            value: String::new(),
                            message: format!("the plugin sandbox could not read the call: {reason}"),
                            storage: None,
                        };
                        if write_line(&calls_output, &WorkerLine::Ended(ending)).is_err() {
                            break;
                        }
                        continue;
                    }
                };
                let received = Instant::now();
                let transport = Arc::clone(transport.get_or_insert_with(|| network(&call.app_version)));
                let on_log: Arc<LogSink> = {
                    let output = Arc::clone(&calls_output);
                    Arc::new(move |line: &str| {
                        let _ = write_line(&output, &WorkerLine::Log(line.to_string()));
                    })
                };
                let outcome = run_hook_until(
                    &HookCall {
                        plugin_id: &call.plugin_id,
                        code: &call.code,
                        hosts: &call.hosts,
                        settings: &call.settings,
                        storage: &call.storage,
                        locale: &call.locale,
                        app_version: &call.app_version,
                        hook: &call.hook,
                        args: &call.args,
                    },
                    transport,
                    &call.limits,
                    received.checked_add(call.left).unwrap_or(received),
                    Some(on_log),
                );
                let ending = match outcome {
                    Ok(output) => Ending {
                        ok: true,
                        value: output.value.to_string(),
                        message: String::new(),
                        storage: output.storage,
                    },
                    Err(error) => Ending {
                        ok: false,
                        value: String::new(),
                        message: error.message,
                        storage: error.storage,
                    },
                };
                if write_line(&calls_output, &WorkerLine::Ended(ending)).is_err() {
                    break;
                }
            }
            let _ = end.send(());
        });

    if reader.is_err() || runner.is_err() {
        return 1;
    }
    let _ = ended.recv();
    0
}

/// How a worker is started: Kanso's own program with [`WORKER_FLAG`] or, in tests, the test
/// program.
#[derive(Debug, Clone)]
pub struct WorkerProgram {
    pub path: PathBuf,
    pub args: Vec<OsString>,
}

impl WorkerProgram {
    /// This very program, which must hand a start with [`WORKER_FLAG`] to [`serve_if_asked`].
    pub fn this_program() -> Result<Self, String> {
        let path = std::env::current_exe().map_err(|error| format!("Kanso's program was not found: {error}"))?;
        Ok(Self {
            path,
            args: vec![WORKER_FLAG.into()],
        })
    }
}

/// What a worker's listener heard.
enum Heard {
    Hello(u32),
    Log(String),
    Ended(Ending),
    /// A line that is none of these, after its first: a worker that writes one is not to be
    /// trusted with the rest of its call.
    Unreadable,
    /// Its output closed: the worker ended.
    Closed,
}

/// Reads a worker's lines until its output closes.
fn listen(output: Box<dyn Read + Send>, heard: Sender<Heard>) {
    let mut greeted = false;
    for line in BufReader::new(output).split(b'\n') {
        let Ok(line) = line else { break };
        let line = String::from_utf8_lossy(&line);
        let text = if greeted {
            &line[..]
        } else {
            match line.find(HELLO_START) {
                Some(start) => &line[start..],
                None => continue,
            }
        };
        let news = match serde_json::from_str::<WorkerLine>(text.trim_end()) {
            Ok(WorkerLine::KansoPluginWorker(protocol)) => {
                greeted = true;
                Heard::Hello(protocol)
            }
            Ok(WorkerLine::Log(line)) => Heard::Log(line),
            Ok(WorkerLine::Ended(ending)) => Heard::Ended(ending),
            // Before its first line, what the test program writes of its own
            Err(_) if !greeted => continue,
            Err(_) => Heard::Unreadable,
        };
        if heard.send(news).is_err() {
            return;
        }
    }
    let _ = heard.send(Heard::Closed);
}

/// A running worker. Ended when dropped.
struct Worker {
    process: Process,
    input: Box<dyn Write + Send>,
    heard: Receiver<Heard>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.process.end();
    }
}

struct Idle {
    worker: Worker,
    since: Instant,
}

struct PoolInner {
    program: Result<WorkerProgram, String>,
    idle: Mutex<HashMap<String, Vec<Idle>>>,
    idle_time: Duration,
    reaper_started: AtomicBool,
    #[cfg(test)]
    started: std::sync::atomic::AtomicUsize,
}

impl PoolInner {
    /// Takes out the workers idle for `idle_time` or more.
    fn take_stale(&self, now: Instant) -> Vec<Worker> {
        let idle_time = self.idle_time;
        let mut stale = Vec::new();
        lock(&self.idle).retain(|_, kept| {
            let (old, fresh): (Vec<Idle>, Vec<Idle>) =
                kept.drain(..).partition(|idle| now.saturating_duration_since(idle.since) >= idle_time);
            stale.extend(old.into_iter().map(|idle| idle.worker));
            *kept = fresh;
            !kept.is_empty()
        });
        stale
    }
}

/// Kanso's end of the workers: runs each call in one, and ends a worker whose call does not
/// end by its deadline.
pub struct WorkerPool {
    inner: Arc<PoolInner>,
}

impl WorkerPool {
    /// Workers started from `program`; with no program, every call fails with the reason.
    pub fn new(program: Result<WorkerProgram, String>) -> Self {
        Self::with_idle_time(program, IDLE_TIME)
    }

    fn with_idle_time(program: Result<WorkerProgram, String>, idle_time: Duration) -> Self {
        Self {
            inner: Arc::new(PoolInner {
                program,
                idle: Mutex::new(HashMap::new()),
                idle_time,
                reaper_started: AtomicBool::new(false),
                #[cfg(test)]
                started: std::sync::atomic::AtomicUsize::new(0),
            }),
        }
    }

    /// Runs one call in a worker of its plugin, `limits.time` from now at most.
    pub fn run(&self, call: &HookCall<'_>, limits: &RunLimits) -> Result<HookOutput, HookError> {
        let deadline = Instant::now() + limits.time;
        let program = self.inner.program.as_ref().map_err(|reason| could_not_start(reason))?;
        let line = |left: Duration| CallLine {
            plugin_id: call.plugin_id.to_string(),
            code: call.code.to_string(),
            hosts: call.hosts.to_vec(),
            settings: call.settings.clone(),
            storage: call.storage.clone(),
            locale: call.locale.to_string(),
            app_version: call.app_version.to_string(),
            hook: call.hook.to_string(),
            args: call.args.clone(),
            limits: limits.clone(),
            left,
        };
        let send = |worker: &mut Worker| {
            let mut text = serde_json::to_string(&line(deadline.saturating_duration_since(Instant::now())))
                .map_err(std::io::Error::other)?;
            text.push('\n');
            worker.input.write_all(text.as_bytes())?;
            worker.input.flush()
        };

        let worker = match self.take_idle(call.plugin_id) {
            Some(mut worker) => match send(&mut worker) {
                Ok(()) => worker,
                // It ended while it waited: a new one takes the call
                Err(_) => {
                    drop(worker);
                    let mut worker = self.start(program, limits, deadline)?;
                    send(&mut worker).map_err(|error| could_not_start(&error.to_string()))?;
                    worker
                }
            },
            None => {
                let mut worker = self.start(program, limits, deadline)?;
                send(&mut worker).map_err(|error| could_not_start(&error.to_string()))?;
                worker
            }
        };
        self.wait(worker, call.plugin_id, limits, deadline)
    }

    /// Hears the worker until the call ends, its deadline passes or its process ends.
    fn wait(
        &self,
        mut worker: Worker,
        plugin_id: &str,
        limits: &RunLimits,
        deadline: Instant,
    ) -> Result<HookOutput, HookError> {
        let mut logs: Vec<String> = Vec::new();
        let mut ended_at: Option<Instant> = None;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let heard = if left.is_zero() {
                Err(RecvTimeoutError::Timeout)
            } else {
                worker.heard.recv_timeout(left.min(WATCH_EVERY))
            };
            match heard {
                Ok(Heard::Log(line)) => {
                    if logs.len() >= MAX_LOG_LINES {
                        logs.remove(0);
                    }
                    logs.push(line);
                }
                Ok(Heard::Hello(_)) => {}
                // Nothing that ends after the deadline is an answer: Kanso's clock decides
                Ok(Heard::Ended(_)) | Err(RecvTimeoutError::Timeout) if Instant::now() >= deadline => {
                    end_later(worker);
                    return Err(hook_error(took_longer(limits), logs));
                }
                Ok(Heard::Ended(ending)) if ending.ok => {
                    let Ok(value) = serde_json::from_str::<Value>(&ending.value) else {
                        end_later(worker);
                        return Err(hook_error(UNREADABLE.to_string(), logs));
                    };
                    self.keep_idle(plugin_id, worker);
                    return Ok(HookOutput {
                        value,
                        storage: ending.storage,
                        logs,
                    });
                }
                Ok(Heard::Ended(ending)) => {
                    self.keep_idle(plugin_id, worker);
                    return Err(HookError {
                        message: ending.message,
                        storage: ending.storage,
                        logs,
                    });
                }
                Err(RecvTimeoutError::Timeout) => match ended_at {
                    None => {
                        if worker.process.has_ended() {
                            ended_at = Some(Instant::now());
                        }
                    }
                    Some(at) if at.elapsed() >= LAST_LINES => {
                        end_later(worker);
                        return Err(hook_error(STOPPED.to_string(), logs));
                    }
                    Some(_) => {}
                },
                Ok(Heard::Unreadable) => {
                    end_later(worker);
                    return Err(hook_error(UNREADABLE.to_string(), logs));
                }
                Ok(Heard::Closed) | Err(RecvTimeoutError::Disconnected) => {
                    end_later(worker);
                    return Err(hook_error(STOPPED.to_string(), logs));
                }
            }
        }
    }

    /// Starts a worker and waits until it says it is one, until `deadline` at most.
    fn start(&self, program: &WorkerProgram, limits: &RunLimits, deadline: Instant) -> Result<Worker, HookError> {
        let started = start_process(program).map_err(|error| could_not_start(&error.to_string()))?;
        #[cfg(test)]
        self.inner.started.fetch_add(1, Ordering::Relaxed);
        let (tell, heard) = mpsc::channel();
        let output = started.output;
        let worker = Worker {
            process: started.process,
            input: started.input,
            heard,
        };
        std::thread::Builder::new()
            .name("kanso-worker-output".to_string())
            .spawn(move || listen(output, tell))
            .map_err(|error| could_not_start(&error.to_string()))?;
        let left = deadline.saturating_duration_since(Instant::now());
        let heard = worker.heard.recv_timeout(left);
        if matches!(heard, Ok(Heard::Hello(PROTOCOL))) {
            return Ok(worker);
        }
        end_later(worker);
        Err(match heard {
            Ok(Heard::Hello(_)) => could_not_start("its program is of another version of Kanso: quit Kanso and open it again"),
            Err(RecvTimeoutError::Timeout) => {
                could_not_start(&format!("its program did not answer within {} s", limits.time.as_secs()))
            }
            Ok(_) | Err(RecvTimeoutError::Disconnected) => could_not_start("its program ended at once"),
        })
    }

    fn take_idle(&self, plugin_id: &str) -> Option<Worker> {
        loop {
            let idle = {
                let mut idle = lock(&self.inner.idle);
                let kept = idle.get_mut(plugin_id)?;
                let taken = kept.pop();
                if kept.is_empty() {
                    idle.remove(plugin_id);
                }
                taken?
            };
            let mut worker = idle.worker;
            // One that ended while it waited is no use
            if !worker.process.has_ended() {
                return Some(worker);
            }
        }
    }

    fn keep_idle(&self, plugin_id: &str, worker: Worker) {
        let extra = {
            let mut idle = lock(&self.inner.idle);
            let kept = idle.entry(plugin_id.to_string()).or_default();
            if kept.len() < MAX_IDLE_PER_PLUGIN {
                kept.push(Idle {
                    worker,
                    since: Instant::now(),
                });
                None
            } else {
                Some(worker)
            }
        };
        if let Some(extra) = extra {
            end_later(extra);
        }
        self.start_reaper();
    }

    /// Ends idle workers once they waited [`PoolInner::idle_time`]; stops with the pool.
    fn start_reaper(&self) {
        if self.inner.reaper_started.swap(true, Ordering::Relaxed) {
            return;
        }
        let pool: Weak<PoolInner> = Arc::downgrade(&self.inner);
        let period = (self.inner.idle_time / 4).max(Duration::from_millis(10));
        let spawned = std::thread::Builder::new()
            .name("kanso-worker-reaper".to_string())
            .spawn(move || loop {
                std::thread::sleep(period);
                let Some(inner) = pool.upgrade() else { return };
                let stale = inner.take_stale(Instant::now());
                drop(inner);
                drop(stale);
            });
        if spawned.is_err() {
            self.inner.reaper_started.store(false, Ordering::Relaxed);
        }
    }
}

/// What a call whose worker wrote something Kanso cannot read ends with.
const UNREADABLE: &str = "the plugin sandbox answered something unreadable";
/// What a call whose worker ended before it answered ends with.
const STOPPED: &str = "the plugin sandbox stopped unexpectedly";

/// Ends `worker` on a thread of its own, so that the call it served is answered without
/// waiting for its end. With no thread to be had, the worker is ended here and now.
fn end_later(worker: Worker) {
    let _ = std::thread::Builder::new()
        .name("kanso-worker-end".to_string())
        .spawn(move || drop(worker));
}

fn could_not_start(reason: &str) -> HookError {
    hook_error(format!("the plugin sandbox could not start: {reason}"), Vec::new())
}

/// A worker's process and Kanso's ends of its pipes.
struct Started {
    process: Process,
    input: Box<dyn Write + Send>,
    output: Box<dyn Read + Send>,
}

#[cfg(not(windows))]
struct Process(std::process::Child);

#[cfg(not(windows))]
impl Process {
    fn end(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }

    fn has_ended(&mut self) -> bool {
        !matches!(self.0.try_wait(), Ok(None))
    }
}

#[cfg(not(windows))]
fn start_process(program: &WorkerProgram) -> std::io::Result<Started> {
    use std::process::{Command, Stdio};
    let mut child = Command::new(&program.path)
        .args(&program.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    match (child.stdin.take(), child.stdout.take()) {
        (Some(input), Some(output)) => Ok(Started {
            process: Process(child),
            input: Box::new(input),
            output: Box::new(output),
        }),
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            Err(std::io::Error::other("the worker's pipes were not made"))
        }
    }
}

/// The handle of a worker's process, Kanso's alone.
#[cfg(windows)]
struct Process(std::os::windows::io::OwnedHandle);

#[cfg(windows)]
impl Process {
    fn raw(&self) -> windows_sys::Win32::Foundation::HANDLE {
        use std::os::windows::io::AsRawHandle;
        self.0.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE
    }

    fn end(&mut self) {
        use windows_sys::Win32::System::Threading::{TerminateProcess, WaitForSingleObject};
        // SAFETY: the handle is open until `self` is dropped. Waiting is bounded: a process
        // that is being ended does not take long, and Kanso does not hang on one that would
        unsafe {
            TerminateProcess(self.raw(), 1);
            WaitForSingleObject(self.raw(), 5_000);
        }
    }

    fn has_ended(&mut self) -> bool {
        use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
        use windows_sys::Win32::System::Threading::WaitForSingleObject;
        // SAFETY: as in `end`
        unsafe { WaitForSingleObject(self.raw(), 0) == WAIT_OBJECT_0 }
    }
}

/// Starts the worker with `CreateProcessW` rather than `std::process::Command`, which cannot
/// yet ask Windows not to show the pointer of a program starting: Kanso's program is one with
/// a window, so Windows would show it for each worker, for up to two seconds. The worker
/// inherits its two pipe ends and nothing else, and Kanso's ends are never inheritable: no
/// other program Kanso starts (a game) can hold one, and keep a worker from hearing Kanso quit.
/// The worker's own ends are inheritable for the moment its process is made; a game started
/// in that moment could take them too, which is why Kanso also looks at the worker's process
/// during a call ([`WATCH_EVERY`]), and not only at its output, to know that it died.
///
/// The worker is made suspended and put in [`workers_job`] before it runs: Windows ends it
/// with Kanso, however Kanso ends (quit, a crash, the Task Manager), whatever it is doing.
#[cfg(windows)]
fn start_process(program: &WorkerProgram) -> std::io::Result<Started> {
    use std::fs::File;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT};
    use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
    use windows_sys::Win32::System::Pipes::CreatePipe;
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, DeleteProcThreadAttributeList, InitializeProcThreadAttributeList, ResumeThread, TerminateProcess,
        UpdateProcThreadAttribute, CREATE_NO_WINDOW, CREATE_SUSPENDED, EXTENDED_STARTUPINFO_PRESENT,
        LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, STARTF_FORCEOFFFEEDBACK,
        STARTF_USESTDHANDLES, STARTUPINFOEXW, STARTUPINFOW,
    };

    let last_error = std::io::Error::last_os_error;
    let raw = |handle: &OwnedHandle| handle.as_raw_handle() as HANDLE;

    // Neither end inheritable when made
    let pipe = || -> std::io::Result<(OwnedHandle, OwnedHandle)> {
        let (mut read, mut write): (HANDLE, HANDLE) = (0, 0);
        // SAFETY: plain out-pointers; the two handles are owned from here on
        if unsafe { CreatePipe(&mut read, &mut write, std::ptr::null(), 0) } == 0 {
            return Err(last_error());
        }
        Ok(unsafe {
            (
                OwnedHandle::from_raw_handle(read as RawHandle),
                OwnedHandle::from_raw_handle(write as RawHandle),
            )
        })
    };
    let let_inherit = |handle: &OwnedHandle| {
        // SAFETY: an open handle of this process
        if unsafe { SetHandleInformation(raw(handle), HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) } == 0 {
            Err(last_error())
        } else {
            Ok(())
        }
    };
    let (worker_reads, kanso_writes) = pipe()?;
    let (kanso_reads, worker_writes) = pipe()?;

    struct AttributeList(LPPROC_THREAD_ATTRIBUTE_LIST);
    impl Drop for AttributeList {
        fn drop(&mut self) {
            // SAFETY: initialized before this guard was made
            unsafe { DeleteProcThreadAttributeList(self.0) }
        }
    }
    let mut size = 0usize;
    // SAFETY: asks for the size only; fails by design
    unsafe { InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut size) };
    let mut buffer = vec![0usize; size.div_ceil(std::mem::size_of::<usize>()).max(1)];
    let list: LPPROC_THREAD_ATTRIBUTE_LIST = buffer.as_mut_ptr().cast();
    // SAFETY: `buffer` holds `size` bytes, aligned, and outlives the list
    if unsafe { InitializeProcThreadAttributeList(list, 1, 0, &mut size) } == 0 {
        return Err(last_error());
    }
    let list = AttributeList(list);
    let inherited: [HANDLE; 2] = [raw(&worker_reads), raw(&worker_writes)];
    // SAFETY: `inherited` outlives the call that starts the process
    let updated = unsafe {
        UpdateProcThreadAttribute(
            list.0,
            0,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            inherited.as_ptr().cast(),
            std::mem::size_of_val(&inherited),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    };
    if updated == 0 {
        return Err(last_error());
    }

    // SAFETY: a plain C struct, all zero is its empty value
    let mut startup: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
    startup.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES | STARTF_FORCEOFFFEEDBACK;
    startup.StartupInfo.hStdInput = inherited[0];
    startup.StartupInfo.hStdOutput = inherited[1];
    // No standard error: what it would write goes nowhere
    startup.StartupInfo.hStdError = 0;
    startup.lpAttributeList = list.0;

    let application: Vec<u16> = program.path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut command_line = Vec::new();
    for (index, part) in std::iter::once(program.path.as_os_str())
        .chain(program.args.iter().map(OsString::as_os_str))
        .enumerate()
    {
        if index > 0 {
            command_line.push(u16::from(b' '));
        }
        quote_argument(&mut command_line, &part.encode_wide().collect::<Vec<u16>>());
    }
    command_line.push(0);

    // SAFETY: a plain C struct, filled in by the call
    let mut information: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // Only the list above lets the worker have them, and only now
    let_inherit(&worker_reads)?;
    let_inherit(&worker_writes)?;
    // SAFETY: every pointer is to memory that outlives the call; the command line is writable;
    // the start-up information is read whole, the attribute list after it included
    let created = unsafe {
        CreateProcessW(
            application.as_ptr(),
            command_line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_NO_WINDOW | CREATE_SUSPENDED,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::addr_of!(startup).cast::<STARTUPINFOW>(),
            &mut information,
        )
    };
    let started = if created == 0 { Err(last_error()) } else { Ok(()) };
    drop(list);
    drop(buffer);
    // The worker's own ends are its alone from here: closed here, Kanso hears its end
    drop(worker_reads);
    drop(worker_writes);
    started?;
    // SAFETY: both handles were just returned, and are owned once
    let (process, thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(information.hProcess as RawHandle),
            OwnedHandle::from_raw_handle(information.hThread as RawHandle),
        )
    };
    // In the job before it runs. Should Windows not make the job, or not put the worker in it,
    // the worker still ends when its input closes
    if let Some(job) = workers_job() {
        // SAFETY: open handles of this process
        unsafe { AssignProcessToJobObject(raw(job), raw(&process)) };
    }
    // SAFETY: the one thread of a process made suspended, resumed once
    if unsafe { ResumeThread(raw(&thread)) } == u32::MAX {
        let error = last_error();
        // SAFETY: an open handle of a process that never ran
        unsafe { TerminateProcess(raw(&process), 1) };
        return Err(error);
    }
    drop(thread);
    Ok(Started {
        process: Process(process),
        input: Box::new(File::from(kanso_writes)),
        output: Box::new(File::from(kanso_reads)),
    })
}

/// The job workers are put in, made once and open as long as Kanso runs: Windows ends the
/// processes of a job when its last handle closes, and this one is Kanso's alone (it is not
/// inheritable), so it closes when Kanso ends. `None` when Windows would not make it.
#[cfg(windows)]
fn workers_job() -> Option<&'static std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle, RawHandle};
    use std::sync::OnceLock;
    use windows_sys::Win32::System::JobObjects::{
        CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    static JOB: OnceLock<Option<OwnedHandle>> = OnceLock::new();
    JOB.get_or_init(|| {
        // SAFETY: no attributes and no name: a job of this process's own, its handle not inheritable
        let made = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if made == 0 {
            return None;
        }
        // SAFETY: just made, owned from here on
        let job = unsafe { OwnedHandle::from_raw_handle(made as RawHandle) };
        // SAFETY: a plain C struct, all zero is its empty value
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the structure its class names, with its own size
        let set = unsafe {
            SetInformationJobObject(
                made,
                JobObjectExtendedLimitInformation,
                std::ptr::addr_of!(limits).cast(),
                std::mem::size_of_val(&limits) as u32,
            )
        };
        (set != 0).then_some(job)
    })
    .as_ref()
}

/// Appends `argument` to a command line as Windows programs read it back (the rules of the C
/// runtime, which Rust's own reading of a command line follows).
#[cfg(any(windows, test))]
fn quote_argument(line: &mut Vec<u16>, argument: &[u16]) {
    let [quote, backslash, space, tab] = (*b"\"\\ \t").map(u16::from);
    if !argument.is_empty() && !argument.iter().any(|&unit| unit == quote || unit == space || unit == tab) {
        line.extend_from_slice(argument);
        return;
    }
    line.push(quote);
    let mut backslashes = 0;
    for &unit in argument {
        if unit == backslash {
            backslashes += 1;
            continue;
        }
        // Backslashes before a quote are doubled, and the quote escaped; others are as they are
        let doubled = if unit == quote { backslashes * 2 + 1 } else { backslashes };
        line.extend(std::iter::repeat_n(backslash, doubled));
        line.push(unit);
        backslashes = 0;
    }
    line.extend(std::iter::repeat_n(backslash, backslashes * 2));
    line.push(quote);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::runtime::tests::{ok_json, FakeTransport};
    use super::*;
    use serde_json::json;

    /// The name of the test that turns this test program into a worker.
    const ENTRY: &str = "plugins::worker::tests::serves_as_a_worker_when_started_as_one";

    /// The test program, started to run `entry` alone.
    fn test_program(entry: &str) -> WorkerProgram {
        WorkerProgram {
            path: std::env::current_exe().expect("the test program"),
            args: ["--exact", entry, "--nocapture", "--test-threads=1", "-q"]
                .map(OsString::from)
                .to_vec(),
        }
    }

    /// Whether this test program was started by [`test_program`] to run `entry`.
    fn started_as(entry: &str) -> bool {
        std::env::args().any(|arg| arg == "--exact") && std::env::args().any(|arg| arg == entry)
    }

    /// The test program started to be a worker, through [`serves_as_a_worker_when_started_as_one`].
    pub(crate) fn test_worker() -> WorkerProgram {
        test_program(ENTRY)
    }

    /// A network of the tests' own, in the worker: a request whose address has `held` is held
    /// for an hour; one with `exit` ends the worker on the spot; one with `garbage` has the
    /// worker write a line that is none of its own; any other is answered.
    fn test_network(_app_version: &str) -> Arc<dyn HttpTransport> {
        FakeTransport::new(|request| {
            if request.url.contains("held") || request.url.contains("Slow") {
                std::thread::sleep(Duration::from_secs(3600));
            }
            if request.url.contains("exit") {
                std::process::exit(3);
            }
            if request.url.contains("garbage") {
                println!("garbage");
            }
            ok_json(json!({ "hours": 12, "url": request.url }))
        })
    }

    /// Not a test: what a worker started by [`test_worker`] runs, and passes at once otherwise.
    /// Run alone by its name with `--exact`, as a worker is, it is one: it waits for calls on
    /// its input until that closes.
    #[test]
    fn serves_as_a_worker_when_started_as_one() {
        if started_as(ENTRY) {
            let code = serve(BufReader::new(std::io::stdin()), std::io::stdout(), test_network);
            std::process::exit(code);
        }
    }

    fn pool() -> WorkerPool {
        WorkerPool::new(Ok(test_worker()))
    }

    struct Call {
        hosts: Vec<String>,
        settings: BTreeMap<String, String>,
        storage: BTreeMap<String, String>,
        args: Value,
    }

    impl Call {
        fn new() -> Self {
            Self {
                hosts: vec!["api.example.org".to_string()],
                settings: BTreeMap::from([("unit".to_string(), "h".to_string())]),
                storage: BTreeMap::new(),
                args: json!({ "title": "Portal 2" }),
            }
        }

        fn run(&self, pool: &WorkerPool, code: &str, limits: &RunLimits) -> Result<HookOutput, HookError> {
            pool.run(
                &HookCall {
                    plugin_id: "demo",
                    code,
                    hosts: &self.hosts,
                    settings: &self.settings,
                    storage: &self.storage,
                    locale: "it",
                    app_version: "0.1.0",
                    hook: "gameDetails",
                    args: &self.args,
                },
                limits,
            )
        }
    }

    fn started(pool: &WorkerPool) -> usize {
        pool.inner.started.load(Ordering::Relaxed)
    }

    fn idle(pool: &WorkerPool) -> usize {
        lock(&pool.inner.idle).values().map(Vec::len).sum()
    }

    const ANSWERS: &str = r#"kanso.plugin({ gameDetails(game) {
        kanso.log("asked about", game.title);
        const info = kanso.http.getJson("https://api.example.org/hours?title=" + encodeURIComponent(game.title));
        kanso.storage.set("calls", (kanso.storage.get("calls") || 0) + 1);
        return { hours: info.hours, unit: kanso.settings.unit, locale: kanso.locale, url: info.url };
    } });"#;

    #[test]
    fn a_call_runs_in_a_worker_which_then_serves_the_next_call_of_its_plugin() {
        let pool = pool();
        let call = Call::new();
        let output = call.run(&pool, ANSWERS, &RunLimits::default()).expect("answers");
        assert_eq!(
            output.value,
            json!({ "hours": 12, "unit": "h", "locale": "it", "url": "https://api.example.org/hours?title=Portal%202" })
        );
        assert_eq!(output.storage, Some(BTreeMap::from([("calls".to_string(), "1".to_string())])));
        assert_eq!(output.logs, ["asked about Portal 2"]);

        let failed = call.run(&pool, "kanso.plugin({ gameDetails() { throw new TypeError('bad thing'); } });", &RunLimits::default());
        let failed = failed.unwrap_err();
        assert_eq!(failed.message, "TypeError: bad thing");
        assert!(failed.logs[0].starts_with("TypeError: bad thing"), "{:?}", failed.logs);
        assert!(call.run(&pool, ANSWERS, &RunLimits::default()).is_ok());
        assert_eq!(started(&pool), 1, "one worker for the three calls");
        assert_eq!(idle(&pool), 1);
    }

    #[test]
    fn a_call_that_does_not_end_is_ended_with_its_worker_at_the_deadline() {
        let pool = pool();
        let call = Call::new();
        let mut limits = RunLimits {
            memory_bytes: 16 * 1024 * 1024,
            ..RunLimits::default()
        };
        // Each gets past the engine's own stop: one long built-in operation, a stop the
        // function given to `new Promise` swallows, a full heap that throws a `null` the loop
        // catches, a request its host holds
        let bodies = [
            "[].reverse.call({ length: 2 ** 53 - 1 });",
            "for (;;) new Promise(() => { for (;;) {} });",
            "const hog = []; for (;;) { try { hog.push(new Array(1e5).fill(hog.length)); } catch (e) {} }",
            r#"kanso.http.get("https://api.example.org/held");"#,
        ];
        for body in bodies {
            // A worker started beforehand, with all the time it needs: what is measured below
            // is the call alone
            limits.time = Duration::from_secs(30);
            call.run(&pool, ANSWERS, &limits).expect("answers");

            limits.time = Duration::from_secs(2);
            let code = format!(r#"kanso.plugin({{ gameDetails() {{ kanso.log("before"); kanso.storage.set("late", 1); {body} }} }});"#);
            let begun = Instant::now();
            let error = call.run(&pool, &code, &limits).unwrap_err();
            let waited = begun.elapsed();
            assert_eq!(error.message, "the plugin took longer than 2 s", "{body}");
            assert_eq!(error.logs, ["before"], "what it logged is kept: {body}");
            assert_eq!(error.storage, None, "what it stored is not: {body}");
            assert!(waited >= Duration::from_secs(2), "not before the deadline: {waited:?}, {body}");
            assert!(waited < Duration::from_secs(6), "at the deadline: {waited:?}, {body}");
            assert_eq!(idle(&pool), 0, "its worker was ended: {body}");
        }
        // And the plugin is free at once
        limits.time = Duration::from_secs(30);
        assert!(call.run(&pool, ANSWERS, &limits).is_ok());
    }

    #[test]
    fn a_worker_that_dies_during_a_call_is_an_error_not_a_wait() {
        let pool = pool();
        let call = Call::new();
        let code = r#"kanso.plugin({ gameDetails() { kanso.log("asking"); kanso.http.get("https://api.example.org/exit"); return 1; } });"#;
        let begun = Instant::now();
        let error = call.run(&pool, code, &RunLimits::default()).unwrap_err();
        assert!(begun.elapsed() < Duration::from_secs(20), "{:?}", begun.elapsed());
        assert_eq!(error.message, "the plugin sandbox stopped unexpectedly");
        assert_eq!(error.logs, ["asking"]);
        assert_eq!(idle(&pool), 0);
        assert!(call.run(&pool, ANSWERS, &RunLimits::default()).is_ok(), "the next call has a new worker");
        assert_eq!(started(&pool), 2);
    }

    #[test]
    fn a_worker_that_writes_what_kanso_cannot_read_is_an_error_not_a_wait() {
        let pool = pool();
        let call = Call::new();
        let code = r#"kanso.plugin({ gameDetails() { kanso.log("asking"); kanso.http.get("https://api.example.org/garbage"); for (;;) {} } });"#;
        let begun = Instant::now();
        let error = call.run(&pool, code, &RunLimits::default()).unwrap_err();
        assert!(begun.elapsed() < Duration::from_secs(20), "{:?}", begun.elapsed());
        assert_eq!(error.message, "the plugin sandbox answered something unreadable");
        assert_eq!(error.logs, ["asking"]);
        assert_eq!(idle(&pool), 0, "its worker was ended");
    }

    #[test]
    fn lines_before_a_worker_says_it_is_one_are_skipped_but_none_after() {
        let (tell, heard) = mpsc::channel();
        let output = "running 1 test\n{\"log\":\"not yet\"}\n{\"kansoPluginWorker\":1}\n{\"log\":\"a\"}\nnot a line of ours\n";
        listen(Box::new(std::io::Cursor::new(output.as_bytes().to_vec())), tell);
        let heard: Vec<Heard> = heard.into_iter().collect();
        assert!(
            matches!(
                &heard[..],
                [Heard::Hello(1), Heard::Log(line), Heard::Unreadable, Heard::Closed] if line == "a"
            ),
            "{} heard",
            heard.len()
        );
    }

    #[test]
    fn a_call_the_worker_cannot_read_is_answered_not_waited_on() {
        let pool = pool();
        let mut worker = pool
            .start(&test_worker(), &RunLimits::default(), Instant::now() + Duration::from_secs(30))
            .unwrap();
        worker.input.write_all(b"{\"pluginId\":\"demo\"}\n").unwrap();
        worker.input.flush().unwrap();
        let ending = match worker.heard.recv_timeout(Duration::from_secs(20)) {
            Ok(Heard::Ended(ending)) => ending,
            _ => panic!("no answer"),
        };
        assert!(!ending.ok);
        assert!(
            ending.message.starts_with("the plugin sandbox could not read the call: "),
            "{}",
            ending.message
        );
        assert_eq!(ending.storage, None);
    }

    #[test]
    fn an_answer_as_deep_as_the_sandbox_reads_reaches_kanso_as_it_is() {
        // The deepest the sandbox reads: one level more fails in it
        let deep = |levels: usize| {
            format!("kanso.plugin({{ gameDetails() {{ let v = 1; for (let i = 0; i < {levels}; i++) v = [v]; return v; }} }});")
        };
        let call = Call::new();
        let in_process = |code: &str| {
            super::super::runtime::run_hook(
                &HookCall {
                    plugin_id: "demo",
                    code,
                    hosts: &call.hosts,
                    settings: &call.settings,
                    storage: &call.storage,
                    locale: "it",
                    app_version: "0.1.0",
                    hook: "gameDetails",
                    args: &call.args,
                },
                test_network("0.1.0"),
                &RunLimits::default(),
            )
        };
        assert!(in_process(&deep(127)).is_err(), "one level more is too deep for the sandbox");
        let expected = in_process(&deep(126)).expect("read by the sandbox").value;

        let pool = pool();
        let begun = Instant::now();
        let output = call.run(&pool, &deep(126), &RunLimits::default()).expect("read by Kanso too");
        assert!(begun.elapsed() < Duration::from_secs(20), "{:?}", begun.elapsed());
        assert_eq!(output.value, expected);
        assert_eq!(idle(&pool), 1);
    }

    #[test]
    fn a_worker_that_died_is_told_by_its_process_even_when_its_output_stays_open() {
        let pool = pool();
        // A process that ends at once, and an output that says nothing of it: as when a game
        // started at the same moment holds the worker's end of its output
        let started = start_process(&test_program("no::such::test")).unwrap();
        let (tell, heard) = mpsc::channel();
        tell.send(Heard::Log("last words".to_string())).unwrap();
        let worker = Worker {
            process: started.process,
            input: started.input,
            heard,
        };
        let begun = Instant::now();
        let error = pool
            .wait(worker, "demo", &RunLimits::default(), Instant::now() + Duration::from_secs(20))
            .unwrap_err();
        assert!(begun.elapsed() < Duration::from_secs(10), "{:?}", begun.elapsed());
        assert_eq!(error.message, "the plugin sandbox stopped unexpectedly");
        assert_eq!(error.logs, ["last words"], "what it wrote before is kept");
        drop((tell, started.output));
    }

    #[test]
    fn a_program_that_is_no_worker_is_an_error_not_a_wait() {
        let call = Call::new();
        // The test program, running no test: it ends at once without a word
        let silent = WorkerPool::new(Ok(WorkerProgram {
            path: std::env::current_exe().unwrap(),
            args: ["--exact", "no::such::test", "-q"].map(OsString::from).to_vec(),
        }));
        let error = call.run(&silent, ANSWERS, &RunLimits::default()).unwrap_err();
        assert_eq!(error.message, "the plugin sandbox could not start: its program ended at once");

        let missing = WorkerPool::new(Ok(WorkerProgram {
            path: std::env::temp_dir().join("no-such-kanso-program"),
            args: Vec::new(),
        }));
        let error = call.run(&missing, ANSWERS, &RunLimits::default()).unwrap_err();
        assert!(error.message.starts_with("the plugin sandbox could not start: "), "{}", error.message);

        let none = WorkerPool::new(Err("Kanso's program was not found".to_string()));
        let error = call.run(&none, ANSWERS, &RunLimits::default()).unwrap_err();
        assert_eq!(error.message, "the plugin sandbox could not start: Kanso's program was not found");
    }

    #[test]
    fn calls_of_one_plugin_at_the_same_time_get_a_worker_each_and_one_is_kept() {
        let pool = pool();
        let call = Call::new();
        let busy = r#"kanso.plugin({ gameDetails() { const end = Date.now() + 3000; while (Date.now() < end) {} return 1; } });"#;
        std::thread::scope(|scope| {
            let first = scope.spawn(|| call.run(&pool, busy, &RunLimits::default()));
            // The second while the first is surely still running
            let begun = Instant::now();
            while started(&pool) == 0 {
                assert!(begun.elapsed() < Duration::from_secs(20), "the first never started");
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(call.run(&pool, ANSWERS, &RunLimits::default()).is_ok());
            assert!(first.join().unwrap().is_ok());
        });
        assert_eq!(started(&pool), 2);
        assert_eq!(idle(&pool), MAX_IDLE_PER_PLUGIN);
    }

    #[test]
    fn idle_workers_are_ended_after_a_while() {
        let pool = WorkerPool::with_idle_time(Ok(test_worker()), Duration::from_secs(1));
        let call = Call::new();
        assert!(call.run(&pool, ANSWERS, &RunLimits::default()).is_ok());
        assert_eq!(idle(&pool), 1);
        let begun = Instant::now();
        while idle(&pool) > 0 {
            assert!(begun.elapsed() < Duration::from_secs(10), "never ended");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(call.run(&pool, ANSWERS, &RunLimits::default()).is_ok());
        assert_eq!(started(&pool), 2);
    }

    #[test]
    fn a_worker_stops_when_its_input_closes_even_during_a_call() {
        let pool = pool();
        let program = test_worker();
        let mut worker = pool.start(&program, &RunLimits::default(), Instant::now() + Duration::from_secs(30)).unwrap();
        let line = CallLine {
            plugin_id: "demo".to_string(),
            code: r#"kanso.plugin({ gameDetails() { kanso.log("looping"); for (;;) new Promise(() => { for (;;) {} }); } });"#
                .to_string(),
            hosts: Vec::new(),
            settings: BTreeMap::new(),
            storage: BTreeMap::new(),
            locale: "it".to_string(),
            app_version: "0.1.0".to_string(),
            hook: "gameDetails".to_string(),
            args: json!({}),
            limits: RunLimits::default(),
            left: Duration::from_secs(600),
        };
        let mut text = serde_json::to_string(&line).unwrap();
        text.push('\n');
        worker.input.write_all(text.as_bytes()).unwrap();
        worker.input.flush().unwrap();
        assert!(matches!(worker.heard.recv_timeout(Duration::from_secs(20)), Ok(Heard::Log(line)) if line == "looping"));

        // As when Kanso is quit: its end of the worker's input closes
        drop(std::mem::replace(&mut worker.input, Box::new(std::io::sink())));
        let begun = Instant::now();
        while !worker.process.has_ended() {
            assert!(begun.elapsed() < Duration::from_secs(10), "the worker went on");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Not a test: a worker that says it is one and then reads nothing, in the Kanso of
    /// [`a_worker_ends_with_kanso_even_when_it_reads_nothing`].
    #[cfg(any(windows, target_os = "macos"))]
    const DEAF: &str = "plugins::worker::tests::says_it_is_a_worker_and_reads_nothing_when_started_as_one";

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn says_it_is_a_worker_and_reads_nothing_when_started_as_one() {
        if started_as(DEAF) {
            #[cfg(target_os = "macos")]
            end_with_parent();
            println!(r#"{{"kansoPluginWorker":{PROTOCOL}}}"#);
            std::thread::sleep(Duration::from_secs(600));
            std::process::exit(0);
        }
    }

    /// Not a test: the Kanso of [`a_worker_ends_with_kanso_even_when_it_reads_nothing`], which
    /// starts a worker, says which, and waits.
    #[cfg(any(windows, target_os = "macos"))]
    const KANSO: &str = "plugins::worker::tests::starts_a_worker_and_waits_when_started_as_one";

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn starts_a_worker_and_waits_when_started_as_one() {
        if started_as(KANSO) {
            let program = test_program(DEAF);
            let pool = WorkerPool::new(Ok(program.clone()));
            let worker = pool
                .start(&program, &RunLimits::default(), Instant::now() + Duration::from_secs(30))
                .expect("a worker");
            // SAFETY: an open handle of this process
            #[cfg(windows)]
            let id = unsafe { windows_sys::Win32::System::Threading::GetProcessId(worker.process.raw()) };
            #[cfg(not(windows))]
            let id = worker.process.0.id();
            println!("worker:{id}");
            std::thread::sleep(Duration::from_secs(600));
            std::process::exit(0);
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_worker_ends_with_kanso_even_when_it_reads_nothing() {
        use std::process::{Command, Stdio};
        use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
        use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
        let program = test_program(KANSO);
        let mut kanso = Command::new(&program.path)
            .args(&program.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let said = BufReader::new(kanso.stdout.take().unwrap());
        let id: u32 = said
            .lines()
            .map_while(Result::ok)
            .find_map(|line| line.strip_prefix("worker:").and_then(|id| id.trim().parse().ok()))
            .expect("the worker's id");
        // SAFETY: a plain call; the handle is closed below
        let worker = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, id) };
        assert_ne!(worker, 0, "the worker runs");
        // Ended as the Task Manager ends a program. The worker reads nothing, so it does not
        // hear its input close: only the job can end it
        kanso.kill().unwrap();
        kanso.wait().unwrap();
        // SAFETY: the handle opened above, closed once
        let ended = unsafe {
            let ended = WaitForSingleObject(worker, 10_000);
            CloseHandle(worker);
            ended
        };
        assert_eq!(ended, WAIT_OBJECT_0, "the worker went on after its Kanso ended");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_worker_ends_with_kanso_even_when_it_reads_nothing() {
        use crate::playtime::program_of;
        use std::process::{Command, Stdio};
        let program = test_program(KANSO);
        let mut kanso = Command::new(&program.path)
            .args(&program.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let said = BufReader::new(kanso.stdout.take().unwrap());
        let id: u32 = said
            .lines()
            .map_while(Result::ok)
            .find_map(|line| line.strip_prefix("worker:").and_then(|id| id.trim().parse().ok()))
            .expect("the worker's id");
        assert!(program_of(id).is_some(), "the worker runs");
        // Ended as by the Activity Monitor. The worker reads nothing, so it does not hear its input
        // close: only the watch on its Kanso can end it
        kanso.kill().unwrap();
        kanso.wait().unwrap();
        let begun = Instant::now();
        while program_of(id).is_some() {
            assert!(begun.elapsed() < Duration::from_secs(10), "the worker went on after its Kanso ended");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn arguments_are_quoted_as_windows_programs_read_them() {
        let quoted = |argument: &str| {
            let mut line = Vec::new();
            quote_argument(&mut line, &argument.encode_utf16().collect::<Vec<u16>>());
            String::from_utf16(&line).unwrap()
        };
        assert_eq!(quoted("--kanso-plugin-worker"), "--kanso-plugin-worker");
        assert_eq!(quoted(r"C:\Program Files\Kanso\kanso.exe"), r#""C:\Program Files\Kanso\kanso.exe""#);
        assert_eq!(quoted(""), r#""""#);
        assert_eq!(quoted(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quoted(r"ends with\ "), r#""ends with\ ""#);
        assert_eq!(quoted(r"dir\ x\\"), r#""dir\ x\\\\""#);
        assert_eq!(quoted(r#"a\"b c"#), r#""a\\\"b c""#);
    }
}
