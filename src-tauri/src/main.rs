#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use llamp::{commands, discovery, profiles, tools};
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use profiles::program;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    thread,
};
use tauri::{
    ipc::{Channel, Response},
    Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

#[derive(Default)]
struct Clips(Mutex<Vec<PathBuf>>);
impl Clips {
    fn save(&self, base: &Path, data: &str) -> Result<PathBuf, String> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        if data.len() > 12 * 1024 * 1024 {
            return Err("Imagen demasiado grande".into());
        }
        let image = STANDARD.decode(data).map_err(|_| "Imagen no válida")?;
        if !image.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("Se necesita una imagen PNG".into());
        }
        let mut files = self.0.lock().unwrap();
        let file = base.join(format!(
            "clip-{}-{}.png",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut writer = opts
            .open(&file)
            .map_err(|_| "No se pudo guardar la imagen")?;
        files.push(file.clone());
        writer
            .write_all(&image)
            .map_err(|_| "Error al guardar la imagen")?;
        Ok(file)
    }
}
struct Session {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    kill: Box<dyn ChildKiller + Send + Sync>,
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.kill.kill();
    }
}
#[derive(Default)]
struct Sessions(Mutex<HashMap<u32, Session>>);
fn local(w: &WebviewWindow) -> Result<(), String> {
    if w.label() == "main" {
        Ok(())
    } else {
        Err("Acceso denegado".into())
    }
}
fn dims(rows: u16, cols: u16) -> PtySize {
    PtySize {
        rows: rows.clamp(2, 500),
        cols: cols.clamp(2, 1000),
        pixel_width: 0,
        pixel_height: 0,
    }
}
fn command(name: &str, args: &[&str]) -> Result<CommandBuilder, String> {
    let path = program(name).ok_or_else(|| {
        format!("No se encontró {name} en PATH. Instálalo y vuelve a abrir Llamp.")
    })?;
    // ConPTY needs an executable. Run supported npm entry points via Node,
    // keeping user prompts out of cmd.exe command strings.
    #[cfg(windows)]
    if path.extension().is_some_and(|ext| ext != "exe") {
        let entry = match name {
            "codex" => "@openai/codex/bin/codex.js",
            "claude" => "@anthropic-ai/claude-code/cli.js",
            "gemini" => "@google/gemini-cli/dist/index.js",
            _ => return Err(format!("Instala la versión .exe de {name}.")),
        };
        let script = path.with_file_name("node_modules").join(entry);
        let node = program("node").filter(|p| p.extension().is_some_and(|e| e == "exe"));
        if let Some(node) = node.filter(|_| script.is_file()) {
            let mut cmd = CommandBuilder::new(node);
            cmd.arg(script);
            cmd.args(args);
            return Ok(cmd);
        }
        return Err(format!("No se encontró Node o el paquete npm de {name}."));
    }
    let mut cmd = CommandBuilder::new(path);
    cmd.args(args);
    Ok(cmd)
}
fn launch(kind: &str, args: &Value, base: &Path) -> Result<CommandBuilder, String> {
    let get = |k: &str| args[k].as_str().unwrap_or("");
    let mut cmd = match kind {
        "shell" if cfg!(windows) => command(
            "powershell",
            &[
                "-NoLogo",
                "-NoExit",
                "-Command",
                r#"function prompt { $rc = if ($?) {0} else {1}; $e = [char]27; $b = [char]7; "$e]133;D;$rc$b$e]133;A$b$(Split-Path -Leaf $pwd) > $e]133;B$b" }"#,
            ],
        )?,
        "shell" => {
            let mut c = CommandBuilder::new("/bin/bash");
            c.args([
                "--rcfile",
                base.join("bash.rc").to_str().ok_or("Ruta inválida")?,
                "-i",
            ]);
            c
        }
        "ssh" | "sftp" => {
            let args = llamp::remote::destination(kind, get("alias"), get("user"), get("port"))?;
            let mut c = command(kind, &[])?;
            c.args(args);
            c
        }
        "git-status" => command("git", &["status", "-sb"])?,
        "cerebro" => command("cerebro", &["context"])?,
        "github-login" => command("gh", &["auth", "login", "--web"])?,
        "github-status" => command("gh", &["auth", "status"])?,
        "github-switch" => command("gh", &["auth", "switch"])?,
        "github" => command("gh", &["repo", "list", "--limit", "50"])?,
        "github-pr" => command("gh", &["pr", "status"])?,
        "gitlab-login" => command("glab", &["auth", "login"])?,
        "gitlab-status" => command("glab", &["auth", "status"])?,
        "gitlab" => command("glab", &["repo", "list"])?,
        "gitlab-mr" => command("glab", &["mr", "list"])?,
        "jira-login" => command("acli", &["jira", "auth", "login", "--web"])?,
        "jira-status" => command("acli", &["jira", "auth", "status"])?,
        "jira" => command(
            "acli",
            &[
                "jira",
                "workitem",
                "search",
                "--jql",
                "assignee = currentUser() AND resolution = Unresolved ORDER BY updated DESC",
                "--limit",
                "50",
            ],
        )?,
        "flow" if cfg!(windows) => command(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                &format!("$ErrorActionPreference='Stop'\n{}", get("body")),
            ],
        )?,
        "flow" => {
            let mut c = CommandBuilder::new("/bin/bash");
            c.args(["-e", "-c", get("body")]);
            c
        }
        "codex" | "codex-login" => {
            let key = get("account");
            let profiles = profiles::profiles();
            let path = profiles.get(key).ok_or("Perfil no disponible")?;
            let wrapper = key != "codex" && program(key).is_some();
            let mut c = command(if wrapper { key } else { "codex" }, &[])?;
            if kind == "codex-login" {
                c.arg("login");
            } else {
                if args["resume"] == true {
                    c.arg("resume");
                }
                if !get("model").is_empty() {
                    c.args(["--model", get("model")]);
                }
                if matches!(get("effort"), "low" | "medium" | "high" | "xhigh") {
                    c.args([
                        "-c",
                        &format!("model_reasoning_effort={}", json!(get("effort"))),
                    ]);
                }
                if !get("instruction").is_empty() {
                    c.args([
                        "-c",
                        &format!("developer_instructions={}", json!(get("instruction"))),
                    ]);
                }
                if !get("image").is_empty() {
                    c.args(["--image", get("image")]);
                }
                if !get("prompt").is_empty() {
                    c.arg(get("prompt"));
                }
            }
            if !wrapper {
                c.env("CODEX_HOME", path);
            }
            c
        }
        "agent"
            if matches!(
                get("provider"),
                "claude" | "gemini" | "opencode" | "copilot"
            ) =>
        {
            command(get("provider"), &[])?
        }
        _ => return Err("Acción desconocida".into()),
    };
    cmd.env("TERM", "xterm-256color");
    cmd.env("TERM_PROGRAM", "Llamp");
    cmd.env("COLORTERM", "truecolor");
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("CODEX_") && name != "CODEX_HOME" {
            cmd.env_remove(name)
        }
    }
    if let Ok(path) = std::env::join_paths(profiles::paths()) {
        cmd.env("PATH", path);
    }
    Ok(cmd)
}
#[tauri::command]
async fn start(
    window: WebviewWindow,
    id: u32,
    params: Value,
    rows: u16,
    cols: u16,
    output: Channel<Response>,
) -> Result<(), String> {
    local(&window)?;
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let base = window.path().app_data_dir().map_err(|e| e.to_string())?;
        let mut cmd = launch(params["kind"].as_str().unwrap_or(""), &params, &base)?;
        let cwd = Path::new(params["cwd"].as_str().unwrap_or(""));
        if !cwd.is_absolute() || !cwd.is_dir() {
            return Err("La carpeta ya no existe o no es accesible.".into());
        }
        cmd.cwd(cwd);
        let pair = native_pty_system()
            .openpty(dims(rows, cols))
            .map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let mut child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);
        let state = window.state::<Sessions>();
        let kill = child.clone_killer();
        state.0.lock().unwrap().insert(
            id,
            Session {
                master: pair.master,
                writer,
                kill,
            },
        );
        thread::spawn(move || {
            let mut buffer = [0; 16384];
            while let Ok(n) = reader.read(&mut buffer) {
                if n == 0 || output.send(Response::new(buffer[..n].to_vec())).is_err() {
                    break;
                }
            }
            let _ = child.wait();
            window.state::<Sessions>().0.lock().unwrap().remove(&id);
            let _ = output.send(Response::new(Vec::<u8>::new()));
        });
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
fn io(
    window: WebviewWindow,
    id: u32,
    data: Option<String>,
    size: Option<(u16, u16)>,
) -> Result<(), String> {
    local(&window)?;
    let state = window.state::<Sessions>();
    let mut map = state.0.lock().unwrap();
    if let Some(session) = map.get_mut(&id) {
        if let Some(s) = data {
            session
                .writer
                .write_all(s.as_bytes())
                .map_err(|e| e.to_string())?
        } else if let Some((r, c)) = size {
            session
                .master
                .resize(dims(r, c))
                .map_err(|e| e.to_string())?
        } else {
            map.remove(&id);
        }
    }
    Ok(())
}

