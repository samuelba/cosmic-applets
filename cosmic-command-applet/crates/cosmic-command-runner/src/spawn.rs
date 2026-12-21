//! A command run in the background through the shell, with its output kept.
//!
//! The command runs in a process group of its own, so that stopping it stops what it started
//! too: first politely, then for good.

use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cosmic_applet_terminal::Programs;
use cosmic_command_core::menu::expand_home;
use cosmic_command_core::run::{TAIL, tail};
use cosmic_command_core::{Outcome, Run};
use rustix::process::{Pid, Signal, kill_process_group};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::oneshot;

/// How long a stopped command has to end before it is killed.
const GRACE: Duration = Duration::from_secs(2);
/// How long the output is still read once the command ended, for what it left running.
const DRAIN: Duration = Duration::from_secs(1);

/// What to run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Job {
    pub item_id: String,
    pub label: String,
    pub run: String,
    /// The folder it runs in; `~` is the home folder.
    pub cwd: Option<String>,
    /// The shell it runs with, as the setting has it; None for the runner's.
    pub shell: Option<String>,
    pub env: Vec<(String, String)>,
    pub timeout: Option<Duration>,
}

impl Job {
    pub fn new(item_id: &str, label: &str, run: &str) -> Self {
        Self {
            item_id: item_id.to_owned(),
            label: label.to_owned(),
            run: run.to_owned(),
            ..Self::default()
        }
    }
}

/// Stops a run when sent, or never when dropped.
pub type Cancel = oneshot::Receiver<()>;

/// How commands are run: by which shell, and where programs are looked for.
#[derive(Debug, Clone)]
pub struct Runner {
    /// The shell and the arguments before the command, `/bin/sh -c`.
    pub shell: Vec<String>,
    pub programs: Programs,
}

impl Default for Runner {
    fn default() -> Self {
        Self {
            shell: default_shell(),
            programs: Programs::current(),
        }
    }
}

pub fn default_shell() -> Vec<String> {
    vec!["/bin/sh".to_owned(), "-c".to_owned()]
}

/// The shell the setting names, as a program and its arguments, else `/bin/sh -c`.
pub fn shell(setting: &str) -> Vec<String> {
    let shell: Vec<String> = setting.split_whitespace().map(str::to_owned).collect();
    if shell.is_empty() {
        default_shell()
    } else {
        shell
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

/// Reads `stream` to its end, keeping at most twice the tail that is shown.
/// Leaves out what an interactive bash (`bash -ic`, to have `~/.bashrc`'s functions and
/// aliases) says first of every run when it has no terminal, which is not the command's.
fn without_job_control_notes(stderr: &[u8]) -> &[u8] {
    let mut rest = stderr;
    while let Some(end) = rest.iter().position(|&byte| byte == b'\n') {
        let line = &rest[..end];
        if line.starts_with(b"bash: cannot set terminal process group (")
            || line == b"bash: no job control in this shell"
        {
            rest = &rest[end + 1..];
        } else {
            break;
        }
    }
    rest
}

async fn read_tail(stream: Option<impl AsyncRead + Unpin>) -> Vec<u8> {
    let Some(mut stream) = stream else {
        return Vec::new();
    };
    let mut kept = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        match stream.read(&mut buffer).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                kept.extend_from_slice(&buffer[..n]);
                if kept.len() > 2 * TAIL {
                    kept.drain(..kept.len() - TAIL);
                }
            }
        }
    }
    kept
}

/// Sends `signal` to the group the command leads.
fn signal_group(pid: Option<u32>, signal: Signal) {
    let Some(pid) = pid
        .and_then(|pid| i32::try_from(pid).ok())
        .and_then(Pid::from_raw)
    else {
        return;
    };
    if let Err(error) = kill_process_group(pid, signal) {
        tracing::debug!(%error, "cannot signal the command's group");
    }
}

enum Ended {
    Status(std::io::Result<std::process::ExitStatus>),
    TimedOut,
    Cancelled,
}

impl Runner {
    pub fn new(shell_setting: &str, programs: Programs) -> Self {
        Self {
            shell: shell(shell_setting),
            programs,
        }
    }

    /// The shell `chosen` names, else the runner's.
    pub fn shell_for(&self, chosen: Option<&str>) -> Vec<String> {
        match chosen.map(str::trim) {
            Some(chosen) if !chosen.is_empty() => shell(chosen),
            _ => self.shell.clone(),
        }
    }

