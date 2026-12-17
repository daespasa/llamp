// Run only in a disposable GitHub runner. The test binary is never packaged.
import { readFileSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
if (process.env.GITHUB_ACTIONS !== "true")
  throw Error("Requires disposable CI workspace");
const ui = "src/main.js",
  backend = "src-tauri/src/main.rs";
const js = readFileSync(ui, "utf8"),
  rust = readFileSync(backend, "utf8");
const windows = process.platform === "win32";
try {
  writeFileSync(
    ui,
    js.replace(
      "boot().catch(fail);",
      readFileSync("tests/native-session.js", "utf8"),
    ),
  );
  writeFileSync(
    backend,
    rust.replace(
      "match op {",
      `match op {
      "ci_progress"=>{ println!("Progress: {}",params["step"]);return Ok(Value::Null) }
      "ci_result" => {
        let passed = params["ok"] == true;
        println!("Native desktop flow passed: {}",passed);
        window.app_handle().exit(if passed {0} else {1});
        return Ok(Value::Null)
      }`,
    ),
  );
  execFileSync(
    process.execPath,
    ["node_modules/@tauri-apps/cli/tauri.js", "build", "--no-bundle", "--ci"],
    { stdio: "inherit" },
  );
  for (let trial = 0; trial < (windows ? 3 : 1); trial++)
    execFileSync(
      "src-tauri/target/release/llamp" + (windows ? ".exe" : ""),
      [],
      {
        timeout: 90000,
        stdio: "inherit",
      },
    );
} finally {
  writeFileSync(ui, js);
  writeFileSync(backend, rust);
}
