// Copy and download buttons. The guide is complete without them.
const cs = document.documentElement.lang === "cs";
const text = cs
  ? { copy: "Kopírovat", copied: "Zkopírováno", failed: "Nejde zkopírovat, označ text ručně", save: "Stáhnout" }
  : { copy: "Copy", copied: "Copied", failed: "Can't copy, select the text by hand", save: "Download" };

const svg = (paths) => `<svg viewBox="0 0 24 24" aria-hidden="true">${paths}</svg>`;
const icons = {
  copy: svg('<rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1"/>'),
  done: svg('<path d="M4 12.5l5.5 5.5L20 7"/>'),
  failed: svg('<path d="M6 6l12 12M18 6L6 18"/>'),
  save: svg('<path d="M12 4v11M7 10.5l5 5 5-5M5 20h14"/>'),
};

// Tells screen readers how copying went.
const announcer = document.createElement("div");
announcer.className = "sr";
announcer.setAttribute("aria-live", "polite");
document.body.append(announcer);

function button(className, html, onClick) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = className;
  b.innerHTML = html;
  b.addEventListener("click", onClick);
  return b;
}

function copyButton(content) {
  const b = button("copy", "", async () => {
    let ok = true;
    try {
      await navigator.clipboard.writeText(content);
    } catch {
      ok = false;
    }
    show(ok ? "done" : "failed", ok ? text.copied : text.failed);
    announcer.textContent = b.title;
    clearTimeout(timer);
    timer = setTimeout(() => {
      show("copy", text.copy);
      announcer.textContent = "";
    }, 2000);
  });
  let timer;
  function show(state, label) {
    b.innerHTML = icons[state];
    b.classList.toggle("done", state === "done");
    b.title = label;
    b.setAttribute("aria-label", label);
  }
  show("copy", text.copy);
  return b;
}

function downloadButton(content, file) {
  return button("download", `${icons.save} ${text.save} ${file}`, () => {
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([content], { type: "text/plain" }));
    a.download = file;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  });
}

for (const block of document.querySelectorAll(".code[data-copy]")) {
  const content = block.querySelector("pre").textContent.trim();
  block.append(copyButton(content));
  const file = block.dataset.download;
  if (file) {
    block.after(downloadButton(content + "\n", file));
  }
}

// Switching the language stays at the same step.
for (const a of document.querySelectorAll(".langs a")) {
  a.addEventListener("click", () => (a.hash = location.hash));
}
