// Each setup step is a different cross-section of a voiceprint. Draw its folded
// contours back to front so the small bundled artwork stays sharp at any size.
const voiceprint = (() => {
  const scenes = [
    { lobes: 3, tilt: .68, turn: -.60, ripple: .21, hue: 359, spread: -94 },
    { lobes: 2, tilt: .87, turn: .48, ripple: .16, hue: 270, spread: -60 },
    { lobes: 4, tilt: .66, turn: -.78, ripple: .13, hue: 23, spread: -69 },
    { lobes: 5, tilt: .39, turn: -.45, ripple: .18, hue: 188, spread: 64 },
    { lobes: 3, tilt: .50, turn: .85, ripple: .09, hue: 43, spread: -61 },
  ];
  const tau = 2 * Math.PI;
  let canvas, scene;
  const observer = new ResizeObserver(draw);

  function draw() {
    if (!canvas) return;
    const width = canvas.clientWidth, height = canvas.clientHeight;
    if (!width || !height) return;
    const density = Math.min(window.devicePixelRatio || 1, 2);
    const pxWidth = Math.round(width * density), pxHeight = Math.round(height * density);
    if (canvas.width === pxWidth && canvas.height === pxHeight) return;
    canvas.width = pxWidth;
    canvas.height = pxHeight;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const scale = Math.min(width * .365, height * .39);
    ctx.setTransform(density * scale, 0, 0, density * scale,
      canvas.width / 2, canvas.height / 2);
    const { lobes, tilt, turn, ripple, hue, spread } = scene;
    const ct = Math.cos(tilt), st = Math.sin(tilt);
    const cr = Math.cos(turn), sr = Math.sin(turn);
    const bands = 216, sides = 56;
    const rings = [];
    for (let i = 0; i < bands; i++) {
      const u = tau * i / bands;
      const cu = Math.cos(u), su = Math.sin(u);
      const radius = .78 + ripple * Math.sin(lobes * u + .5);
      const lift = .31 * Math.cos(lobes * u + .1);
      const thick = .33 + .085 * Math.cos(2 * u - .8);
      const ring = [];
      for (let j = 0; j < sides; j++) {
        const v = tau * j / sides;
        const r = radius + thick * Math.cos(v);
        const z = lift + .38 * Math.sin(v) + .11 * Math.cos(v);
        const x = r * cu, y = r * su * ct - z * st;
        ring.push([x * cr - y * sr, x * sr + y * cr, r * su * st + z * ct]);
      }
      rings.push(ring);
    }

    // Shade only the visible surface. The repeating bright edge and darker
    // valley on each fold give the ring its fine engraved texture.
    const facets = [];
    for (let i = 0; i < bands; i++) {
      const ring = rings[i], next = rings[(i + 1) % bands];
      const ridge = [12, -8, -3][i % 3];
      for (let j = 0; j < sides; j++) {
        const k = (j + 1) % sides;
        const a = ring[j], b = next[j], c = next[k], d = ring[k];
        const ux = b[0] - a[0], uy = b[1] - a[1], uz = b[2] - a[2];
        const vx = d[0] - a[0], vy = d[1] - a[1], vz = d[2] - a[2];
        const nz = ux * vy - uy * vx;
        if (nz <= 0) continue;
        const nx = uy * vz - uz * vy, ny = uz * vx - ux * vz;
        const length = Math.hypot(nx, ny, nz);
        const diffuse = Math.max(0, (-.55 * nx - .70 * ny + .45 * nz) / length);
        const sheen = Math.pow(Math.max(0, (-.33 * nx - .41 * ny + .85 * nz) / length), 9);
        const blend = Math.max(0, Math.min(1, .46 + a[0] * .48 + a[1] * .18));
        const h = hue + spread * blend + 16 * diffuse;
        const light = Math.min(95, 23 + 33 * diffuse + 21 * sheen + ridge);
        facets.push({ a, b, c, d, depth: (a[2] + c[2]) / 2,
          color: `hsl(${h} 84% ${light}%)` });
      }
    }
    facets.sort((a, b) => a.depth - b.depth);
    ctx.lineWidth = .0045;
    ctx.lineJoin = "round";
    for (const { a, b, c, d, color } of facets) {
      ctx.beginPath();
      ctx.moveTo(a[0], a[1]);
      ctx.lineTo(b[0], b[1]);
      ctx.lineTo(c[0], c[1]);
      ctx.lineTo(d[0], d[1]);
      ctx.closePath();
      ctx.fillStyle = ctx.strokeStyle = color;
      ctx.fill();
      ctx.stroke();
    }
  }

  return (container, step) => {
    if (!container) {
      observer.disconnect();
      canvas = scene = undefined;
      return;
    }
    const next = scenes[step];
    if (scene === next && canvas) {
      container.replaceChildren(canvas);
      return;
    }
    observer.disconnect();
    canvas = container.querySelector("canvas");
    canvas.width = 0;
    scene = next;
    observer.observe(canvas);
  };
})();
