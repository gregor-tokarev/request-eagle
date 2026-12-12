// Departure board behaviour: split-flap cells, the gate monitor clock, the launch race and the theme picker.

const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
const moving = () => !motion.matches;

const alphabet = " ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.-·";

// Every cell cycles through the alphabet a few times, left to right, before it lands on its character.
function flapTo(board, text, { from = null, delay = 0 } = {}) {
  const cells = [...board.querySelectorAll(".flap > span")];
  const target = [...text.toUpperCase().padEnd(cells.length, " ")].slice(0, cells.length);

  board.dataset.flap = target.join("");

  if (!moving()) {
    cells.forEach((cell, index) => (cell.textContent = target[index]));
    return;
  }

  cells.forEach((cell, index) => {
    const goal = target[index];
    if (from === null && cell.textContent === goal) return;

    let steps = 4 + Math.floor(Math.random() * 6) + Math.floor(index / 2);

    if (from !== null) cell.textContent = from;

    const tick = () => {
      steps -= 1;
      cell.classList.remove("is-flipping");
      void cell.offsetWidth;
      cell.classList.add("is-flipping");
      cell.textContent = steps <= 0 ? goal : alphabet[Math.floor(Math.random() * alphabet.length)];
      if (steps > 0) setTimeout(tick, 55 + Math.random() * 25);
    };

    setTimeout(tick, delay + index * 28);
  });
}

// The hero board shuffles in once, when the page opens.
document.querySelectorAll(".board--hero .board__row").forEach((row, index) => {
  flapTo(row, row.dataset.flap, { from: " ", delay: 200 + index * 260 });
});

// The navigation sign casts a shadow once the page moves under it.
const sign = document.querySelector("[data-sign]");
const followScroll = () => sign.classList.toggle("is-scrolled", window.scrollY > 8);
window.addEventListener("scroll", followScroll, { passive: true });
followScroll();

// The gate monitor shows the visitor's local time.
const clock = document.querySelector("[data-clock]");
const showTime = () => {
  clock.textContent = new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
};
showTime();
setInterval(showTime, 15000);

// Launch race: both rows board together and each turns Ready at its measured time.

const race = document.querySelector("[data-race]");
const lanes = [...race.querySelectorAll("[data-lane]")].map((lane) => ({
  ms: Number(lane.dataset.ms),
  time: lane.querySelector("[data-time]"),
  status: lane.querySelector("[data-status]"),
}));
const elapsed = race.querySelector("[data-elapsed]");
const longest = Math.max(...lanes.map((lane) => lane.ms));

const seconds = (ms) => `${(ms / 1000).toFixed(2)} s`;

function setStatus(lane, state, label) {
  lane.status.className = `status is-${state}`;
  lane.status.textContent = label;
}

function finish() {
  for (const lane of lanes) {
    lane.time.textContent = seconds(lane.ms);
    setStatus(lane, "ready", "Ready");
  }
  elapsed.textContent = `T+${(longest / 1000).toFixed(3)} s`;
}

let frame = 0;

function run() {
  cancelAnimationFrame(frame);

  if (!moving()) {
    finish();
    return;
  }

  const start = performance.now();

  const step = (now) => {
    const t = now - start;

    for (const lane of lanes) {
      if (t >= lane.ms) {
        lane.time.textContent = seconds(lane.ms);
        if (!lane.status.classList.contains("is-ready")) setStatus(lane, "ready", "Ready");
      } else {
        lane.time.textContent = seconds(t);
        // Anything still loading after a second is announced as delayed.
        if (t > 1000) {
          if (!lane.status.classList.contains("is-delayed")) setStatus(lane, "delayed", "Delayed");
        } else if (!lane.status.classList.contains("is-boarding")) {
          setStatus(lane, "boarding", "Boarding");
        }
      }
    }

    elapsed.textContent = `T+${(Math.min(t, longest) / 1000).toFixed(3)} s`;

    if (t < longest) frame = requestAnimationFrame(step);
  };

  frame = requestAnimationFrame(step);
}

new IntersectionObserver(
  (entries, observer) => {
    if (!entries.some((entry) => entry.isIntersecting)) return;
    observer.disconnect();
    run();
  },
  { threshold: 0.45 },
).observe(race.querySelector(".timetable"));

race.querySelector("[data-again]").addEventListener("click", run);

// Theme picker: the board flips to the destination and the capture swaps.

const picker = document.querySelector("[data-picker]");
const stage = document.querySelector("[data-theme-stage] img");
const themeBoard = document.querySelector("[data-theme-board]");

picker.addEventListener("change", (event) => {
  const input = event.target;

  flapTo(themeBoard, input.value);

  const next = new Image();
  next.sizes = stage.sizes;
  next.srcset = input.dataset.srcset;

  stage.classList.add("is-swapping");

  const show = () => {
    stage.srcset = input.dataset.srcset;
    stage.alt = `Request Eagle in the ${input.value} theme.`;
    stage.classList.remove("is-swapping");
  };

  next.decode().then(show, show);
});