#[tauri::command]
async fn read_file(
    window: WebviewWindow,
    root: PathBuf,
    parts: Vec<String>,
) -> Result<Response, String> {
    local(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        llamp::files::preview(&root, &parts).map(Response::new)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn query(window: WebviewWindow, params: Value) -> Result<Value, String> {
    local(&window)?;
    tauri::async_runtime::spawn_blocking(move || -> Result<Value, String> {
        let op = params["op"].as_str().unwrap_or("");
        match op {
            "tree" => {
                let root = Path::new(params["root"].as_str().unwrap_or(""));
                let parts: Vec<String> =
                    serde_json::from_value(params["parts"].clone()).map_err(|_| "Ruta inválida")?;
                return llamp::files::list(root, &parts);
            }
            "scan" => return Ok(profiles::scan()),
            "ai_tools" => {
                let manual = serde_json::from_value(params["manual"].clone())
                    .map_err(|_| "Herramientas no válidas")?;
                return Ok(tools::detect(manual));
            }
            "executable" => {
                return Ok(json!(tools::executable(Path::new(
                    params["path"].as_str().unwrap_or("")
                ))))
            }
            "prepare_projects" => {
                return window
                    .state::<discovery::Search>()
                    .prepare(&params["roots"])
            }
            "search_projects" | "search_status" | "cancel_search" => {
                let search = window.state::<discovery::Search>();
                let id = params["id"].as_u64().ok_or("Selección no válida")?;
                if op == "search_projects" {
                    return search.scan(id, &params["existing"]);
                }
                return Ok(search.status(id, op == "cancel_search"));
            }
            "worktrees" => {
                let git = program("git").ok_or("Git no disponible")?;
                let root = Path::new(params["path"].as_str().ok_or("Proyecto no válido")?);
                let out = std::process::Command::new(git)
                    .current_dir(root)
                    .args(["worktree", "list", "--porcelain", "-z"])
                    .output()
                    .map_err(|_| "No se pudo ejecutar Git")?;
                if !out.status.success() {
                    return Err("No se encontraron worktrees".into());
                }
                let text = String::from_utf8_lossy(&out.stdout);
                return Ok(json!(text
                    .split('\0')
                    .filter_map(|line| line.strip_prefix("worktree "))
                    .filter(|dir| Path::new(dir).is_dir())
                    .collect::<Vec<_>>()));
            }
            "clip_png" => {
                let base = window
                    .path()
                    .app_data_dir()
                    .map_err(|_| "Carpeta no disponible")?;
                return Ok(json!(window.state::<Clips>().save(
                    &base,
                    params["data"].as_str().ok_or("Imagen no válida")?
                )?));
            }
            "jira_search" => return llamp::issues::search(&params),
            "branch" => {
                let root = Path::new(params["path"].as_str().ok_or("Proyecto no válido")?);
                let git = program("git").ok_or("Git no disponible")?;
                let out = std::process::Command::new(git)
                    .current_dir(root)
                    .args(["branch", "--show-current"])
                    .output()
                    .map_err(|_| "No se pudo ejecutar Git")?;
                return Ok(json!(String::from_utf8_lossy(&out.stdout).trim()));
            }
            "notes" => {
                let root = PathBuf::from(params["folder"].as_str().unwrap_or(""));
                let mut result = Vec::new();
                let mut queue = vec![root.clone()];
                while let Some(dir) = queue.pop() {
                    for e in fs::read_dir(dir)
                        .map_err(|_| "No se pudo leer la bóveda")?
                        .flatten()
                    {
                        if e.file_name().to_string_lossy().starts_with('.') {
                            continue;
                        }
                        let Ok(ty) = e.file_type() else { continue };
                        if ty.is_dir() {
                            queue.push(e.path())
                        } else if ty.is_file() && e.path().extension().is_some_and(|e| e == "md") {
                            result.push(
                                e.path()
                                    .strip_prefix(&root)
                                    .unwrap()
                                    .to_string_lossy()
                                    .into_owned(),
                            );
                        }
                        if result.len() >= 10000 {
                            return Ok(json!(result));
                        }
                    }
                }
                result.sort();
                return Ok(json!(result));
            }
            "obsidian" => {
                let path = PathBuf::from(params["path"].as_str().unwrap_or(""))
                    .canonicalize()
                    .map_err(|_| "No se encuentra la nota")?;
                if path.extension().is_none_or(|e| e != "md") {
                    return Err("Selecciona una nota Markdown".into());
                }
                let mut uri = url::Url::parse("obsidian://open").unwrap();
                uri.query_pairs_mut()
                    .append_pair("path", &path.to_string_lossy());
                let (tool, opts) = if cfg!(windows) {
                    ("rundll32.exe", vec!["url.dll,FileProtocolHandler"])
                } else if cfg!(target_os = "macos") {
                    ("/usr/bin/open", vec![])
                } else {
                    ("xdg-open", vec![])
                };
                std::process::Command::new(tool)
                    .args(opts)
                    .arg(uri.as_str())
                    .spawn()
                    .map_err(|_| "Instala Obsidian para abrir notas.")?;
                return Ok(Value::Null);
            }
            _ => {}
        }
        let db = window.state::<Mutex<rusqlite::Connection>>();
        let result = commands::handle(&db.lock().unwrap(), &params).map_err(|e| e.to_string());
        result
    })
    .await
    .map_err(|e| e.to_string())?
}
fn web(url: &url::Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url
            .host_str()
            .is_some_and(|host| host != "tauri.localhost" && host != "ipc.localhost")
}
#[tauri::command]
async fn browse(window: WebviewWindow, url: String) -> Result<(), String> {
    local(&window)?;
    let url = url::Url::parse(&url).map_err(|_| "Dirección inválida")?;
    if !web(&url) {
        return Err("Introduce una dirección HTTP o HTTPS".into());
    }
    let name = format!(
        "browser-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    );
    WebviewWindowBuilder::new(window.app_handle(), name, WebviewUrl::External(url.clone()))
        .title(url.as_str())
        .incognito(true)
        .on_navigation(web)
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}
fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(Sessions::default())
        .manage(Clips::default())
        .manage(discovery::Search::default())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            fs::create_dir_all(&dir)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
            }
            fs::write(dir.join("bash.rc"), include_str!("bash.rc"))?;
            let db = rusqlite::Connection::open(dir.join("commands.sqlite3"))?;
            commands::init(&db)?;
            app.manage(Mutex::new(db));
            Ok(())
        })
        .on_window_event(|w, e| {
            if w.label() == "main" && matches!(e, tauri::WindowEvent::Destroyed) {
                w.state::<Sessions>().0.lock().unwrap().clear();
                for path in w.state::<Clips>().0.lock().unwrap().drain(..) {
                    let _ = fs::remove_file(path);
                }
                w.app_handle().exit(0)
            }
        })
        .invoke_handler(tauri::generate_handler![
            start, io, query, browse, read_file
        ])
        .run(tauri::generate_context!())
        .expect("No se pudo abrir Llamp");
}
