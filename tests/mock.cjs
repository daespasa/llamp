// Local fixtures shared between the browser-only smoke tests.
module.exports = function mockDesktop() {
  window.starts = [];
  window.__TAURI_INTERNALS__ = {
    metadata: {
      currentWindow: { label: "main" },
      currentWebview: { label: "main" },
    },
    transformCallback() {
      return 1;
    },
    async invoke(c, a) {
      if (a?.params?.op === "rank") return a.params.items.map((_, i) => i);
      if (a?.params?.op === "available_projects")
        return a.params.paths.map((path) => !path.endsWith("/missing"));
      if (a?.params?.op === "worktrees")
        return [
          { branch: "main", path: a.params.path },
          { branch: "topic/linked", path: "/mock/linked copy" },
        ];
      if (c === "query")
        return (
          {
            scan: {
              home: "/mock",
              os: sessionStorage.testOS || "linux",
              codex: [{ key: "codex" }, { key: "codex-demo" }],
              github: ["sample"],
              gitlab: ["example"],
              tools: { gh: true, glab: true, acli: true },
              ssh: ["stage"],
            },
            notes: ["Test.md"],
            branch: "feat/demo-42",
            jira_search: [
              { key: "DEMO-42", title: "Test issue", status: "Open" },
            ],
            quota: {},
          }[a.params.op] || []
        );
      if (c.startsWith("plugin:window|")) {
        (window.actions ||= []).push(c.split("|")[1]);
        if (c.endsWith("|is_maximized")) return false;
      }
      if (c === "start") starts.push(a.params);
      if (c === "plugin:dialog|open") return "/mock/repo";
      return 1;
    },
  };
};
