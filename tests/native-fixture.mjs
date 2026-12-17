// Services for a real desktop smoke test. All data stays in the test directory.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, writeFileSync } from "node:fs";
import { join, delimiter } from "node:path";
import { fileURLToPath } from "node:url";

export function prepareNativeFixture(work) {
  const root = join(work, "test project");
  const home = join(work, "data");
  const tools = join(home, "bin");
  const repo = join(root, "sample");
  for (const dir of [
    repo,
    tools,
    join(home, ".ssh"),
    join(home, ".codex-work", "sessions"),
    join(home, ".codex-personal", "sessions"),
    join(home, "gh"),
    join(home, "glab"),
    join(home, "notes", "sample"),
  ])
    mkdirSync(dir, { recursive: true });
  writeFileSync(join(root, "hello.md"), "# Llamp · València\n");
  writeFileSync(
    join(root, "package.json"),
    JSON.stringify({ scripts: { smoke: "echo demo" } }),
  );
  writeFileSync(
    join(home, ".ssh", "config"),
    "Host dev-box\n  HostName dev-box.invalid\nHost *\n",
  );
  writeFileSync(
    join(home, "gh", "hosts.yml"),
    "github.com:\n    user: dev-gh\n",
  );
  writeFileSync(
    join(home, "glab", "config.yml"),
    "hosts:\n  gitlab.com:\n    username: dev-gl\n",
  );
  writeFileSync(join(home, "notes", "sample", "Demo.md"), "# Demo\n");
  writeFileSync(join(home, "notes", "sample", "ignore.txt"), "");
  const gitEnv = {
    GIT_CONFIG_NOSYSTEM: "1",
    GIT_CONFIG_GLOBAL: join(home, "gitconfig"),
  };
  writeFileSync(gitEnv.GIT_CONFIG_GLOBAL, "");
  const git = (...args) =>
    execFileSync("git", ["-C", repo, ...args], {
      env: { ...process.env, ...gitEnv },
      stdio: "pipe",
    });
  git("init", "-b", "main");
  git(
    "-c",
    "user.name=Llamp CI",
    "-c",
    "user.email=test@example.test",
    "commit",
    "--allow-empty",
    "--no-gpg-sign",
    "-m",
    "test: empty worktree",
  );
  git("worktree", "add", "-b", "review", join(work, "linked copy"));
  const ext = process.platform === "win32" ? ".exe" : "";
  const stub = join(tools, "codex" + ext);
  execFileSync("rustc", [
    "--edition=2021",
    fileURLToPath(new URL("./fixture-cli.rs", import.meta.url)),
    "-o",
    stub,
  ]);
  for (const command of ["ssh", "sftp"])
    copyFileSync(stub, join(tools, command + ext));
  return {
    ...gitEnv,
    LLAMP_CI_HOME: home,
    LLAMP_CI_FIXTURE: root,
    GH_CONFIG_DIR: join(home, "gh"),
    GLAB_CONFIG_DIR: join(home, "glab"),
    CODEX_HOME: join(home, ".codex"),
    PATH: tools + delimiter + process.env.PATH,
  };
}
