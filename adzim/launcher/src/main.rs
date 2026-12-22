//! AudioAI's launcher on Windows: what `adzim/app-launcher.zsh` does on the Mac.
//!
//! Installed as `<App>\AudioAI.exe` beside the engine (`soundcraft.exe`) and `adzim\` (the brain `kraf_otak.py` and
//! `agent_jobs.py`, its guide `SUARAKRAF.md`, `build.json`, `soundcraft-cli.exe`). uv.exe and codex.exe are in `tools\`
//! here, or in the folder the suite's apps share, `..\tools\`. It:
//! 1. keeps SoundCraft's settings in `%APPDATA%\AudioAI` (SOUNDCRAFT_CONFIG_DIR, so an installed SoundCraft keeps its
//!    own) and the Agent's chat in its `adzim\`, and starts the chat empty;
//! 2. opens the engine's control channel (localhost only) on port 7995, or a free one when another program has it, which
//!    the Agent's MCP server uses;
//! 3. puts the tools first on PATH, starts the app and waits. The Agent panel starts the brain itself (through uv.exe)
//!    and writes its pid to `adzim\brain.pid`; when the app quits, that brain is ended too.
//!
//! Opened again while AudioAI runs, it hands its files to the open window and brings that window to the front.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const APP: &str = "AudioAI";
const PORT: u16 = 7995;

/// CREATE_NO_WINDOW: console programs (taskkill, tasklist, powershell) run without a window.
#[cfg(windows)]
fn no_window(c: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x0800_0000)
}
#[cfg(not(windows))]
fn no_window(c: &mut Command) -> &mut Command {
    c
}

/// A message box without any extra crate: PowerShell's.
fn alert(text: &str) {
    let ps = format!(
        "Add-Type -AssemblyName PresentationFramework; [System.Windows.MessageBox]::Show('{}', '{APP}') | Out-Null",
        text.replace('\'', "''")
    );
    let _ = no_window(Command::new("powershell.exe").args(["-NoProfile", "-Command", &ps])).status();
}

fn log_file(p: &Path) -> Stdio {
    std::fs::OpenOptions::new().create(true).append(true).open(p).map_or_else(|_| Stdio::null(), Stdio::from)
}

/// Held while AudioAI runs: a file no other process can open meanwhile. Windows lets go of it when this process ends,
/// however it ends. `None` when another launcher has it.
fn running_lock(path: &Path) -> Option<File> {
    let mut o = std::fs::OpenOptions::new();
    o.create(true).truncate(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.share_mode(0);
    }
    o.open(path).ok()
}

/// The suite app's tools: its own `tools\` when that has uv.exe, else the one the suite's apps share beside them.
fn tools_dir(here: &Path) -> PathBuf {
    let own = here.join("tools");
    let shared = here.parent().map(|p| p.join("tools"));
    match shared {
        Some(shared) if !own.join("uv.exe").is_file() && shared.is_dir() => shared,
        _ => own,
    }
}

/// `s` as a JSON string.
fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Asks the AudioAI on `port` to open `files` and come to the front. False when no AudioAI answers there.
fn hand_over(port: u16, files: &[PathBuf]) -> bool {
    let list: Vec<String> = files.iter().map(|f| json_string(&f.to_string_lossy())).collect();
    let request = format!("{{\"id\": 1, \"method\": \"app.open\", \"params\": {{\"paths\": [{}]}}}}\n", list.join(", "));
    let ask = || -> std::io::Result<String> {
        let mut s = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_millis(800))?;
        s.set_read_timeout(Some(Duration::from_secs(5)))?;
        s.write_all(request.as_bytes())?;
        let mut reply = String::new();
        BufReader::new(s).read_line(&mut reply)?;
        Ok(reply)
    };
    ask().is_ok_and(|r| r.replace(' ', "").contains("\"ok\":true"))
}

