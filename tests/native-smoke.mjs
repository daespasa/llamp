// Run only in a disposable GitHub runner. Build installers before this test.
// Diagnostic events contain only fixed milestones and synthetic fixture results.
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { execFileSync, spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
if (process.env.GITHUB_ACTIONS !== "true")
  throw Error("Requires disposable CI workspace");
const ui = "src/main.js",
  backend = "src-tauri/src/main.rs";
const js = readFileSync(ui, "utf8"),
  rust = readFileSync(backend, "utf8");
const windows = process.platform === "win32";
function inject(source, marker, replacement) {
  if (source.split(marker).length !== 2)
    throw Error("Test entry point missing or ambiguous: " + marker);
  return source.replace(marker, () => replacement);
}
const work = mkdtempSync(join(tmpdir(), "llamp-check-"));
try {
  const root = join(work, "test project");
  mkdirSync(join(root, "sample", ".git"), { recursive: true });
  writeFileSync(join(root, "hello.md"), "# Llamp · València\n");
  writeFileSync(
    join(root, "package.json"),
    JSON.stringify({ scripts: { smoke: "echo demo" } }),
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
fn ci_trace(message: &str) {
    if let Some(path) = std::env::var_os("LLAMP_CI_TRACE") {
        if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{}", message);
        }
    }
}
fn main() {
    ci_trace("process started");`,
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
    "let mut child = pair.slave.spawn_command(cmd)",
    'ci_trace("opening PTY"); let mut child = pair.slave.spawn_command(cmd)',
  );
  testCode = inject(
    testCode,
    "let kill = child.clone_killer();",
    'ci_trace("PTY ready"); let kill = child.clone_killer();',
  );
  testCode = inject(
    testCode,
    "w.app_handle().exit(0)",
    'ci_trace("passed"); w.app_handle().exit(0)',
  );
  writeFileSync(
    backend,
    inject(
      testCode,
      "match op {",
      `match op {
      "ci_root" => return Ok(json!(std::env::var("LLAMP_CI_FIXTURE").unwrap())),
      "ci_progress"=>{ ci_trace(params["step"].as_str().unwrap_or("unknown"));return Ok(Value::Null) }
      "ci_failure" => {
        ci_trace("failed");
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
  for (let trial = 0; trial < (windows ? 3 : 1); trial++) {
    const trace = join(work, "trace-" + trial);
    writeFileSync(trace, "");
    const result = spawnSync(
      "src-tauri/target/release/llamp" + (windows ? ".exe" : ""),
      [],
      {
        env: { ...process.env, LLAMP_CI_TRACE: trace, LLAMP_CI_FIXTURE: root },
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
      stages.at(-1) !== "passed"
    )
      throw Error(
        "Native desktop check failed or exited before final assertion",
      );
  }
} finally {
  writeFileSync(ui, js);
  writeFileSync(backend, rust);
  // Windows can briefly retain directory handles while ConPTY shuts down.
  rmSync(work, {
    force: true,
    recursive: true,
    maxRetries: 10,
    retryDelay: 100,
  });
}
