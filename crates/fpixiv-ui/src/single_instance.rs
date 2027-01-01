use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use fpixiv_core::CoreContext;
use tokio::sync::mpsc;

use crate::state::AppEvent;

fn instance_port_path() -> Option<PathBuf> {
    let proj = directories::ProjectDirs::from("com", "fpixiv", "fpixiv")?;
    Some(proj.data_dir().join("instance.port"))
}

/// If another `fpixiv-ui` instance is already running, forwards any `pixiv://` deep-link
/// URL (or a focus ping) to it and returns `true` so this process can exit immediately.
pub fn forward_to_existing_instance(args: &[String]) -> bool {
    let Some(port_path) = instance_port_path() else {
        return false;
    };
    let Ok(raw) = std::fs::read_to_string(&port_path) else {
        return false;
    };
    let Ok(port) = raw.trim().parse::<u16>() else {
        return false;
    };

    let addr = format!("127.0.0.1:{port}");
    let Ok(mut stream) = TcpStream::connect_timeout(
        &addr.parse().expect("valid loopback addr"),
        Duration::from_millis(250),
    ) else {
        // Stale port file from a previous crash; this process becomes the primary instance.
        return false;
    };

    let deep_link = args.iter().find(|a| a.starts_with("pixiv://"));
    let msg = match deep_link {
        Some(url) => format!("URL:{url}\n"),
        None => "FOCUS\n".to_owned(),
    };
    let _ = stream.write_all(msg.as_bytes());
    let _ = stream.flush();
    true
}

/// Starts the primary-instance IPC listener so incoming `pixiv://` callbacks from the
/// browser complete PKCE login in the existing window instead of spawning a new one.
pub fn start_instance_listener(
    core: Arc<CoreContext>,
    runtime: tokio::runtime::Handle,
    tx: mpsc::UnboundedSender<AppEvent>,
    ctx: egui::Context,
) {
    let Some(port_path) = instance_port_path() else {
        return;
    };
    if let Some(parent) = port_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(listener) = TcpListener::bind("127.0.0.1:0") else {
        return;
    };
    let Ok(local_addr) = listener.local_addr() else {
        return;
    };
    let _ = std::fs::write(&port_path, local_addr.port().to_string());
    register_linux_deep_link();
    register_windows_deep_link();

    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok() {
                let trimmed = line.trim();
                if let Some(url) = trimmed.strip_prefix("URL:") {
                    let url_owned = url.to_owned();
                    let core_c = Arc::clone(&core);
                    let tx_c = tx.clone();
                    let ctx_c = ctx.clone();
                    runtime.spawn(async move {
                        match core_c.pixiv.auth.complete_pkce_login(&url_owned).await {
                            Ok(status) => {
                                let _ = tx_c.send(AppEvent::AuthUpdated(status));
                            }
                            Err(e) => {
                                let _ = tx_c.send(AppEvent::AuthError(e.to_string()));
                            }
                        }
                        ctx_c.send_viewport_cmd(egui::ViewportCommand::Focus);
                        ctx_c.request_repaint();
                    });
                } else if trimmed == "FOCUS" {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    ctx.request_repaint();
                }
            }
        }
    });
}

fn register_linux_deep_link() {
    #[cfg(target_os = "linux")]
    std::thread::spawn(|| {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let Some(base) = directories::BaseDirs::new() else {
            return;
        };
        let apps_dir = base.data_local_dir().join("applications");
        if std::fs::create_dir_all(&apps_dir).is_err() {
            return;
        }
        let desktop_path = apps_dir.join("fpixiv-native.desktop");
        let content = format!(
            "[Desktop Entry]\nType=Application\nName=fpixiv\nExec=\"{}\" %u\nTerminal=false\nNoDisplay=true\nMimeType=x-scheme-handler/pixiv;\n",
            exe.display()
        );
        if std::fs::write(&desktop_path, content).is_ok() {
            let _ = std::process::Command::new("xdg-mime")
                .args(["default", "fpixiv-native.desktop", "x-scheme-handler/pixiv"])
                .status();
        }
    });
}

fn register_windows_deep_link() {
    #[cfg(target_os = "windows")]
    std::thread::spawn(|| {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let cmd_val = format!("\"{}\" \"%1\"", exe.display());
        let _ = std::process::Command::new("reg")
            .args(["add", r"HKCU\Software\Classes\pixiv", "/ve", "/d", "URL:Pixiv Protocol", "/f"])
            .status();
        let _ = std::process::Command::new("reg")
            .args(["add", r"HKCU\Software\Classes\pixiv", "/v", "URL Protocol", "/d", "", "/f"])
            .status();
        let _ = std::process::Command::new("reg")
            .args(["add", r"HKCU\Software\Classes\pixiv\shell\open\command", "/ve", "/d", &cmd_val, "/f"])
            .status();
    });
}
