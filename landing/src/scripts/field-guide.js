// Field guide behaviour: plate marks, reveal on scroll, the speed ruler and the theme swatches.

document.documentElement.classList.add("js");

const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
const moving = () => !motion.matches;

// Reveal entries as they come into view.

const revealed = new IntersectionObserver(
  (entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      entry.target.classList.add("is-visible");
      revealed.unobserve(entry.target);
    }
  },
  { rootMargin: "0px 0px -10% 0px", threshold: 0.1 },
);

document.querySelectorAll("[data-reveal]").forEach((element) => revealed.observe(element));

// Plate I: a mark and its line in the key light up together.

const marks = [...document.querySelectorAll("[data-mark]")];
const keys = [...document.querySelectorAll("[data-key]")];

function highlight(index) {
  marks.forEach((mark, i) => mark.classList.toggle("is-active", i === index));
  keys.forEach((key, i) => key.classList.toggle("is-active", i === index));
}

marks.forEach((mark, index) => {
  mark.addEventListener("mouseenter", () => highlight(index));
  mark.addEventListener("focus", () => highlight(index));
  mark.addEventListener("click", () => highlight(index));
  mark.addEventListener("mouseleave", () => highlight(-1));
  mark.addEventListener("blur", () => highlight(-1));
});

keys.forEach((key, index) => {
  key.addEventListener("mouseenter", () => highlight(index));
  key.addEventListener("mouseleave", () => highlight(-1));
});

// The ruler: both tracks draw from zero in real time and stop at their measured times.

const race = document.querySelector("[data-race]");
const lanes = [...race.querySelectorAll("[data-lane]")].map((lane) => ({
  lane,
  ms: Number(lane.dataset.ms),
  time: lane.querySelector("[data-time]"),
  bird: lane.querySelector("[data-bird]"),
}));
const longest = Math.max(...lanes.map((lane) => lane.ms));

// A label flips to the left of its mark when it would run off the ruler.
function placeLabels() {
  for (const { lane, bird } of lanes) {
    const track = lane.getBoundingClientRect();
    const mark = bird.getBoundingClientRect().left - 14;
    bird.classList.toggle("is-far", mark - track.left > track.width - 170);
  }
}

function show(t) {
  for (const { lane, ms, time } of lanes) {
    const shown = Math.min(t, ms);
    lane.style.setProperty("--p", (shown / ms).toFixed(4));
    time.textContent = `${(shown / 1000).toFixed(2)} s`;
  }
  placeLabels();
}

let frame = 0;

function run() {
  cancelAnimationFrame(frame);

  if (!moving()) {
    show(longest);
    return;
  }

  const start = performance.now();

  const step = (now) => {
    const t = now - start;
    show(t);
    if (t < longest) frame = requestAnimationFrame(step);
  };

  show(0);
  frame = requestAnimationFrame(step);
}

placeLabels();
window.addEventListener("resize", placeLabels);

new IntersectionObserver(
  (entries, observer) => {
    if (!entries.some((entry) => entry.isIntersecting)) return;
    observer.disconnect();
    run();
  },
  { threshold: 0.5 },
).observe(race.querySelector(".ruler"));

race.querySelector("[data-again]").addEventListener("click", run);

// Plumage: each swatch swaps the plate and its caption.

const picker = document.querySelector("[data-picker]");
const stage = document.querySelector("[data-theme-stage] img");
const caption = document.querySelector("[data-theme-caption]");

picker.addEventListener("change", (event) => {
  const input = event.target;
  const next = new Image();
  next.sizes = stage.sizes;
  next.srcset = input.dataset.srcset;

  stage.classList.add("is-swapping");

  const swap = () => {
    stage.srcset = input.dataset.srcset;
    stage.alt = `Request Eagle in the ${input.value} theme.`;
    caption.textContent = input.value;
    stage.classList.remove("is-swapping");
  };

  next.decode().then(swap, swap);
});
