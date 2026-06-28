(() => {
  "use strict";

  const root = document.querySelector(".shell");
  const visualRoot = document.documentElement;
  const canvas = document.querySelector(".neural-particles");
  const cursorVortex = document.querySelector(".cursor-vortex");
  const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  // ===== Mobile nav toggle =====
  const navToggle = document.querySelector(".nav-toggle");
  const navLinks = document.querySelector(".nav-links");
  if (navToggle && navLinks) {
    navToggle.addEventListener("click", () => {
      const open = navLinks.classList.toggle("is-open");
      navToggle.setAttribute("aria-expanded", String(open));
      navToggle.textContent = open ? "✕" : "☰";
    });
    // Close on link click
    navLinks.addEventListener("click", (e) => {
      if (e.target.tagName === "A") {
        navLinks.classList.remove("is-open");
        navToggle.setAttribute("aria-expanded", "false");
        navToggle.textContent = "☰";
      }
    });
  }

  // ===== Pointer state =====
  const pointer = {
    active: true,
    x: window.innerWidth / 2,
    y: window.innerHeight / 2,
    vx: 0,
    vy: 0,
  };

  // ===== Page visibility tracking =====
  let pageVisible = true;
  document.addEventListener("visibilitychange", () => {
    pageVisible = !document.hidden;
  });

  // ===== Mouse tilt: cache DOM queries =====
  const tiltTargets = document.querySelectorAll(
    ".hero-content, .neural-stage, .section-head, .agent-copy, .neural-router, .agent-deck, .observatory, .scene-map"
  );

  if (root && !reduceMotion) {
    visualRoot.style.setProperty("--cursor-x", `${pointer.x}px`);
    visualRoot.style.setProperty("--cursor-y", `${pointer.y}px`);
    visualRoot.style.setProperty("--cursor-opacity", "0.92");

    window.addEventListener("pointermove", (event) => {
      pointer.active = true;
      pointer.vx = event.clientX - pointer.x;
      pointer.vy = event.clientY - pointer.y;
      pointer.x = event.clientX;
      pointer.y = event.clientY;

      const xPct = `${(event.clientX / window.innerWidth) * 100}%`;
      const yPct = `${(event.clientY / window.innerHeight) * 100}%`;
      const tiltY = ((event.clientX / window.innerWidth) - 0.5) * 8;
      const tiltX = ((event.clientY / window.innerHeight) - 0.5) * -6;

      visualRoot.style.setProperty("--mouse-x", xPct);
      visualRoot.style.setProperty("--mouse-y", yPct);
      visualRoot.style.setProperty("--cursor-x", `${event.clientX}px`);
      visualRoot.style.setProperty("--cursor-y", `${event.clientY}px`);
      visualRoot.style.setProperty("--cursor-opacity", "1");

      const tiltXVal = `${tiltX.toFixed(2)}deg`;
      const tiltYVal = `${tiltY.toFixed(2)}deg`;
      for (let i = 0; i < tiltTargets.length; i++) {
        tiltTargets[i].style.setProperty("--tilt-x", tiltXVal);
        tiltTargets[i].style.setProperty("--tilt-y", tiltYVal);
      }
    });

    window.addEventListener("pointerleave", () => {
      pointer.active = false;
      visualRoot.style.setProperty("--cursor-opacity", "0");
    });

    window.addEventListener("pointerenter", () => {
      pointer.active = true;
      visualRoot.style.setProperty("--cursor-opacity", "1");
    });
  }

  // ===== Scroll reveal with directional entry =====
  const revealMap = [
    // [selector, direction]
    { sel: ".neural-section .section-head", dir: "up" },
    { sel: ".neural-router",               dir: "scale" },
    { sel: ".agent-copy",                  dir: "left" },
    { sel: ".ops-section .section-head",   dir: "right" },
    { sel: ".observatory",                 dir: "up" },
    { sel: ".scene-section .section-head", dir: "up" },
    { sel: ".scene-map article:nth-child(1)", dir: "left" },
    { sel: ".scene-map article:nth-child(2)", dir: "up" },
    { sel: ".scene-map article:nth-child(3)", dir: "right" },
    { sel: ".final-cta",                   dir: "scale" },
  ];

  if ("IntersectionObserver" in window && !reduceMotion) {
    const revealObserver = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            entry.target.classList.add("is-visible");
            revealObserver.unobserve(entry.target);
          }
        });
      },
      { rootMargin: "0px 0px -10% 0px", threshold: 0.1 }
    );

    revealMap.forEach(({ sel, dir }) => {
      const el = document.querySelector(sel);
      if (el) {
        el.classList.add("reveal-item", `reveal-${dir}`);
        revealObserver.observe(el);
      }
    });

    // Chart line: trigger drawing only when scrolled into view
    const holoLine = document.querySelector(".holo-line");
    const holoArea = document.querySelector(".holo-area");
    const chartContainer = document.querySelector(".holo-chart");

    if (chartContainer && (holoLine || holoArea)) {
      const chartObserver = new IntersectionObserver(
        (entries) => {
          entries.forEach((entry) => {
            if (entry.isIntersecting) {
              if (holoLine) holoLine.classList.add("is-drawing");
              if (holoArea) holoArea.classList.add("is-drawing");
              chartObserver.unobserve(entry.target);
            }
          });
        },
        { threshold: 0.3 }
      );
      chartObserver.observe(chartContainer);
    }
  }

  // ===== Hero wheel animation =====
  const heroStage = document.querySelector(".neural-stage");
  const heroCards = heroStage ? Array.from(heroStage.querySelectorAll(".agent-card")) : [];

  if (heroStage && heroCards.length && !reduceMotion) {
    let heroWheelFrame = 0;

    const animateHeroWheel = (time) => {
      if (pageVisible && window.innerWidth > 720) {
        const speed = (Math.PI * 2) / 18000;
        const stageW = heroStage.offsetWidth;
        const stageH = heroStage.offsetHeight;
        const radiusX = Math.min(260, stageW * 0.42);
        const radiusY = Math.min(200, stageH * 0.34);

        for (let index = 0; index < heroCards.length; index++) {
          const card = heroCards[index];
          const angle = index * ((Math.PI * 2) / heroCards.length) + time * speed;
          const x = Math.cos(angle) * radiusX;
          const y = Math.sin(angle) * radiusY;
          const depth = (Math.cos(angle) + 1) / 2;
          const scale = 0.94 + depth * 0.1;
          const opacity = 0.86 + depth * 0.14;
          const tilt = Math.sin(angle) * -3;
          const spokeAngle = angle * (180 / Math.PI) + 90;
          const spokeLength = Math.sqrt(x * x + y * y) * 0.68;

          card.style.setProperty("--hero-wheel-x", `${x.toFixed(1)}px`);
          card.style.setProperty("--hero-wheel-y", `${y.toFixed(1)}px`);
          card.style.setProperty("--hero-wheel-scale", scale.toFixed(3));
          card.style.setProperty("--hero-wheel-opacity", opacity.toFixed(3));
          card.style.setProperty("--hero-wheel-z", String(Math.round(80 + depth * 20)));
          card.style.setProperty("--hero-card-tilt", `${tilt.toFixed(1)}deg`);
          card.style.setProperty("--hero-spoke-angle", `${spokeAngle.toFixed(1)}deg`);
          card.style.setProperty("--hero-spoke-length", `${spokeLength.toFixed(1)}px`);
        }
      }
      heroWheelFrame = requestAnimationFrame(animateHeroWheel);
    };

    heroWheelFrame = requestAnimationFrame(animateHeroWheel);
    window.addEventListener("pagehide", () => cancelAnimationFrame(heroWheelFrame));
  }

  // ===== Route nodes orbit (section 2) =====
  const routerCore = document.querySelector(".router-core");
  const routeNodes = routerCore
    ? Array.from(routerCore.parentElement.querySelectorAll(".route-node"))
    : [];

  if (routerCore && routeNodes.length && !reduceMotion) {
    let routeFrame = 0;

    const animateRouteNodes = (time) => {
      if (pageVisible && window.innerWidth > 1180) {
        const coreRect = routerCore.getBoundingClientRect();
        const routerRect = routerCore.parentElement.getBoundingClientRect();
        // Orbit center relative to .neural-router
        const cx = coreRect.left + coreRect.width / 2 - routerRect.left;
        const cy = coreRect.top + coreRect.height / 2 - routerRect.top;
        const radiusX = coreRect.width * 0.38;
        const radiusY = coreRect.height * 0.38;
        const speed = (Math.PI * 2) / 28000;

        for (let i = 0; i < routeNodes.length; i++) {
          const node = routeNodes[i];
          const angle = i * ((Math.PI * 2) / routeNodes.length) + time * speed;
          const x = Math.cos(angle) * radiusX;
          const y = Math.sin(angle) * radiusY;
          const depth = (Math.sin(angle) + 1) / 2;
          const scale = 0.9 + depth * 0.15;
          const opacity = 0.7 + depth * 0.3;
          const spokeAngle = angle * (180 / Math.PI) + 90;
          const spokeLength = Math.sqrt(x * x + y * y) * 0.55;

          // Position relative to router center within .neural-router
          node.style.top = `${cy}px`;
          node.style.left = `${cx}px`;
          node.style.setProperty("--rn-x", `${x.toFixed(1)}px`);
          node.style.setProperty("--rn-y", `${y.toFixed(1)}px`);
          node.style.setProperty("--rn-scale", scale.toFixed(3));
          node.style.setProperty("--rn-opacity", opacity.toFixed(3));
          node.style.setProperty("--rn-z", String(Math.round(5 + depth * 10)));
          node.style.setProperty("--rn-spoke", `${spokeLength.toFixed(1)}px`);
          node.style.setProperty("--rn-spoke-angle", `${spokeAngle.toFixed(1)}deg`);

          // Glow brighter when in front
          if (depth > 0.7) {
            node.style.borderColor = "rgba(69, 242, 168, 0.7)";
            node.style.boxShadow = `0 0 38px rgba(69, 242, 168, 0.6), 0 0 64px rgba(105, 233, 255, 0.3)`;
          } else {
            node.style.borderColor = "rgba(105, 233, 255, 0.36)";
            node.style.boxShadow = "0 0 30px rgba(105, 233, 255, 0.18)";
          }
        }
      }
      routeFrame = requestAnimationFrame(animateRouteNodes);
    };

    routeFrame = requestAnimationFrame(animateRouteNodes);
    window.addEventListener("pagehide", () => cancelAnimationFrame(routeFrame));
  }

  // ===== Agent deck ferris wheel =====
  const agentDeck = document.querySelector(".agent-deck");
  const agentSeats = agentDeck ? Array.from(agentDeck.querySelectorAll("article")) : [];

  if (agentDeck && agentSeats.length && !reduceMotion) {
    let wheelFrame = 0;

    const animateWheel = (time) => {
      if (pageVisible && window.innerWidth > 720) {
        const bounds = agentDeck.getBoundingClientRect();
        const radiusX = Math.min(292, Math.max(230, bounds.width * 0.38));
        const radiusY = Math.min(236, Math.max(190, bounds.height * 0.34));
        const speed = (Math.PI * 2) / 42000;

        for (let index = 0; index < agentSeats.length; index++) {
          const seat = agentSeats[index];
          const angle = -Math.PI / 2 + index * ((Math.PI * 2) / agentSeats.length) + time * speed;
          const x = Math.cos(angle) * radiusX;
          const y = Math.sin(angle) * radiusY;
          const depth = (Math.sin(angle) + 1) / 2;
          const scale = 0.88 + depth * 0.16;
          const opacity = 0.72 + depth * 0.28;
          const z = -90 + depth * 180;
          const seatTiltY = Math.cos(angle) * -8;
          const seatTiltX = (0.5 - depth) * 5;
          const saturate = 0.85 + depth * 0.42;
          const spokeAngle = angle * (180 / Math.PI) + 90;
          const spokeLength = Math.sqrt(x * x + y * y) * 0.72;

          seat.style.setProperty("--wheel-x", `${x.toFixed(1)}px`);
          seat.style.setProperty("--wheel-y", `${y.toFixed(1)}px`);
          seat.style.setProperty("--wheel-depth", `${z.toFixed(1)}px`);
          seat.style.setProperty("--wheel-scale", scale.toFixed(3));
          seat.style.setProperty("--wheel-opacity", opacity.toFixed(3));
          seat.style.setProperty("--wheel-z", String(Math.round(10 + depth * 20)));
          seat.style.setProperty("--wheel-depth-alpha", (0.08 + depth * 0.24).toFixed(3));
          seat.style.setProperty("--wheel-saturate", saturate.toFixed(3));
          seat.style.setProperty("--seat-tilt-x", `${seatTiltX.toFixed(1)}deg`);
          seat.style.setProperty("--seat-tilt-y", `${seatTiltY.toFixed(1)}deg`);
          seat.style.setProperty("--spoke-angle", `${spokeAngle.toFixed(1)}deg`);
          seat.style.setProperty("--spoke-length", `${spokeLength.toFixed(1)}px`);
        }
      }
      wheelFrame = requestAnimationFrame(animateWheel);
    };

    wheelFrame = requestAnimationFrame(animateWheel);
    window.addEventListener("pagehide", () => cancelAnimationFrame(wheelFrame));
  }

  // ===== Canvas particle network =====
  if (canvas && !reduceMotion) {
    const ctx = canvas.getContext("2d");
    const points = [];
    const sparks = [];
    let width = 0;
    let height = 0;
    let animationFrame = 0;

    const createPoints = () => {
      points.length = 0;
      const count = Math.min(92, Math.max(34, Math.floor(window.innerWidth / 18)));

      for (let i = 0; i < count; i++) {
        points.push({
          x: Math.random() * width,
          y: Math.random() * height,
          ox: 0,
          oy: 0,
          vx: (Math.random() - 0.5) * 0.28,
          vy: (Math.random() - 0.5) * 0.28,
          r: Math.random() * 1.7 + 0.6,
          pulse: Math.random() * Math.PI * 2,
        });
      }
    };

    const resize = () => {
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      width = window.innerWidth;
      height = window.innerHeight;
      canvas.width = Math.floor(width * dpr);
      canvas.height = Math.floor(height * dpr);
      canvas.style.width = `${width}px`;
      canvas.style.height = `${height}px`;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      createPoints();
    };

    const pushSpark = () => {
      if (!pointer.active) return;
      const speed = Math.min(12, Math.hypot(pointer.vx, pointer.vy));
      const amount = speed > 4 ? 3 : 1;

      for (let i = 0; i < amount; i++) {
        const angle = Math.random() * Math.PI * 2;
        const radius = Math.random() * 18;
        sparks.push({
          x: pointer.x + Math.cos(angle) * radius,
          y: pointer.y + Math.sin(angle) * radius,
          vx: Math.cos(angle) * (0.4 + Math.random() * 0.8) - pointer.vx * 0.035,
          vy: Math.sin(angle) * (0.4 + Math.random() * 0.8) - pointer.vy * 0.035,
          life: 34 + Math.random() * 22,
          maxLife: 56,
        });
      }

      if (sparks.length > 180) {
        sparks.splice(0, sparks.length - 180);
      }
    };

    const drawPointerField = () => {
      if (!pointer.active) return;

      const gradient = ctx.createRadialGradient(pointer.x, pointer.y, 0, pointer.x, pointer.y, 150);
      gradient.addColorStop(0, "rgba(105, 233, 255, 0.22)");
      gradient.addColorStop(0.34, "rgba(69, 242, 168, 0.1)");
      gradient.addColorStop(1, "rgba(105, 233, 255, 0)");

      ctx.fillStyle = gradient;
      ctx.beginPath();
      ctx.arc(pointer.x, pointer.y, 150, 0, Math.PI * 2);
      ctx.fill();

      const spin = performance.now() * 0.0015;
      ctx.strokeStyle = "rgba(105, 233, 255, 0.32)";
      ctx.lineWidth = 1;

      for (let i = 0; i < 3; i++) {
        ctx.beginPath();
        ctx.ellipse(
          pointer.x,
          pointer.y,
          42 + i * 24,
          18 + i * 12,
          spin + i * 0.9,
          0,
          Math.PI * 1.65
        );
        ctx.stroke();
      }
    };

    const draw = () => {
      // Skip rendering when page not visible
      if (!pageVisible) {
        animationFrame = requestAnimationFrame(draw);
        return;
      }

      ctx.clearRect(0, 0, width, height);
      pushSpark();
      drawPointerField();

      const maxDistance = width < 720 ? 92 : 132;

      for (let i = 0; i < points.length; i++) {
        const point = points[i];
        point.ox = point.x;
        point.oy = point.y;

        if (pointer.active) {
          const dx = point.x - pointer.x;
          const dy = point.y - pointer.y;
          const distance = Math.max(1, Math.sqrt(dx * dx + dy * dy));
          const influence = Math.max(0, 1 - distance / 210);

          if (influence > 0) {
            const tangentX = -dy / distance;
            const tangentY = dx / distance;
            const pull = influence * 0.18;
            const spin = influence * 0.72;
            point.vx += tangentX * spin - (dx / distance) * pull;
            point.vy += tangentY * spin - (dy / distance) * pull;
          }
        }

        point.vx *= 0.985;
        point.vy *= 0.985;
        point.x += point.vx;
        point.y += point.vy;
        point.pulse += 0.018;

        if (point.x < -20) point.x = width + 20;
        if (point.x > width + 20) point.x = -20;
        if (point.y < -20) point.y = height + 20;
        if (point.y > height + 20) point.y = -20;

        // Draw connections
        for (let j = i + 1; j < points.length; j++) {
          const other = points[j];
          const dx = point.x - other.x;
          const dy = point.y - other.y;
          const distance = Math.sqrt(dx * dx + dy * dy);

          if (distance < maxDistance) {
            const alpha = (1 - distance / maxDistance) * 0.2;
            ctx.strokeStyle = `rgba(105, 233, 255, ${alpha})`;
            ctx.lineWidth = 1;
            ctx.beginPath();
            ctx.moveTo(point.x, point.y);
            ctx.lineTo(other.x, other.y);
            ctx.stroke();
          }
        }

        // Draw active glow trail
        if (pointer.active) {
          const dx = point.x - pointer.x;
          const dy = point.y - pointer.y;
          const distance = Math.sqrt(dx * dx + dy * dy);
          const activeGlow = Math.max(0, 1 - distance / 170);

          if (activeGlow > 0) {
            ctx.strokeStyle = `rgba(69, 242, 168, ${activeGlow * 0.32})`;
            ctx.lineWidth = 1.2;
            ctx.beginPath();
            ctx.moveTo(point.ox, point.oy);
            ctx.lineTo(point.x, point.y);
            ctx.stroke();
          }
        }

        // Draw point
        const glow = 0.45 + Math.sin(point.pulse) * 0.28;
        ctx.fillStyle = `rgba(105, 233, 255, ${glow})`;
        ctx.beginPath();
        ctx.arc(point.x, point.y, point.r, 0, Math.PI * 2);
        ctx.fill();
      }

      // Draw sparks
      for (let i = sparks.length - 1; i >= 0; i--) {
        const spark = sparks[i];
        spark.life -= 1;
        spark.x += spark.vx;
        spark.y += spark.vy;
        spark.vx *= 0.96;
        spark.vy *= 0.96;

        const alpha = Math.max(0, spark.life / spark.maxLife);
        ctx.strokeStyle = `rgba(105, 233, 255, ${alpha * 0.5})`;
        ctx.lineWidth = 1.4;
        ctx.beginPath();
        ctx.moveTo(spark.x, spark.y);
        ctx.lineTo(spark.x - spark.vx * 8, spark.y - spark.vy * 8);
        ctx.stroke();

        ctx.fillStyle = `rgba(69, 242, 168, ${alpha * 0.72})`;
        ctx.beginPath();
        ctx.arc(spark.x, spark.y, 1.3 + alpha * 1.8, 0, Math.PI * 2);
        ctx.fill();

        if (spark.life <= 0) {
          sparks.splice(i, 1);
        }
      }

      animationFrame = requestAnimationFrame(draw);
    };

    window.addEventListener("resize", resize);
    resize();
    draw();

    window.addEventListener("pagehide", () => cancelAnimationFrame(animationFrame));
  }
})();
