const menu = document.querySelector(".menu");
const links = document.querySelector("#sections");

function toggleMenu(open) {
  menu.setAttribute("aria-expanded", String(open));
  links.classList.toggle("open", open);
}

menu.addEventListener("click", () => toggleMenu(!links.classList.contains("open")));
document.addEventListener("click", event => {
  if (!menu.contains(event.target)) toggleMenu(false);
});
document.addEventListener("keydown", event => {
  if (event.key !== "Escape") return;
  if (links.classList.contains("open")) {
    toggleMenu(false);
    menu.focus();
  }
});

const picker = document.querySelector(".picker");
const screenshot = document.querySelector(".window img");
const dialog = document.querySelector(".showcase dialog");
picker.addEventListener("change", ({target}) => {
  screenshot.srcset = target.dataset.srcset;
  screenshot.alt = `Request Eagle in ${target.value}, showing a GET request and a 200 OK response.`;
  picker.querySelector("output").value = target.value;
});
document.querySelector(".window").addEventListener("click", () => {
  const image = screenshot.cloneNode();
  image.sizes = "(max-width: 850px) 1080px, 100vw";
  dialog.querySelector(".pan").replaceChildren(image);
  dialog.showModal();
});
dialog.addEventListener("click", () => dialog.close());


// Animate both bars on the same clock, stopping each at its measured time.
const replay = document.querySelector(".replay");
const lanes = [...document.querySelectorAll(".lane")].map(lane => ({
  fill: lane.querySelector(".track div"),
  time: lane.querySelector("span"),
  duration: Number(lane.dataset.ms),
}));
let frame;
const reduced = matchMedia("(prefers-reduced-motion: reduce)");
function draw(elapsed) {
  for (const {fill, time, duration} of lanes) {
    const value = Math.min(elapsed, duration);
    fill.style.transform = `scaleX(${value / duration})`;
    time.textContent = (value / 1000).toFixed(2) + " s";
  }
}
function reset() {
  cancelAnimationFrame(frame);
  replay.hidden = reduced.matches;
  draw(Infinity);
}
reset();
reduced.addEventListener("change", reset);
replay.addEventListener("click", () => {
  cancelAnimationFrame(frame);
  const start = performance.now();
  function tick(now) {
    const elapsed = Math.max(now - start, 0);
    draw(elapsed);
    if (lanes.some(lane => elapsed < lane.duration)) frame = requestAnimationFrame(tick);
  }
  frame = requestAnimationFrame(tick);
});
