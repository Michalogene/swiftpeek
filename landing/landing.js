"use strict";

const $ = selector => document.querySelector(selector);
const reduced = matchMedia("(prefers-reduced-motion: reduce)");
const mobile = matchMedia("(max-width:740px), (max-width:900px) and (orientation:portrait)");
const phone = $("#phone");
const strip = $(".strip");
const wall = $(".wall");
const source = $("#source");
const index = n => (n % screens.length + screens.length) % screens.length;
const linked = () => screens.findIndex(s => location.hash === "#peek=" + s.name);
let current = Math.max(0, linked());
let width, origin, rightLimit, motion, drag, intro, destination;
let position = 0, offset = 0;

// The wall and the film share one coordinate system. The glass moves
// independently on desktop. On narrow screens the wall moves instead.
const columns = screens.map(screen => {
  const column = document.createElement("pre");
  column.dataset.swift = screen.code;
  return column;
});
wall.replaceChildren(...columns);
const images = screens.map((screen, i) => {
  const img = i === 0 ? strip.firstElementChild : new Image();
  img.alt = screen.alt;
  img.draggable = false;
  strip.append(img);
  return img;
});
function load(i) {
  const img = images[index(i)];
  if (!img.hasAttribute("src")) img.src = screens[index(i)].name + ".webp";
  return img;
}
function place() {
  width = strip.getBoundingClientRect().width;
  origin = $(".lens").getBoundingClientRect().left + ($(".lens").offsetWidth - width) / 2;
  rightLimit = innerWidth - origin - width;
  const half = Math.floor(screens.length / 2);
  for (let k = -half; k < screens.length - half; k++) {
    const i = index(current + k);
    const column = columns[i];
    column.style.left = origin + k * width + "px";
    images[i].style.left = k * 100 + "%";
    images[i].setAttribute("aria-hidden", k !== 0);
  }
  draw(position, offset);
}
function draw(x, shift) {
  position = x;
  offset = shift;
  phone.style.transform = "translate3d(" + shift + "px,0,0)";
  strip.style.transform = "translate3d(" + -x * width + "px,0,0)";
  wall.style.transform = "translate3d(" + (shift - x * width) + "px,0,0)";
}
function select(i, write) {
  destination = null;
  current = index(i);
  const screen = screens[current];
  load(current);
  source.textContent = screen.name + ".swift";
  source.href = "https://github.com/Michalogene/swiftpeek/blob/main/" + screen.path + "#L" + screen.line;
  $("#map").hidden = screen.name !== "ParkingFinder";
  if (write) history.replaceState(null, "", "#peek=" + screen.name);
  position = offset = 0;
  place();
}
function stop() {
  clearTimeout(intro);
  cancelAnimationFrame(motion);
}
function move(step, automatic = false) {
  stop();
  destination = automatic ? null : current + step;
  load(current + step);
  const start = performance.now(), x = position, shift = offset;
  function tick(now) {
    const t = reduced.matches ? 1 : Math.min(1, (now - start) / (automatic ? 1600 : 360));
    if (t >= 1) {
      select(current + (automatic ? 0 : step), !automatic);
      return;
    }
    const progress = automatic ? Math.sin(Math.PI * t) ** 2 : 1 - (1 - t) ** 4;
    draw(x + (step - x) * progress, automatic && !mobile.matches ?
      width * .44 * progress : shift * (1 - progress));
    motion = requestAnimationFrame(tick);
  }
  tick(start);
}
function advance(step) {
  if (destination != null) select(destination, true);
  move(step);
}
select(current, false);
phone.tabIndex = 0;
phone.setAttribute("role", "group");
phone.setAttribute("aria-label", "Drag to preview Swift files");
source.setAttribute("aria-live", "polite");
new ResizeObserver(place).observe($(".hero"));
addEventListener("hashchange", () => {
  stop();
  if (linked() >= 0) select(linked(), false);
  else select(current, false);
});
for (const [selector, step] of [[".prev", -1], [".next", 1]]) {
  const button = $(selector);
  button.hidden = false;
  button.onclick = () => advance(step);
}
document.addEventListener("keydown", e => {
  if (e.altKey || e.ctrlKey || e.metaKey || drag || !["ArrowLeft","ArrowRight"].includes(e.key)) return;
  if (!$(".stage").contains(e.target) && (e.target !== document.body || scrollY > innerHeight / 2)) return;
  e.preventDefault();
  advance(e.key === "ArrowRight" ? 1 : -1);
});
const lens = $(".stage");
lens.onpointerdown = e => {
  if (!e.isPrimary || e.button || e.target.closest("button,a")) return;
  stop();
  destination = null;
  lens.setPointerCapture(e.pointerId);
  drag = { id: e.pointerId, start: e.clientX, x: position, shift: offset };
  load(current - 1);
  load(current + 1);
};
lens.onpointermove = e => {
  if (drag?.id !== e.pointerId) return;
  const delta = e.clientX - drag.start;
  const x = drag.x + delta / width * (mobile.matches ? -1 : 1);
  const bounded = Math.max(-3, Math.min(3, x));
  load(current + Math.sign(x) * Math.ceil(Math.abs(bounded)));
  draw(bounded, mobile.matches ? 0 : Math.max(-origin, Math.min(rightLimit, drag.shift + delta)));
};
lens.onpointercancel = () => {
  if (drag) {
    drag = null;
    select(current, false);
  }
};
lens.onlostpointercapture = e => {
  if (drag?.id !== e.pointerId) return;
  drag = null;
  move(Math.round(position));
};
if (!location.hash && !reduced.matches) {
  intro = setTimeout(async () => {
    await load(1).decode().catch(() => {});
    if (!drag && !location.hash && !scrollY && !reduced.matches && images[1].naturalWidth) move(1, true);
  }, 1250);
}