    fn command(&self, job: &Job) -> Result<tokio::process::Command, String> {
        let shell = self.shell_for(job.shell.as_deref());
        let (program, args) = shell
            .split_first()
            .ok_or_else(|| "There is no shell to run it with.".to_owned())?;
        if self.programs.find(program).is_none() {
            return Err(format!("{program} does not start: it is not there."));
        }
        // In a session of its own, away from the terminal the desktop's session may have: an
        // interactive shell (bash -ic) there would stop until it is in the foreground, which it
        // never is. The shell leads the session, so its process ID names its group too.
        let mut command = if let Some(setsid) = self.programs.find("setsid") {
            let mut command = tokio::process::Command::new(setsid);
            command.arg(program);
            command
        } else {
            let mut command = tokio::process::Command::new(program);
            command.process_group(0);
            command
        };
        command
            .args(args)
            .arg(&job.run)
            .envs(job.env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(path) = self.programs.path() {
            command.env("PATH", path);
        }
        if let Some(cwd) = &job.cwd {
            let cwd: PathBuf = expand_home(cwd);
            if !cwd.is_dir() {
                return Err(format!("There is no folder {}.", cwd.display()));
            }
            command.current_dir(cwd);
        }
        Ok(command)
    }

    /// Runs `job` to its end, or until its timeout or `cancel`.
    pub async fn run(&self, job: Job, cancel: Option<Cancel>) -> Run {
        let started_ms = now_ms();
        let started = Instant::now();
        let finish = |outcome, stdout: &[u8], stderr: &[u8]| Run {
            item_id: job.item_id.clone(),
            label: job.label.clone(),
            started_ms,
            duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            outcome,
            stdout: tail(stdout),
            stderr: tail(without_job_control_notes(stderr)),
        };
        let mut command = match self.command(&job) {
            Ok(command) => command,
            Err(reason) => return finish(Outcome::NotStarted(reason), &[], &[]),
        };
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                let shell = self.shell_for(job.shell.as_deref());
                let shell = shell.first().map_or("The shell", String::as_str);
                return finish(
                    Outcome::NotStarted(format!("{shell} does not start: {error}")),
                    &[],
                    &[],
                );
            }
        };
        let pid = child.id();
        let stdout = tokio::spawn(read_tail(child.stdout.take()));
        let stderr = tokio::spawn(read_tail(child.stderr.take()));
        let timeout = async {
            match job.timeout {
                Some(timeout) => tokio::time::sleep(timeout).await,
                None => std::future::pending().await,
            }
        };
        let cancelled = async {
            // A dropped sender cancels nothing.
            let sent = match cancel {
                Some(cancel) => cancel.await.is_ok(),
                None => false,
            };
            if !sent {
                std::future::pending::<()>().await;
            }
        };
        let ended = tokio::select! {
            status = child.wait() => Ended::Status(status),
            () = timeout => Ended::TimedOut,
            () = cancelled => Ended::Cancelled,
        };
        if matches!(ended, Ended::TimedOut | Ended::Cancelled) {
            signal_group(pid, Signal::TERM);
            if tokio::time::timeout(GRACE, child.wait()).await.is_err() {
                signal_group(pid, Signal::KILL);
                let _ = child.wait().await;
            }
        }
        // What the command left running may hold its output open; it is not waited for long.
        let stdout = tokio::time::timeout(DRAIN, stdout).await;
        let stderr = tokio::time::timeout(DRAIN, stderr).await;
        let stdout = stdout.ok().and_then(Result::ok).unwrap_or_default();
        let stderr = stderr.ok().and_then(Result::ok).unwrap_or_default();
        let outcome = match ended {
            Ended::Status(Ok(status)) => match (status.code(), status.signal()) {
                (Some(code), _) => Outcome::Exited(code),
                (None, Some(signal)) => Outcome::Signal(signal),
                (None, None) => Outcome::Exited(-1),
            },
            Ended::Status(Err(error)) => {
                Outcome::NotStarted(format!("Cannot wait for the command: {error}"))
            }
            Ended::TimedOut => Outcome::TimedOut,
            Ended::Cancelled => Outcome::Cancelled,
        };
        finish(outcome, &stdout, &stderr)
    }

    /// Whether `command` exits with 0 within `timeout`, for a toggle's state.
    pub async fn check(&self, item_id: &str, command: &str, timeout: Duration) -> bool {
        let job = Job {
            timeout: Some(timeout),
            ..Job::new(item_id, "", command)
        };
        self.run(job, None).await.outcome == Outcome::Exited(0)
    }

    /// The first line `command` writes within `timeout`, for a live label.
    pub async fn line(&self, item_id: &str, command: &str, timeout: Duration) -> Option<String> {
        let job = Job {
            timeout: Some(timeout),
            ..Job::new(item_id, "", command)
        };
        let run = self.run(job, None).await;
        run.first_line().map(str::to_owned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runner() -> Runner {
        Runner::new("", Programs::current())
    }

    async fn run(script: &str) -> Run {
        runner().run(Job::new("id", "Label", script), None).await
    }

    #[tokio::test]
    async fn exit_codes_and_output_are_kept() {
        let ok = run("echo out; echo err >&2").await;
        assert_eq!(ok.outcome, Outcome::Exited(0));
        assert_eq!(ok.stdout, "out\n");
        assert_eq!(ok.stderr, "err\n");
        assert_eq!((ok.item_id.as_str(), ok.label.as_str()), ("id", "Label"));
        assert!(ok.started_ms > 0);
        assert_eq!(run("exit 3").await.outcome, Outcome::Exited(3));
        assert_eq!(run("kill -9 $$").await.outcome, Outcome::Signal(9));
    }

    #[tokio::test]
    async fn long_output_keeps_its_end() {
        let run = run("i=0; while [ $i -lt 20000 ]; do echo line $i; i=$((i+1)); done").await;
        assert!(run.stdout.ends_with("line 19999\n"));
        assert!(run.stdout.len() <= TAIL + 4);
    }

    #[tokio::test]
    async fn a_timeout_stops_the_whole_group() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("survived");
        let script = format!("(sleep 3; touch {}) & sleep 30", marker.display());
        let job = Job {
            timeout: Some(Duration::from_millis(300)),
            ..Job::new("id", "Label", &script)
        };
        let started = Instant::now();
        let run = runner().run(job, None).await;
        assert_eq!(run.outcome, Outcome::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(3));
        tokio::time::sleep(Duration::from_millis(3500)).await;
        assert!(!marker.exists(), "the background child was not stopped");
    }

    #[tokio::test]
    async fn a_command_that_ignores_term_is_killed() {
        let job = Job {
            timeout: Some(Duration::from_millis(200)),
            ..Job::new("id", "Label", "trap '' TERM; echo ready; sleep 30")
        };
        let run = runner().run(job, None).await;
        assert_eq!(run.outcome, Outcome::TimedOut);
        assert_eq!(run.stdout, "ready\n");
        assert!(run.duration() < Duration::from_secs(5));
    }

    #[tokio::test]
    async fn cancelling_stops_it_and_dropping_does_not() {
        let (send, cancel) = oneshot::channel();
        let task = tokio::spawn(async move {
            runner()
                .run(Job::new("id", "Label", "sleep 30"), Some(cancel))
                .await
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        send.send(()).unwrap();
        assert_eq!(task.await.unwrap().outcome, Outcome::Cancelled);
        let (send, cancel) = oneshot::channel::<()>();
        drop(send);
        let run = runner()
            .run(Job::new("id", "Label", "sleep 0.2; exit 4"), Some(cancel))
            .await;
        assert_eq!(run.outcome, Outcome::Exited(4));
    }

    #[tokio::test]
    async fn it_runs_in_its_folder_with_its_environment() {
        let dir = tempfile::tempdir().unwrap();
        let job = Job {
            cwd: Some(dir.path().display().to_string()),
            env: vec![("GREETING".into(), "hello".into())],
            ..Job::new("id", "Label", "pwd; echo $GREETING")
        };
        let run = runner().run(job, None).await;
        let real = dir.path().canonicalize().unwrap();
        assert_eq!(run.stdout, format!("{}\nhello\n", real.display()));
        let job = Job {
            cwd: Some("/nonexistent/folder".into()),
            ..Job::new("id", "Label", "true")
        };
        let run = runner().run(job, None).await;
        assert_eq!(
            run.outcome,
            Outcome::NotStarted("There is no folder /nonexistent/folder.".into())
        );
    }

    #[tokio::test]
    async fn the_shell_can_be_chosen_and_must_start() {
        assert_eq!(shell("  "), ["/bin/sh", "-c"]);
        assert_eq!(shell("bash -lc"), ["bash", "-lc"]);
        let missing = Runner::new("/nonexistent/shell -c", Programs::current());
        let run = missing.run(Job::new("id", "L", "true"), None).await;
        assert!(
            matches!(run.outcome, Outcome::NotStarted(reason) if reason.starts_with("/nonexistent/shell does not start"))
        );
        let none = Runner {
            shell: Vec::new(),
            programs: Programs::current(),
        };
        let run = none.run(Job::new("id", "L", "true"), None).await;
        assert!(matches!(run.outcome, Outcome::NotStarted(_)));
    }

    #[test]
    fn what_bash_says_without_a_terminal_is_left_out() {
        let said =
            b"bash: cannot set terminal process group (-1): Inappropriate ioctl for device\n\
bash: no job control in this shell\n\
/bin/sh: 1: nope: not found\n\
bash: no job control in this shell\n";
        assert_eq!(
            without_job_control_notes(said),
            b"/bin/sh: 1: nope: not found\nbash: no job control in this shell\n"
        );
        assert_eq!(without_job_control_notes(b"plain"), b"plain");
        assert_eq!(without_job_control_notes(b""), b"");
    }

    /// `bash -ic` has the functions of `~/.bashrc`; a made-up home stands for it.
    #[tokio::test]
    async fn an_interactive_bash_has_the_functions_of_bashrc() {
        if Programs::current().find("bash").is_none() {
            return;
        }
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join(".bashrc"), "hello() { echo \"hi $1\"; }\n").unwrap();
        let runner = Runner::new("bash -ic", Programs::current());
        let mut job = Job::new("id", "L", "hello there");
        job.env
            .push(("HOME".into(), home.path().display().to_string()));
        let run = runner.run(job, None).await;
        assert_eq!(run.outcome, Outcome::Exited(0), "{}", run.stderr);
        // The system's bashrc may say something first, such as Ubuntu's word on sudo.
        assert!(run.stdout.ends_with("hi there\n"), "{}", run.stdout);
        assert!(!run.stderr.contains("job control"), "{}", run.stderr);
    }

    /// A shell that leads a session of its own has no terminal to wait for, so `bash -ic`
    /// does not stop when the applet was started from one.
    #[tokio::test]
    async fn a_command_leads_a_session_without_a_terminal() {
        if Programs::current().find("setsid").is_none() {
            return;
        }
        let runner = Runner::default();
        let run = runner
            .run(
                Job::new("id", "L", "set -- $(cat /proc/$$/stat); echo \"$1 $6 $7\""),
                None,
            )
            .await;
        let fields: Vec<&str> = run.stdout.split_whitespace().collect();
        let [pid, session, terminal] = fields[..] else {
            panic!("{}", run.stdout);
        };
        assert_eq!(pid, session, "the session is the shell's");
        assert_eq!(terminal, "0", "no terminal");
    }

    #[tokio::test]
    async fn an_item_can_choose_its_shell() {
        let runner = Runner::new("/nonexistent/shell -c", Programs::current());
        assert_eq!(runner.shell_for(Some(" ")), ["/nonexistent/shell", "-c"]);
        let job = Job {
            shell: Some("sh -c".into()),
            ..Job::new("id", "L", "echo $0")
        };
        let run = runner.run(job, None).await;
        assert_eq!(run.outcome, Outcome::Exited(0), "{:?}", run.outcome);
        assert_eq!(run.stdout, "sh\n");
    }

    #[tokio::test]
    async fn checks_and_lines() {
        let runner = Runner::default();
        let second = Duration::from_secs(1);
        assert!(runner.check("t", "true", second).await);
        assert!(!runner.check("t", "false", second).await);
        assert!(
            !runner
                .check("t", "sleep 5", Duration::from_millis(100))
                .await
        );
        assert_eq!(
            runner
                .line("l", "printf '\\n  up \\nmore'", second)
                .await
                .as_deref(),
            Some("up")
        );
        assert_eq!(runner.line("l", "true", second).await, None);
    }
}
