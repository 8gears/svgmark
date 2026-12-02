// Upgrades the CSS radio switchers that site/build.py writes into ARIA tablists. The radios
// stay the single source of state, so the page behaves the same with and without this file.
"use strict";

function select(radio, focus) {
  radio.checked = true;
  radio.dispatchEvent(new Event("change", { bubbles: true }));
  if (focus) document.getElementById(radio.id + "-tab").focus();
}

function sync(figure) {
  for (const radio of figure.querySelectorAll(".view-radio")) {
    const tab = document.getElementById(radio.id + "-tab");
    tab.setAttribute("aria-selected", String(radio.checked));
    tab.tabIndex = radio.checked ? 0 : -1;
  }
}

function replay(figure) {
  // An SVG in <img> runs its animation once; a new URL gives it a fresh timeline.
  const img = figure.querySelector(".view-radio.r-animated:checked ~ .view-panels .p-animated img");
  if (img) img.src = img.src.split("#")[0] + "#t=" + Date.now();
}

function addCopy(panel) {
  const pre = panel.querySelector("pre");
  const button = document.createElement("button");
  button.type = "button";
  button.className = "copy";
  button.textContent = "Copy";
  button.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(pre.textContent + "\n");
      button.textContent = "Copied";
    } catch {
      button.textContent = "Select and copy";
    }
    setTimeout(() => (button.textContent = "Copy"), 1500);
  });
  panel.querySelector(".view-caption").prepend(button);
}

function upgrade(figure) {
  const radios = [...figure.querySelectorAll(".view-radio")];
  const list = figure.querySelector(".view-tabs");
  list.setAttribute("role", "tablist");
  for (const radio of radios) {
    const tab = document.getElementById(radio.id + "-tab");
    const panel = document.getElementById(radio.id + "-panel");
    radio.hidden = true;
    tab.setAttribute("role", "tab");
    tab.setAttribute("aria-controls", panel.id);
    panel.setAttribute("role", "tabpanel");
    panel.setAttribute("aria-labelledby", tab.id);
    if (radio.value === "source") {
      panel.tabIndex = 0;
      addCopy(panel);
    }
  }
  list.addEventListener("keydown", (event) => {
    const current = radios.findIndex((r) => r.checked);
    const last = radios.length - 1;
    const next = {
      ArrowRight: current === last ? 0 : current + 1,
      ArrowLeft: current === 0 ? last : current - 1,
      Home: 0,
      End: last,
    }[event.key];
    if (next !== undefined) {
      event.preventDefault();
      select(radios[next], true);
    } else if (event.key === " " || event.key === "Enter") {
      event.preventDefault();
      const tab = event.target.closest("[role=tab]");
      if (tab) select(document.getElementById(tab.htmlFor), false);
    }
  });
  figure.addEventListener("change", () => {
    sync(figure);
    replay(figure);
  });
  sync(figure);
}

function viewAll(figures) {
  const group = document.querySelector(".view-all");
  if (!group || !figures.length) return;
  const seen = new Map();
  const widest = figures.reduce((a, b) => (b.querySelectorAll(".view-tab").length > a.querySelectorAll(".view-tab").length ? b : a));
  for (const tab of widest.querySelectorAll(".view-tab")) {
    const key = document.getElementById(tab.htmlFor).value;
    if (!seen.has(key)) seen.set(key, tab.textContent);
  }
  for (const [key, label] of seen) {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = label;
    button.dataset.view = key;
    button.setAttribute("aria-pressed", "false");
    button.addEventListener("click", () => {
      for (const figure of figures) {
        const radio = figure.querySelector(`.view-radio[value="${key}"]`);
        if (radio) select(radio, false);
      }
      for (const b of group.querySelectorAll("button")) {
        b.setAttribute("aria-pressed", String(b === button));
      }
    });
    group.append(button);
  }
  group.hidden = false;
}

const figures = [...document.querySelectorAll("figure.views")];
figures.forEach(upgrade);
viewAll(figures);
