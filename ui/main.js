const { invoke } = window.__TAURI__.core;

const REFRESH_MS = 3000;
const $ = (selector) => document.querySelector(selector);
const ON_WINDOWS = navigator.userAgent.includes("Windows");

// Rows are rebuilt on every refresh, so what they show in passing lives here.
const busy = new Set();
const errors = new Map();
// A list that moves under the pointer puts Stop on the wrong row.
let pointerOverList = false;

function duration(seconds) {
  if (seconds < 60) return `${seconds}s`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)}m`;
  if (seconds < 86400) return `${Math.floor(seconds / 3600)}h`;
  return `${Math.floor(seconds / 86400)}d`;
}

async function act(port, command, args) {
  busy.add(port);
  errors.delete(port);
  await refresh();
  try {
    await invoke(command, { port, ...args });
  } catch (error) {
    errors.set(port, String(error));
  }
  busy.delete(port);
  await refresh();
}

function confirmStop(server) {
  const what = server.project ? `${server.kind} (${server.project})` : server.kind;
  const lines = [`Stop ${what} on port ${server.port}?`];
  if (server.also_on.length) {
    lines.push(`This also takes down port ${server.also_on.join(", ")}.`);
  }
  if (ON_WINDOWS) lines.push("It ends at once, without a chance to clean up.");

  const dialog = $("#confirm");
  dialog.querySelector("p").textContent = lines.join("\n");
  dialog.returnValue = "";
  dialog.showModal();
  return new Promise((resolve) => {
    dialog.addEventListener("close", () => resolve(dialog.returnValue === "stop"), { once: true });
  });
}

async function stopServer(server) {
  if (server.needs_confirm && !(await confirmStop(server))) return;
  await act(server.port, "stop_server", {
    pid: server.pid,
    startTime: server.start_time,
    confirmed: server.needs_confirm,
  });
}

function button(label, port, onClick) {
  const element = document.createElement("button");
  element.textContent = label;
  element.disabled = busy.has(port);
  element.addEventListener("click", onClick);
  return element;
}

function actions(row, port, buttons) {
  const box = cell("actions");
  box.append(...buttons);
  row.append(box);
  if (errors.has(port)) row.append(cell("note", errors.get(port)));
}

// Folder and process names are untrusted: only ever set them as text.
function cell(className, text = "", title = "") {
  const span = document.createElement("span");
  span.className = className;
  span.textContent = text;
  if (title) span.title = title;
  return span;
}

// Stopping the row takes these down too, so say so before anyone clicks.
function projectCell(server) {
  const name = server.project ?? "—";
  const extra = server.also_on.map((port) => `:${port}`).join(" ");
  if (!extra) return cell("project", name, server.project ?? "");
  return cell("project", `${name}  +${extra}`, `Also on ${extra}. Stop closes these too.`);
}

function runningRow(server) {
  const row = document.createElement("li");
  row.classList.toggle("stale", server.stale);
  const age = duration(server.uptime_secs) + (server.stale ? " !" : "");
  row.append(
    cell("dot"),
    cell("port", `:${server.port}`),
    cell("kind", server.kind, server.kind),
    projectCell(server),
    cell("age", age, server.stale ? "Running for a day or more" : ""),
  );
  const open = button("Open", server.port, () => act(server.port, "open_server"));
  const stop = button("Stop", server.port, () => stopServer(server));
  actions(row, server.port, server.is_database ? [stop] : [open, stop]);
  return row;
}

function stoppedRow(entry) {
  const row = document.createElement("li");
  row.className = "stopped";
  const ago = duration(Math.max(0, Math.floor(Date.now() / 1000) - entry.stopped_at));
  const project = entry.project ? ` (${entry.project})` : "";
  const text = cell("project", `stopped ${ago} ago${project}`);
  text.style.gridColumn = "3 / 6";
  row.append(cell("dot"), cell("port", `:${entry.port}`), text);
  const restart = button("Restart", entry.port, () => act(entry.port, "restart_server"));
  const starting = cell("age", "starting…");
  actions(row, entry.port, entry.starting ? [starting] : entry.restartable ? [restart] : []);
  return row;
}

function render({ running, stopped }) {
  const dev = running.filter((s) => s.is_dev);
  const other = running.filter((s) => !s.is_dev);
  $("#servers").replaceChildren(...dev.map(runningRow), ...stopped.map(stoppedRow));
  $("#empty").hidden = dev.length + stopped.length > 0;
  $("#other").hidden = other.length === 0;
  $("#other summary").textContent = `Other apps (${other.length})`;
  $("#other ul").replaceChildren(...other.map(runningRow));
}

async function refresh({ quiet = false } = {}) {
  try {
    const snapshot = await invoke("list_servers");
    if (quiet && pointerOverList) return;
    render(snapshot);
    $("#error").hidden = true;
  } catch (error) {
    $("#error").textContent = String(error);
    $("#error").hidden = false;
  }
}

// A hidden window is not worth scanning for.
setInterval(() => document.visibilityState === "visible" && refresh({ quiet: true }), REFRESH_MS);
for (const list of [$("#servers"), $("#other")]) {
  list.addEventListener("mouseenter", () => (pointerOverList = true));
  list.addEventListener("mouseleave", () => (pointerOverList = false));
}
// A window hidden from under the pointer gets no mouseleave.
const reopened = () => {
  pointerOverList = false;
  refresh();
};
document.addEventListener("visibilitychange", reopened);
window.addEventListener("focus", reopened);
refresh();