// A single model backs human taps, agent taps and edits.
let likes = 0;
const like = $("#like"), agent = $("#agent"), style = $("#style");
like.disabled = style.disabled = $("#done").disabled = false;
agent.hidden = $("#save").hidden = false;
$("#done").onchange = e => {
  $("#progress").textContent = e.target.checked ? "Completed" : "In progress";
};
like.onclick = () => {
  likes++;
  $("#count").textContent = likes === 1 ? "1 like" : likes + " likes";
};
agent.onclick = async () => {
  agent.disabled = true;
  const cursor = $("#cursor");
  cursor.hidden = false;
  if (!reduced.matches) {
    await cursor.animate([{transform:"translate(130px,140px)"},{transform:"translate(0,0)"}],
      {duration:650, easing:"ease-out"}).finished;
  }
  const from = $("#count").textContent;
  like.click();
  const label = { from, to: $("#count").textContent };
  const diff = { changed: [{ref:"e8", id:"likesLabel", label}] };
  $("#exchange").textContent = '> tap {"target":{"id":"likeButton"}}\n< ' +
    JSON.stringify({reacted:true, changed:true, diff});
  setTimeout(() => {
    cursor.hidden = true;
    agent.disabled = false;
  }, 380);
};
style.onchange = () => { $("#saved").textContent = ""; };
$("#save").onclick = () => {
  const changed = like.classList.contains("bordered") !== (style.value === ".bordered");
  like.classList.toggle("bordered", style.value === ".bordered");
  $("#saved").textContent = changed ? "Saved. The button changed. Your @State didn't." : "Saved.";
};
$(".editor pre").onkeydown = e => {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
    e.preventDefault();
    $("#save").click();
  }
};

// Counts in the accessible table are the only data source for the chart.
const versions = $(".versions");
const tiles = Array.from({length:417}, () => $("#chart").appendChild(document.createElement("i")));
function chart(column) {
  let n = 0;
  document.querySelectorAll("tbody tr").forEach((row, state) => {
    const count = Number(row.cells[column + 1].textContent);
    for (let j = 0; j < count; j++) tiles[n++].className = "state" + state;
  });
  [...versions.children].forEach((button, i) => button.setAttribute("aria-pressed", i === column));
}
versions.hidden = false;
[...versions.children].forEach((button, i) => button.onclick = () => chart(i));
chart(1);

let dismiss;
async function copy(text) {
  clearTimeout(dismiss);
  try {
    await navigator.clipboard.writeText(text);
    $("#feedback").textContent = "Copied!";
  } catch {
    window.prompt("Copy this text", text);
  }
  dismiss = setTimeout(() => { $("#feedback").textContent = ""; }, 1700);
}
$("#share").hidden = false;
$("#share").onclick = () => copy(location.href.split("#")[0] + "#peek=" + screens[current].name);
document.querySelectorAll(".command").forEach(row => {
  const button = document.createElement("button");
  const text = row.querySelector("code").textContent;
  button.setAttribute("aria-label", "Copy " + text);
  button.title = "Copy command";
  button.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="8" y="8" width="13" height="13" rx="2"/><path d="M15 5V3H3v12h2"/></svg>';
  button.onclick = () => copy(text);
  row.append(button);
});
