// @ts-nocheck
import { gsap } from 'gsap';
import { Flip } from 'gsap/Flip';

gsap.registerPlugin(Flip);

export const reducedMotionQuery = matchMedia(`(prefers-reduced-motion: reduce)`);
export const prefersReducedMotion = () => reducedMotionQuery.matches;
export const finePointerQuery = matchMedia(`(hover: hover) and (pointer: fine)`);
// The one place the Animasi setting is read. penuh: all motion; hemat (default): only short (<=150 ms)
// opacity/transform touches, nothing on scroll, tab switch or panel placement; mati: none. Without a choice
// the system's reduced-motion wish means mati.
const MODES = [`penuh`, `hemat`, `mati`];
export let motionMode = `hemat`;
export const motionChoice = () => (MODES.includes(localStorage.getItem(`rj-motion`)) ? localStorage.getItem(`rj-motion`) : null);
export function applyMotion() {
  motionMode = motionChoice() ?? (reducedMotionQuery.matches ? `mati` : `hemat`);
  document.documentElement.dataset.motion = motionMode;
}
export function setMotion(mode: string) {
  localStorage.setItem(`rj-motion`, mode);
  applyMotion();
}
applyMotion();
reducedMotionQuery.addEventListener(`change`, applyMotion);
/** Small UI motion: whole in penuh, at most 150 ms in hemat, none in mati. */
export const motionDur = (e: number): number => (motionMode === `penuh` ? e : motionMode === `hemat` ? Math.min(e, 0.15) : 0);
/** Big motion (entrances, tab switches, anything a native panel waits for): only in penuh. */
export const fullDur = (e: number): number => (motionMode === `penuh` ? e : 0);
export let timeScaleValue = 1;
export const virtualDelay = (e: number): number => e / timeScaleValue;
export function setTimeScale(e: number) {
  ((timeScaleValue = e), gsap.globalTimeline.timeScale(e));
}
export const qsa = (e: string, t: ParentNode = document): HTMLElement[] => [...t.querySelectorAll(e)];
export const escapeHtml = (e) =>
  e.replace(
    /[&<>"']/g,
    (e) =>
      ({
        '&': `&amp;`,
        '<': `&lt;`,
        '>': `&gt;`,
        '"': `&quot;`,
        "'": `&#39;`,
      })[e],
  );
export function splitChars(e) {
  let t = e.dataset.text ?? e.textContent ?? ``;
  return e.dataset.split === t
    ? qsa(`.ch`, e)
    : (e.setAttribute(`aria-label`, t),
      (e.innerHTML = t
        .trim()
        .split(` `)
        .map(
          (e) =>
            `<span class="word" aria-hidden="true">${[...e].map((e) => `<span class="ch">${escapeHtml(e)}</span>`).join(``)}</span>`,
        )
        .join(` `)),
      (e.dataset.split = t),
      qsa(`.ch`, e));
}
export function revealHeading(e, t = 0) {
  if (!e || motionMode !== `penuh`) return gsap.timeline();
  let n = splitChars(e);
  return gsap.fromTo(
    n,
    {
      yPercent: 115,
      rotation: 6,
    },
    {
      yPercent: 0,
      rotation: 0,
      duration: motionDur(0.85),
      ease: `power4.out`,
      stagger: motionDur(0.022),
      delay: motionDur(t),
      clearProps: `transform`,
    },
  );
}
export function revealCards(e, { y: t = 26, stagger: n = 0.06, delay: r = 0 } = {}) {
  if (motionMode !== `penuh`) return gsap.timeline();
  let i = gsap.timeline({
    delay: motionDur(r),
  });
  return (
    e.length &&
      i.fromTo(
        e,
        {
          opacity: 0,
          y: t,
          scale: 0.985,
        },
        {
          opacity: 1,
          y: 0,
          scale: 1,
          duration: motionDur(0.8),
          ease: `expo.out`,
          stagger: motionDur(n),
          clearProps: `transform,opacity`,
        },
      ),
    i
  );
}
export function revealList(e, { x: t = 0, y: n = 12, stagger: r = 0.04, delay: i = 0 } = {}) {
  if (motionMode !== `penuh`) return gsap.timeline();
  return e.length
    ? gsap.fromTo(
        e,
        {
          opacity: 0,
          x: t,
          y: n,
        },
        {
          opacity: 1,
          x: 0,
          y: 0,
          duration: motionDur(0.55),
          ease: `power3.out`,
          stagger: motionDur(r),
          delay: motionDur(i),
          clearProps: `transform,opacity`,
        },
      )
    : gsap.timeline();
}
export function dealCards(e, { delay: t = 0, stagger: n = 0.07 } = {}) {
  if (motionMode !== `penuh`) return gsap.timeline();
  return e.length
    ? gsap.fromTo(
        e,
        {
          opacity: 0,
          y: 40,
          rotation: (e) => (e % 2 ? 2.5 : -2.5),
          scale: 0.95,
        },
        {
          opacity: 1,
          y: 0,
          rotation: 0,
          scale: 1,
          duration: motionDur(0.85),
          ease: `back.out(1.4)`,
          stagger: motionDur(n),
          delay: motionDur(t),
          clearProps: `transform,opacity`,
        },
      )
    : gsap.timeline();
}
export function growIn(e, { axis: t = `y`, delay: n = 0, stagger: r = 0.03, duration: i = 0.9 } = {}) {
  if (!e.length || motionMode !== `penuh`) return gsap.timeline();
  let a = t === `y` ? `scaleY` : `scaleX`;
  return gsap.fromTo(
    e,
    {
      [a]: 0,
    },
    {
      [a]: 1,
      duration: motionDur(i),
      ease: `expo.out`,
      stagger: motionDur(r),
      delay: motionDur(n),
      clearProps: `transform`,
    },
  );
}
export function popIn(e, { from: t = 0.6, delay: n = 0, stagger: r = 0.05 } = {}) {
  !e ||
    motionMode !== `penuh` ||
    gsap.fromTo(
      e,
      {
        scale: t,
        opacity: 0,
      },
      {
        scale: 1,
        opacity: 1,
        duration: 0.6,
        ease: `back.out(3)`,
        delay: n,
        stagger: r,
        overwrite: `auto`,
        clearProps: `transform,opacity`,
      },
    );
}
export function flash(e) {
  e &&
    (e.classList.remove(`is-flash`),
    e.offsetWidth,
    e.classList.add(`is-flash`),
    motionMode === `penuh` &&
      gsap.fromTo(
        e,
        {
          y: -4,
          scale: 1.08,
        },
        {
          y: 0,
          scale: 1,
          duration: 0.55,
          ease: `back.out(2.4)`,
          overwrite: `auto`,
          clearProps: `transform`,
        },
      ));
}
export function floatUp(e, t, n = `good`) {
  if (!e || motionMode !== `penuh`) return;
  let r = e.getBoundingClientRect(),
    i = Object.assign(document.createElement(`span`), {
      className: `float-up`,
      textContent: t,
    });
  (n === `bad` && (i.style.color = `var(--bad)`),
    i.setAttribute(`aria-hidden`, `true`),
    Object.assign(i.style, {
      left: `${r.left + r.width / 2}px`,
      top: `${r.top}px`,
    }),
    document.body.append(i),
    gsap.fromTo(
      i,
      {
        opacity: 0,
        y: 6,
        xPercent: -50,
        scale: 0.9,
      },
      {
        keyframes: [
          {
            opacity: 1,
            y: -12,
            scale: 1,
            duration: 0.35,
            ease: `back.out(2)`,
          },
          {
            opacity: 0,
            y: -40,
            duration: 0.8,
            ease: `power2.in`,
            delay: 0.6,
          },
        ],
        onComplete: () => i.remove(),
      },
    ));
}
export const countTargets = new WeakMap();
export function countTo(e, t, n, { duration: r = 1.2, delay: i = 0, from: a } = {}) {
  if (!e) return;
  let o = countTargets.get(e);
  if (
    (o ||
      countTargets.set(
        e,
        (o = {
          v: a ?? 0,
        }),
      ),
    a !== undefined && (o.v = a),
    gsap.killTweensOf(o),
    motionMode !== `penuh` || !r || o.v === t)
  ) {
    ((o.v = t), (e.textContent = n(t)));
    return;
  }
  let s = o;
  ((e.textContent = n(s.v)),
    gsap.to(s, {
      v: t,
      duration: r,
      delay: i,
      ease: `power3.out`,
      onUpdate: () => {
        e.textContent = n(s.v);
      },
      onComplete: () => {
        e.textContent = n(t);
      },
    }));
}
export function pressPop(e) {
  if (!e || motionMode !== `penuh`) return;
  let t = e.querySelector(`svg`) ?? e;
  gsap.fromTo(
    t,
    {
      scale: 0.7,
    },
    {
      scale: 1,
      duration: 0.55,
      ease: `back.out(3)`,
      // Only the scale: overwrite true would also stop the entrance fade of a button pressed while it runs, leaving it invisible.
      overwrite: `auto`,
    },
  );
}
export function shake(e) {
  !e ||
    motionMode !== `penuh` ||
    gsap.fromTo(
      e,
      {
        x: 0,
      },
      {
        keyframes: {
          x: [0, -8, 7, -5, 3, 0],
        },
        duration: 0.42,
        ease: `power2.out`,
        clearProps: `transform`,
      },
    );
}
export function initMagnetic(e = document) {
  finePointerQuery.matches &&
    qsa(`.magnetic`, e).forEach((e) => {
      if (e.__mag) return;
      e.__mag = true;
      let t = gsap.quickTo(e, `x`, {
          duration: 0.5,
          ease: `power3.out`,
        }),
        n = gsap.quickTo(e, `y`, {
          duration: 0.5,
          ease: `power3.out`,
        });
      (e.addEventListener(`pointermove`, (r) => {
        if (motionMode !== `penuh`) return;
        let i = e.getBoundingClientRect();
        (t((r.clientX - i.left - i.width / 2) * 0.2), n((r.clientY - i.top - i.height / 2) * 0.28));
      }),
        e.addEventListener(`pointerleave`, () => {
          (t(0), n(0));
        }));
    });
}
export const liftState: { v: boolean } = {
  v: false,
};
export function initLift(e = document, t = -4) {
  finePointerQuery.matches &&
    qsa(`[data-lift]`, e).forEach((e) => {
      e.__lift ||
        ((e.__lift = true),
        e.addEventListener(`pointerenter`, () => {
          motionMode === `penuh` &&
            liftState.v &&
            gsap.to(e, {
              y: t,
              duration: 0.45,
              ease: `power3.out`,
              overwrite: `auto`,
            });
        }),
        e.addEventListener(`pointerleave`, () => {
          liftState.v &&
            gsap.to(e, {
              y: 0,
              duration: 0.5,
              ease: `power3.out`,
              overwrite: `auto`,
              clearProps: `transform`,
            });
        }));
    });
}
export const tickQueue = new Set();
gsap.ticker.add(() => {
  if (!tickQueue.size) return;
  let e = [...tickQueue];
  (tickQueue.clear(), e.forEach((e) => e()));
});
export const onNextTick = (e) => {
  tickQueue.add(e);
};
export function clipIndicator(e, t, { animate: n = true, radius: r = 13, line: i = false } = {}) {
  if (!e) return;
  let a = e.parentElement;
  if (!t || !t.offsetWidth) {
    gsap.set(e, {
      opacity: 0,
    });
    return;
  }
  let o = getComputedStyle(a),
    s = /auto|scroll/.test(o.overflowX) && a.scrollWidth > a.clientWidth ? a.scrollWidth : a.offsetWidth,
    c = /auto|scroll/.test(o.overflowY) && a.scrollHeight > a.clientHeight ? a.scrollHeight : a.offsetHeight,
    l = i
      ? {
          l: t.offsetLeft,
          r: s - (t.offsetLeft + t.offsetWidth),
          t: 0,
          b: 0,
        }
      : {
          l: t.offsetLeft,
          r: s - (t.offsetLeft + t.offsetWidth),
          t: t.offsetTop,
          b: c - (t.offsetTop + t.offsetHeight),
        };
  (s === a.offsetWidth ? e.style.removeProperty(`width`) : (e.style.width = `${s}px`),
    !i && c !== a.offsetHeight ? (e.style.height = `${c}px`) : e.style.removeProperty(`height`));
  let u = (e) => `inset(${e.t}px ${e.r}px ${e.b}px ${e.l}px round ${r}px)`,
    d = e,
    f = d.__e;
  if (
    !n &&
    f &&
    ((e, t) =>
      Math.abs(e.l - t.l) < 1 &&
      Math.abs(e.r - t.r) < 1 &&
      Math.abs(e.t - t.t) < 1 &&
      Math.abs(e.b - t.b) < 1)(f, l) &&
    d.__st &&
    gsap.isTweening(d.__st)
  )
    return;
  if (((d.__e = l), !n || motionMode !== `penuh` || !f || Number(gsap.getProperty(e, `opacity`)) === 0)) {
    (gsap.killTweensOf(d.__st ?? {}),
      (d.__st = {
        ...l,
      }),
      gsap.set(e, {
        clipPath: u(l),
        opacity: 1,
      }));
    return;
  }
  let p = d.__st ?? {
    ...f,
  };
  ((d.__st = p), gsap.killTweensOf(p));
  let m = Math.abs(l.t - f.t) > Math.abs(l.l - f.l),
    h = m ? l.t > f.t : l.l > f.l,
    [g, _] = m ? (h ? [`b`, `t`] : [`t`, `b`]) : h ? [`r`, `l`] : [`l`, `r`],
    v = m ? [`l`, `r`] : [`t`, `b`],
    y = () =>
      gsap.set(e, {
        clipPath: u(p),
      });
  (gsap.to(p, {
    [g]: l[g],
    duration: 0.36,
    ease: `power3.out`,
    onUpdate: y,
  }),
    gsap.to(p, {
      [_]: l[_],
      duration: 0.55,
      ease: `power3.inOut`,
      onUpdate: y,
    }),
    gsap.to(p, {
      [v[0]]: l[v[0]],
      [v[1]]: l[v[1]],
      duration: 0.45,
      ease: `power3.inOut`,
      onUpdate: y,
    }));
}
/** A block that opens by its height, such as a list under a row; with reduced motion it is open at once. */
export function growHeight(e, { duration: t = 0.16 } = {}) {
  if (!e || motionMode !== `penuh`) return gsap.timeline();
  return gsap.fromTo(
    e,
    { height: 0, opacity: 0, overflow: `hidden` },
    { height: `auto`, opacity: 1, duration: motionDur(t), ease: `power2.out`, clearProps: `height,opacity,overflow` },
  );
}
export function growBars(e, { axis: t = `x`, delay: n = 0, stagger: r = 0.04 } = {}) {
  if (motionMode !== `penuh`) return gsap.timeline();
  let i = t === `y` ? `scaleY` : `scaleX`;
  e.forEach((e, t) => {
    let a = parseFloat(getComputedStyle(e).getPropertyValue(`--f`)) || 0;
    gsap.fromTo(
      e,
      {
        [i]: 0,
      },
      {
        [i]: a,
        duration: motionDur(0.95),
        delay: motionDur(n + t * r),
        ease: `expo.out`,
        clearProps: `transform`,
      },
    );
  });
}
