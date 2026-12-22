// Run only in a disposable GitHub runner. Build installers before this test.
// Diagnostic events contain only fixed milestones and synthetic fixture results.
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { execFileSync, spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { prepareNativeFixture } from "./native-fixture.mjs";
if (process.env.GITHUB_ACTIONS !== "true")
  throw Error("Requires disposable CI workspace");
const ui = "src/main.js",
  backend = "src-tauri/src/main.rs",
  profilesPath = "src-tauri/src/profiles.rs";
const js = readFileSync(ui, "utf8"),
  rust = readFileSync(backend, "utf8"),
  profiles = readFileSync(profilesPath, "utf8");
const windows = process.platform === "win32";
function inject(source, marker, replacement) {
  if (source.split(marker).length !== 2)
    throw Error("Test entry point missing or ambiguous: " + marker);
  return source.replace(marker, () => replacement);
}
const work = mkdtempSync(join(tmpdir(), "llamp-check-"));
try {
  const fixtures = prepareNativeFixture(work);
  // Windows uses known folders instead of HOME. In this disposable build
  // substitute just the home lookup, leaving the actual detectors unchanged.
  writeFileSync(
    profilesPath,
    inject(
      profiles,
      'dirs::home_dir().expect("home directory")',
      'PathBuf::from(env::var_os("LLAMP_CI_HOME").unwrap())',
    ),
  );
  writeFileSync(
    ui,
    inject(
      js,
      "boot().catch(fail);",
      readFileSync("tests/native-session.js", "utf8"),
    ),
  );
  let testCode = inject(
    rust,
    "fn main() {",
    `
${readFileSync("tests/fixture-web.rs", "utf8")}
fn ci_trace(message: &str) {
    if let Some(path) = std::env::var_os("LLAMP_CI_TRACE") {
        if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(format!("{message}\\n").as_bytes());
        }
    }
}
fn ci_passed() {
    let path = std::env::var_os("LLAMP_CI_PASSED").expect("missing CI completion path");
    fs::write(path, b"passed\\n").expect("write CI completion marker");
}
fn main() {
    ci_trace("process started");`,
  );
  // Distinguish an empty PTY from a missing webview update. Never log bytes.
  testCode = inject(
    testCode,
    "output.send(Response::new(packet)).is_ok()",
    `if packet.is_empty() {
                ci_trace("PTY end");
            } else if packet.windows(11).any(|w| w == b"LLAMP_TEST_") {
                ci_trace("fixture marker sent");
            }
            output.send(Response::new(packet)).is_ok()`,
  );
  testCode = inject(
    testCode,
    ".setup(|app| {",
    '.setup(|app| { ci_trace("window initialized");',
  );
  testCode = inject(
    testCode,
    "app.manage(Mutex::new(db));",
    'app.manage(Mutex::new(db)); ci_trace("database ready");',
  );
  testCode = inject(
    testCode,
    "cmd.cwd(cwd);",
    'ci_trace("opening PTY"); cmd.cwd(cwd);',
  );
  testCode = inject(
    testCode,
    "w.app_handle().exit(0)",
    'ci_passed(); w.app_handle().exit(0)',
  );
  writeFileSync(
    backend,
    inject(
      testCode,
      "match op {",
      `match op {
      "ci_guard" => return Ok(json!(true)),
      "ci_web" => return Ok(json!(ci_web_server()?)),
      "ci_panel" => {
        let Some(view) = window.get_webview("llamp-web-panel") else { return Ok(Value::Null) };
        let url=view.url().map_err(|e|e.to_string())?;
        let size=view.size().map_err(|e|e.to_string())?;
        return Ok(json!({"path":url.path(),"width":size.width,"height":size.height}));
      }
      "ci_root" => {
        let home = profiles::home();
        for name in ["codex", "ssh", "sftp"] {
            if program(name).and_then(|path| path.parent().map(Path::to_owned)) != Some(home.join("bin")) {
                return Err("Missing private CLI fixture".into());
            }
        }
        if program("codex-work").is_some() || program("codex-personal").is_some() {
            return Err("Unexpected profile wrapper".into());
        }
        return Ok(json!(std::env::var("LLAMP_CI_FIXTURE").unwrap()));
      }
      "ci_progress"=>{ ci_trace(params["step"].as_str().unwrap_or("unknown"));return Ok(Value::Null) }
      "ci_failure" => {
        ci_trace("failed");
        window.state::<Sessions>().shutdown();
        window.app_handle().exit(1);
        return Ok(Value::Null)
      }`,
    ),
  );
  execFileSync(
    process.execPath,
    ["node_modules/@tauri-apps/cli/tauri.js", "build", "--no-bundle", "--ci"],
    { stdio: "inherit" },
  );
  const hostEnv = Object.fromEntries(
    Object.entries(process.env).filter(([key]) => key.toUpperCase() !== "PATH"),
  );
  for (let trial = 0; trial < (windows ? 3 : 1); trial++) {
    const trace = join(work, "trace-" + trial);
    // PTY shutdown can append diagnostics after the final UI assertion.
    const completion = join(work, "passed-" + trial);
    writeFileSync(trace, "");
    const result = spawnSync(
      "src-tauri/target/release/llamp" + (windows ? ".exe" : ""),
      [],
      {
        env: {
          ...hostEnv,
          ...fixtures,
          LLAMP_CI_TRACE: trace,
          LLAMP_CI_PASSED: completion,
        },
        timeout: 90000,
        stdio: "inherit",
      },
    );
    const stages = readFileSync(trace, "utf8").trim().split(/\r?\n/);
    console.log("Trial", trial + 1, stages.join(" -> "));
    if (result.error) throw result.error;
    if (
      result.status !== 0 ||
      !stages.includes("closing both sessions") ||
      stages.includes("failed") ||
      !existsSync(completion) ||
      readFileSync(completion, "utf8") !== "passed\n"
    )
      throw Error(
        "Native desktop check failed or exited before final assertion",
      );
  }
} finally {
  writeFileSync(ui, js);
  writeFileSync(backend, rust);
  writeFileSync(profilesPath, profiles);
  // Windows can briefly retain directory handles while ConPTY shuts down.
  rmSync(work, {
    force: true,
    recursive: true,
    maxRetries: 10,
    retryDelay: 100,
  });
}
