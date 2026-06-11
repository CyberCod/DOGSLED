const MIN_SIDE = 180;
const MIN_CENTER = 280;

export function initSplitters() {
  const layout = document.querySelector<HTMLElement>(".layout")!;
  const left = document.getElementById("panel-left")!;
  const right = document.getElementById("panel-right")!;
  const center = document.querySelector<HTMLElement>(".editor-panel")!;
  const splitLeft = document.getElementById("split-left")!;
  const splitRight = document.getElementById("split-right")!;

  let leftW = 300;
  let rightW = 300;

  function apply() {
    const total = layout.clientWidth - splitLeft.offsetWidth - splitRight.offsetWidth;
    const maxSide = Math.max(MIN_SIDE, (total - MIN_CENTER) / 2);
    leftW = Math.min(Math.max(leftW, MIN_SIDE), maxSide);
    rightW = Math.min(Math.max(rightW, MIN_SIDE), maxSide);
    left.style.width = `${leftW}px`;
    right.style.width = `${rightW}px`;
    center.style.flex = "1";
    window.dispatchEvent(new Event("dogsled-layout-resize"));
  }

  function drag(split: "left" | "right", startX: number) {
    const startLeft = leftW;
    const startRight = rightW;
    const onMove = (e: MouseEvent) => {
      const dx = e.clientX - startX;
      if (split === "left") {
        leftW = startLeft + dx;
      } else {
        rightW = startRight - dx;
      }
      apply();
    };
    const onUp = () => {
      document.removeEventListener("mousemove", onMove);
      document.removeEventListener("mouseup", onUp);
    };
    document.addEventListener("mousemove", onMove);
    document.addEventListener("mouseup", onUp);
  }

  splitLeft.addEventListener("mousedown", (e) => drag("left", e.clientX));
  splitRight.addEventListener("mousedown", (e) => drag("right", e.clientX));
  window.addEventListener("resize", apply);
  apply();
}