/// Ends this app's brain (the pid the panel wrote), with everything it started (uv → python → claude). Only when that
/// pid is still a uv or python process: a pid left from a crash may belong to something else by now.
fn end_brain(dir: &Path) {
    let pid_file = dir.join("brain.pid");
    let Some(pid) =
        std::fs::read_to_string(&pid_file).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
    else {
        return;
    };
    let image =
        no_window(Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"]).stdin(Stdio::null()).stderr(Stdio::null()))
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase())
            .unwrap_or_default();
    if image.contains("\"uv.exe\"") || image.contains("\"python") {
        let _ = no_window(Command::new("taskkill").args(["/F", "/T", "/PID", &pid]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()))
            .status();
    }
    let _ = std::fs::remove_file(pid_file);
}

fn main() {
    let exe = std::env::current_exe().expect("own path");
    let here = exe.parent().expect("own folder").to_path_buf();
    let engine = here.join("soundcraft.exe");

    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| here.clone());
    let data = base.join(APP);
    let dir = data.join("adzim");
    let _ = std::fs::create_dir_all(dir.join("inbox"));
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(|| here.clone());
    let _ = std::fs::create_dir_all(home.join("Adzim").join(APP)); // where the Agent puts finished files

    // AudioAI is open already: hand the files over to its window
    let port_file = dir.join("port");
    let open_port = || std::fs::read_to_string(&port_file).ok().and_then(|s| s.trim().parse::<u16>().ok());
    let files: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .filter(|a| !a.to_string_lossy().starts_with('-'))
        .map(|a| std::path::absolute(&a).unwrap_or_else(|_| PathBuf::from(a)))
        .collect();
    let Some(_lock) = running_lock(&dir.join("running.lock")) else {
        // it may only just have been started: its window answers within seconds
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(30) {
            if open_port().is_some_and(|p| hand_over(p, &files)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        alert(&format!("{APP} is already open, but its window does not answer. Close it, then open {APP} again."));
        return;
    };
    // its launcher was ended but its window is still open
    if open_port().is_some_and(|p| hand_over(p, &files)) {
        return;
    }

    // a brain left from a crash, then a fresh start with an empty chat (the brain clears it when the app quits, too)
    end_brain(&dir);
    let _ = std::fs::write(dir.join("state.json"), r#"{"lines": [], "busy": false, "status": ""}"#);
    let _ = std::fs::write(dir.join("sessions.json"), "{}");
    for f in std::fs::read_dir(dir.join("inbox")).into_iter().flatten().flatten() {
        let _ = std::fs::remove_file(f.path());
    }
    for f in ["clear", "stop", "login", "login_cancel", "logout", "login.json"] {
        let _ = std::fs::remove_file(dir.join(f));
    }
    let app_log = dir.join("app.log");
    if app_log.is_file() {
        let _ = std::fs::rename(&app_log, dir.join("app.prev.log"));
    }

    // the port is only tried here, then left for the engine to listen on
    let port =
        [PORT, 0].into_iter().find_map(|p| TcpListener::bind((Ipv4Addr::LOCALHOST, p)).and_then(|l| l.local_addr()).ok()).map_or(PORT, |a| a.port());
    let _ = std::fs::write(&port_file, port.to_string());

    let tools = tools_dir(&here);
    let path = std::env::join_paths(std::iter::once(tools.clone()).chain(std::env::var_os("PATH").iter().flat_map(std::env::split_paths)))
        .unwrap_or_default();
    let status = Command::new(&engine)
        .args(std::env::args_os().skip(1))
        .env("PATH", &path)
        .env("ADZIM_DIR", &dir)
        .env("ADZIM_TOOLS", &tools)
        .env("ADZIM_APP", "SuaraKraf")
        .env("ADZIM_CLI", here.join("adzim").join("soundcraft-cli.exe"))
        .env("ADZIM_CTL_PORT", port.to_string())
        .env("SOUNDCRAFT_CONFIG_DIR", &data)
        .env("SOUNDCRAFT_CONTROL_PORT", port.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log_file(&app_log))
        .spawn()
        .and_then(|mut c| c.wait());
    if let Err(e) = &status {
        alert(&format!("{APP} could not start: {e}\n{}", engine.display()));
    }
    // the app is gone: its brain too (it also notices by itself, within a second)
    end_brain(&dir);
    let _ = std::fs::remove_file(port_file);
}
