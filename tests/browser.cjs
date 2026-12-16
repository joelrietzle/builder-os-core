// Optional browser integration test. First generate planner.html as shown in README.
const assert = require("node:assert/strict");
const { pathToFileURL } = require("node:url");
const { chromium } = require("playwright");
(async () => {
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage({
      viewport: { width: 1240, height: 940 },
    });
    const errors = [];
    page.on("pageerror", (e) => {
      errors.push(e.message);
      console.error(e.message);
    });
    page.on("request", (r) => {
      if (!r.url().startsWith("file:")) errors.push(r.url());
    });
    page.setDefaultTimeout(2500);
    await page.goto(pathToFileURL("planner.html").href);
    assert.deepEqual(errors, []);
    const text = (s) => page.locator(s).innerText();
    assert.equal(await text("#floor"), "19,722.50 SEK");
    if (process.env.CAPTURE)
      await page.screenshot({ path: "docs/planner.png", fullPage: true });
    const checks = await page.evaluate(() => {
      const result = [];
      for (const length of ["5000", "4000"]) {
        const select = (name, value) => {
          const s = document.getElementById(name);
          s.value = value;
          s.dispatchEvent(new Event("change"));
        };
        select("size", length);
        for (const floor of ["A", "B"])
          for (const shade of ["white", "linen"]) {
            document.querySelector(`[data-floor=${floor}]`).click();
            document.querySelector(`[data-shade=${shade}]`).click();
            for (const option of document.querySelectorAll(
              "#incident option",
            )) {
              select("incident", option.value);
              result.push([
                option.value,
                document.getElementById("status").className,
                document.querySelectorAll(".step").length,
                document.getElementById("floor").textContent,
                document.getElementById("wall").textContent,
              ]);
            }
          }
      }
      return result;
    });
    assert.equal(checks.length, 40);
    for (const [incident, status, steps, floor, wall] of checks) {
      assert.equal(incident === "no_receiver", status.includes("blocked"));
      assert.equal(steps === 0, incident === "no_receiver");
      assert.ok(
        [floor, wall].every((x) => x.endsWith(" SEK") && !x.includes("NaN")),
      );
    }
    assert.equal(new Set(checks.map((r) => r[3])).size, 4);
    assert.equal(new Set(checks.map((r) => r[4])).size, 4);
    await page.selectOption("#incident", "late_floor");
    await page.selectOption("#size", "5000");
    assert.match(await text("#status"), /late/i);
    await page.click("#view");
    assert.equal(await text("#view"), "View finishes");
    for (const width of [390, 820, 1024, 1240]) {
      await page.setViewportSize({ width, height: 850 });
      assert.ok(
        await page.evaluate(
          () => document.documentElement.scrollWidth <= innerWidth,
        ),
        "layout overflow " + width,
      );
    }
    assert.deepEqual(errors, []);
    console.log(
      "PASS 40 scenarios, 4 viewport widths and no external requests",
    );
  } finally {
    await browser.close();
  }
})();
