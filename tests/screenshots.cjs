// Render the production UI against fictional data. No shell, provider or SSH calls.
const { chromium } = require("playwright");
const path = require("node:path");

async function capture(browser) {
  const page = await browser.newPage({
    viewport: { width: 1280, height: 756 },
    reducedMotion: "reduce",
  });
  page.setDefaultTimeout(5000);
  page.on("pageerror", (error) => {
    throw error;
  });
  await page.addInitScript(() => {
    const agents = [
      {
        name: "API review",
        instruction: "Review the HTTP contract and its tests.",
      },
      {
        name: "Migration checks",
        instruction: "Check the migration and rollback paths.",
      },
      {
        name: "Release notes",
        instruction: "Summarize changes since the last tag.",
      },
    ];
    const projects = [
      [
        "Atlas API",
        "Platform",
        "server",
        "Menta",
        "HTTP and jobs",
      ],
      ["Atlas Web", "Platform", "web-browser", "Azul", "Client dashboard"],
      [
        "Design system",
        "Platform",
        "blocks",
        "Violeta",
        "UI components",
      ],
      [
        "Deployments",
        "Operations",
        "workflow",
        "Ámbar",
        "Release pipelines",
      ],
      [
        "Metrics",
        "Operations",
        "branch",
        "Coral",
        "Alerts and charts",
      ],
      [
        "Notebook",
        "Personal",
        "accessories-text-editor",
        "Rosa",
        "Notes",
      ],
    ].map(([name, group, icon, color, subtitle]) => ({
      name,
      group,
      icon,
      color,
      subtitle,
      path: "/workspace/" + name.toLowerCase().replaceAll(" ", "-"),
      agents,
    }));
    const devices = [
      "Build runner",
      "Atlas staging",
      "Metrics lab",
      "Media archive",
    ].map((name, i) => ({
      name,
      group: i === 3 ? "Home" : "Platform",
      type: i === 3 ? "NAS" : "Servidor",
      host: ["build", "staging", "metrics", "storage"][i] + ".example.org",
      user: "demo",
      port: "",
      pin: i === 1,
      icon: "server",
      color: ["Ámbar", "Menta", "Violeta", "Azul"][i],
      os: "Linux",
      tags: i === 3 ? "backup" : "dev",
      projects: i === 1 ? [projects[0].path] : [],
    }));
    localStorage.setItem(
      "termy-v1",
      JSON.stringify({
        projects,
        devices,
        selected: projects[0].path,
        account: "codex",
        name: "Alex",
        font: 15,
        accent: "Menta",
      }),
    );
    const end = Math.floor(Date.now() / 1000) + 86400;
    const prompt = "\x1b[38;5;80matlas-api\x1b[0m \x1b[38;5;111mmain\x1b[0m ❯ ";
    const output = [
      [
        prompt + "cargo test --lib",
        "",
        "    \x1b[32mFinished\x1b[0m test profile in 0.41s",
        "     \x1b[32mRunning\x1b[0m unit tests src/lib.rs",
        "",
        "running 6 tests",
        ...[
          "http::health",
          "http::list_projects",
          "http::filter_by_tag",
          "jobs::schedule",
          "jobs::retry",
          "store::round_trip",
        ].map((t) => "test " + t + " ... \x1b[32mok\x1b[0m"),
        "",
        "test result: \x1b[32mok\x1b[0m. 6 passed; 0 failed; 0 ignored",
        "",
        "" + prompt + "git diff --stat",
        " src/http.rs       | 18 \x1b[32m++++++++++++\x1b[31m------\x1b[0m",
        " tests/projects.rs | 24 \x1b[32m++++++++++++++++++++++++\x1b[0m",
        " 2 files changed, 36 insertions(+), 6 deletions(-)",
        "",
        prompt,
      ],
      [
        prompt + "cargo run --bin atlas",
        "",
        "    \x1b[32mFinished\x1b[0m dev profile in 0.33s",
        "     \x1b[32mRunning\x1b[0m `target/debug/atlas`",
        "",
        "  \x1b[1mAtlas API\x1b[0m  ·  development",
        "",
        "  Local    \x1b[36mhttp://localhost:8080\x1b[0m",
        "  Storage  SQLite",
        "",
        "\x1b[90m12:40:00\x1b[0m  Listening on 127.0.0.1:8080",
        "",
        ...[
          "/health",
          "/v1/projects",
          "/v1/projects/42",
          "/v1/jobs",
          "/v1/projects?tag=web",
          "/v1/metrics",
        ].map(
          (url, i) =>
            "\x1b[90m12:40:" +
            [12, 14, 15, 18, 23, 26][i] +
            "\x1b[0m  \x1b[32m200\x1b[0m  GET  " +
            url,
        ),
        "",
        "\x1b[90mPress Ctrl+C to stop the server\x1b[0m",
      ],
    ];
    let n = 0;
    window.__TAURI_INTERNALS__ = {
      metadata: {
        currentWindow: { label: "main" },
        currentWebview: { label: "main" },
      },
      transformCallback() {
        return 1;
      },
      async invoke(cmd, args) {
        if (args?.params?.op === "available_projects") return args.params.paths.map(() => true);
        if (cmd === "query")
          return (
            {
              scan: {
                home: "/workspace",
                os: "linux",
                codex: [{ key: "codex" }, { key: "codex-lab" }],
                github: [],
                gitlab: [],
                ssh: ["lab"],
                tools: { ssh: true, sftp: true },
              },
              quota: {
                codex: [
                  0,
                  [
                    [300, 84, end],
                    [10080, 69, end],
                  ],
                ],
                "codex-lab": [0, [[10080, 91, end]]],
              },
              flows: [["Check API", "cargo test --lib"]],
              discover: ["cargo test", "cargo build"],
            }[args.params.op] || []
          );
        if (cmd === "start")
          args.output.onmessage(
            new TextEncoder().encode(output[n++].join("\r\n")),
          );
        return 1;
      },
    };
  });
  await page.goto("http://localhost:49152");
  const click = (name) =>
    page.getByRole("button", { name, exact: true }).first().click();
  async function shot(name) {
    await page.mouse.move(2, 2);
    await page.waitForTimeout(380);
    await page.screenshot({
      path: path.resolve(__dirname, "../docs/images/" + name + ".png"),
      animations: "disabled",
    });
  }
  await click("Dividir o reunir");
  await click("Proyectos");
  await shot("workspace");
  await click("Nueva sesión");
  await shot("agents");
  await page.keyboard.press("Escape");
  await click("SSH");
  await click("Dispositivos");
  await shot("devices");
  await page.keyboard.press("Escape");
  await click("Proyectos");
  await click("Editar proyecto");
  await shot("project");
}
(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME });
  try {
    await capture(browser);
  } finally {
    await browser.close();
  }
})();
