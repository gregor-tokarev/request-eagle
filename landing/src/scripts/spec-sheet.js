// Spec sheet behaviour: the hero counter races Postman, and the theme strip swaps the capture.

const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
const moving = () => !motion.matches;

// Hero race: the big number counts up to 0.36 and stops; the bars run on until Postman answers.

const race = document.querySelector("[data-race]");
const big = race.querySelector("[data-big]");
const lanes = [...race.querySelectorAll("[data-lane]")].map((lane) => ({
  lane,
  ms: Number(lane.dataset.ms),
  time: lane.querySelector("[data-time]"),
}));
const eagle = lanes[0].ms;
const longest = Math.max(...lanes.map((lane) => lane.ms));

function show(t) {
  big.textContent = (Math.min(t, eagle) / 1000).toFixed(2);

  for (const { lane, ms, time } of lanes) {
    const shown = Math.min(t, ms);
    lane.style.setProperty("--p", (shown / ms).toFixed(4));
    time.textContent = `${(shown / 1000).toFixed(2)} s`;
  }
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

// The hero is on screen at load, so the race starts after the first paint settles.
if (document.readyState === "complete") setTimeout(run, 300);
else window.addEventListener("load", () => setTimeout(run, 300), { once: true });

race.querySelector("[data-again]").addEventListener("click", run);

// Theme strip

const picker = document.querySelector("[data-picker]");
const stage = document.querySelector("[data-theme-stage] img");

picker.addEventListener("change", (event) => {
  const input = event.target;
  const next = new Image();
  next.sizes = stage.sizes;
  next.srcset = input.dataset.srcset;

  const swap = () => {
    stage.classList.add("is-swapping");
    stage.srcset = input.dataset.srcset;
    stage.alt = `Request Eagle in the ${input.value} theme.`;
    // Two frames later the capture wipes in from the left.
    requestAnimationFrame(() => requestAnimationFrame(() => stage.classList.remove("is-swapping")));
  };

  next.decode().then(swap, swap);
});
