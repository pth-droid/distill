# Motion for presented decks

Rules, numbers and reference CSS for motion in a slide deck that a presenter shows to a room: a fixed
1280x720 canvas scaled to fit, one slide at a time, advanced by click, wheel, keys or a remote.

Files in this folder:

- `motion.css`: tokens, keyframes, the reduced-motion switch and the print safety net. Drop it in and follow the contract below.
- `demo.html`: three sample slides with Next, Back, Rapid ×3, Reduced motion and Slow motion ×4. Its script is the reference for the interruptibility rules.

The reasoning and most numbers are distilled from Emil Kowalski's animation skills,
[github.com/emilkowalski/skills](https://github.com/emilkowalski/skills) (MIT, notice at the end): `animate`,
`animation-vocabulary`, `animation-performance`, `emil-design-eng`, `improve-animations`, `review-animations`
and `find-animation-opportunities`. The easing curves are his exact values. The adaptation to a room (skimming,
going back, builds, text swaps, the canvas and the chrome) is ours. Lines marked *(Emil)* are close adaptations.

## 1. Who the motion is for

A talk has two users, and they want different things.

- **The room** sees each slide once. For them a slide arrival is an *occasional* event, so a short entrance is allowed.
- **The presenter** clicks about 100 times a talk, plus rehearsals. Emil's frequency rule puts 100+ actions a day
  at *no animation, ever*. *(Emil)* For the presenter, the click must therefore feel instant.

Both hold if **the click changes the slide at once and the motion is short decoration on top**. Motion never
delays a step, never queues, and disappears when the presenter moves fast (§8).

Controls the presenter uses by keyboard (blank screen, notes, outline, full screen) get no animation at all.
Keyboard-initiated actions are disqualified, not judged case by case. *(Emil)*

## 2. Purpose test: when motion helps a room

Name the job before adding any motion. If none of these words fits, do not animate. *(Emil: "Can't name it? Don't build it.")*

| Purpose | In a deck | Example |
| --- | --- | --- |
| **Direct** | points the room at what the presenter is about to say | a build step rises in |
| **Explain** | shows a change the presenter is narrating | bars change from before to after |
| **Mark** | signals a boundary | a new slide's content arrives |
| **Orient** | keeps one object recognisable through a change | the same chart kept across two slides |

Motion **distracts** a room when:

- it moves while the presenter talks over a still slide. Every eye goes to what moves, away from the speaker. No ambient loops, pulses or floating shapes.
- the room has to read it while it moves: sliding text, ticking numbers, typewriter reveals.
- everything moves. When every element animates, nothing stands out and the slide reads as noise.
- the presenter has to wait for it: long sequences, exits before the next slide, builds on timers.
- it decorates data. A chart that draws itself in while nobody narrates the change is style on information people are reading. *(Emil: data the user reads should not move for style.)*
- it is a "transition" on every slide (push, cube, zoom, dissolve). A decoration repeated 40 times stops meaning anything.

The strongest fix is often to delete the motion. *(Emil)*

## 3. Vocabulary

| Term | Plain definition | In this deck |
| --- | --- | --- |
| **Enter** | how something appears | content parts fade in and lift 12 px; build steps fade in and lift 8 px |
| **Exit** | how something leaves | none. Leaving a slide is a cut; un-building a step hides it at once |
| **Stagger** | several parts entering one after another, with a small fixed gap | 50 ms between parts, at most 7 steps |
| **Build** | one more part revealed per advance; parts not yet shown keep their space | `.build-pending` → `.build-shown` |
| **Transition** (slide) | the change from one slide to the next | a cut of the canvas plus the content's entrance |
| **Transition** (CSS) | an interpolation that runs when a property changes; it can be retargeted mid-way | used for figure states, because the presenter may step back mid-change |
| **Morph** | one shape turning into another in place, or the same object kept and changed across slides | bars changing height; a chart carried to the next slide |
| **Cut** | an instant change with no motion | the canvas between slides; skimming; going back without motion |
| **Settle** | jump running motion to its end state (`animation.finish()`) | before every step, and after every step while skimming |
| **Skim** | the presenter moving fast: input within 400 ms of the previous | every step lands on its end state |
| **Arrival** | how the current slide got on screen | `data-arrival` = `forward`, `back` or `instant` |

## 4. Tokens

| Token | Value | Use | Source |
| --- | --- | --- | --- |
| `--ease-out` | `cubic-bezier(0.23, 1, 0.32, 1)` | everything that enters: arrival, build, press | Emil's strong ease-out |
| `--ease-in-out` | `cubic-bezier(0.77, 0, 0.175, 1)` | things already on screen that change: figure state, morph | Emil's strong ease-in-out |
| `--ease-hover` | `ease` | colour changes on controls | Emil: hover/colour uses `ease` |
| `--dur-1` | 120 ms | press feedback, the going-back fade, each half of a text swap | press 100–160 ms |
| `--dur-2` | 200 ms | build reveal, hover colour, progress bar, reduced-motion fades | dropdowns 150–250 ms; "fade 0.2s" for reduced motion |
| `--dur-3` | 300 ms | one arrival part, a small figure state change | Emil's stagger recipe: 300 ms per item; UI under 300 ms |
| `--dur-4` | 450 ms | a figure change the room must follow, a cross-slide morph | explanation may run longer; never more than this |
| `--stagger` | 50 ms | gap between arrival parts | 30–80 ms |
| `--rise` | 12 px | arrival lift, in canvas px | Emil's 8 px, scaled to 27 px slide text |
| `--rise-build` | 8 px | build lift | |
| `--press-scale` | 0.97 | press feedback | 0.95–0.98 |
| `--motion-scale` | 1 | multiplies every duration; set 2–5 to check feel in slow motion | Emil: review at 2–5× |

There is **no spring-like curve**. An overshooting bezier such as `cubic-bezier(0.34, 1.56, 0.64, 1)` is not a
spring: it cannot carry velocity through an interruption, which is why Emil uses springs, and only for gestures.
A deck has no gestures, and bounce reads as playful in a lecture. A professional surface stays crisp. *(Emil: cohesion)*
**Never `ease-in`** on anything the room watches: it starts slowly, so the moment people look is the moment nothing happens. *(Emil)*
Never `linear`, except for a progress indicator that runs on its own clock.

## 5. Each moment, with numbers

| Moment | What moves | Duration | Easing | Distance | Reduced motion |
| --- | --- | --- | --- | --- | --- |
| Slide arrival (forward) | content parts fade and lift, staggered. The canvas and its chrome do not move | 300 ms each, +50 ms per step, at most 7 steps (0–6); done by **600 ms** | `--ease-out` | 12 px up | one 200 ms opacity fade, all parts together |
| Build reveal | the revealed part fades and lifts, with no delay | **200 ms** | `--ease-out` | 8 px up | 200 ms opacity fade |
| Un-build (back within a slide) | the step disappears | 0 | – | – | same |
| Going back a slide | the slide is **fully built**; all parts fade once, together | **120 ms** | `--ease-out` | 0 | nothing |
| Skimming (input within 400 ms) | nothing: every step lands on its end state | 0 | – | – | same |
| Figure state change | the changed elements transition from state A to state B | 300 ms; **450 ms** when the room must follow it | `--ease-in-out` | what the data needs | opacity only; geometry jumps |
| Text that changes in a figure | old text fades out, **then** new text fades in. Never both at once | 120 + 120 ms | `--ease-in-out` | 0 | same |
| Cross-slide morph (rare) | one object kept and changed between two slides | 450 ms | `--ease-in-out` | – | cut |
| Hover on a control | colour only | 200 ms | `ease` | 0 | same |
| Press on a control | scale to 0.97 | 120 ms | `--ease-out` | – | none |
| Focus ring | appears at once | 0 | – | – | same |
| Progress bar | `scaleX` of a full-width bar | 200 ms | `--ease-out` | – | instant |
| Blank screen, notes, outline, full screen | nothing | 0 | – | – | same |

Notes:

- **Arrival** is decoration. The slide is usable at 0 ms: the canvas, chrome and layout are all there, and only
  the content's opacity is catching up. Keep the whole sequence at or under 600 ms. On a slide with a dense list,
  extra items share step 6. Seven steps that all matter usually mean the slide holds too much.
- **The title or a part divider** uses the same arrival. A deck that needs a show-stopping opening should earn it
  with a single element on that one slide, and still finish within `--dur-4` plus the stagger.
- **Builds answer a click**, so they get the feedback budget and no delay. Never auto-play a build on a timer.
- **A crossfade that shows two texts on top of each other** is unreadable from the back row. Sequence the swap,
  as described in the table. For two shapes, a crossfade is fine; if it double-exposes, Emil masks the seam with
  `filter: blur(2px)` during the change. Avoid that on large areas (see §10).
- **Cross-slide morphs** are the one place a slide-to-slide animation is justified, and only when the stack can do
  it cleanly: for example the View Transitions API with a shared `view-transition-name`, skipped
  (`transition.skipTransition()`) on the next input. Otherwise, cut.

## 6. Distance and stagger limits

- Lift only **upwards and only a little**: 12 px for arrival and 8 px for builds, in canvas px on the 1280x720 slide.
  The hard ceiling is **24 px** (3 % of the height). Use px, not %: a % translate is relative to the element,
  so a tall block would travel far. *(Emil prefers % for drawers and toasts, which should move by their own size;
  here we want a fixed small lift.)*
- **No horizontal entrances for content.** Sideways motion reads as navigation direction. No fly-ins from off the canvas.
- **Scale entrances** are only for a callout or figure detail: start from `scale(0.96)` with opacity 0, with
  `transform-origin` at the thing it labels. Never `scale(0)`; nothing appears from nothing. *(Emil)*
- **Stagger by block, not by word.** A heading, a list item, a figure or a quote is one part. Never stagger letters, words or table cells.
- **Stagger 50 ms** (Emil's range is 30–80 ms), **7 steps at most**, and the whole arrival in **≤ 600 ms**.
- Per click, at most **one thing moves**, besides the arrival.

## 7. What never to animate in a talk

- **Layout properties**: `width`, `height`, `top`, `left`, `margin`, `padding`, `font-size`, `grid-template-*`, or the canvas's fit scale.
  They relay out every frame, and on a scaled canvas the whole slide reflows. Use `transform`/`translate`/`scale` and `opacity`.
- **The canvas itself**: no fade from 0 (it flashes the projector to the page colour), and no slide, zoom or cube.
- **The chrome**: slide number, footer, logo, progress. It is the frame the eye measures motion against.
- **Long sequences** that make the presenter wait: arrivals over 600 ms, exits before the next slide, builds on timers, chained reveals.
- **Every element**. If everything moves, nothing is pointed at.
- **Text while it must be read**: typewriter, letter-by-letter, scrolling or ticking numbers.
- **Ambient or looping motion**: pulses, floats, spinners, shimmer, marquees.
- **Shadows, blur and filters** over large areas (§10).
- **Anything triggered by a keyboard shortcut** in the deck chrome.

## 8. Interruptibility: a fast presenter never waits

A presenter who clicks three times must land on the end state immediately, with nothing queued, nothing half-visible
and the order intact. Five rules (the reference implementation is `demo.html`):

1. **The click wins.** Input changes the state (classes, attributes) immediately. Motion is decoration on top.
   Never sequence reveals with `setTimeout`, never wait for `animationend` or `transitionend`, never lock input while
   something animates. (Debouncing wheel inertia, 250 ms, and ignoring `event.repeat` for held keys are input hygiene, not motion.)
2. **Finish entrances before each step.** Before applying a step, `finish()` the slide's running keyframe animations
   (arrival, builds). Without this, a quick click during the arrival's stagger delay reveals step 2 while step 1 is
   still invisible. This was measured in a real deck (§14).
3. **Skimming lands instantly.** Input within **400 ms** of the previous one gets no motion: the new slide arrives
   as `instant`, and every running animation and transition is finished after the step. This adapts Emil's tooltip
   rule: once one is open, its neighbours open with no delay and no animation.
4. **Leaving is a cut; arriving shows settled states.** The old slide's animations are dropped when it stops being
   current. On arrival, finish the new slide's *transitions*, so that a figure is already in its built state when you
   go back and does not replay a 450 ms morph. Only the entrance plays.
5. **Going back always shows the slide fully built**, whether it arrives with the 120 ms fade or instantly while skimming.
   Keep "built" separate from "arrival"; a demo bug made exactly this mistake.

**Keyframes or transitions?** Emil: transitions retarget from the current value, while keyframes restart from zero,
so anything triggered rapidly uses transitions. In a deck:

- **One-way entrances** (arrival, build) may use keyframes, because an interruption *completes* them (`finish()`) and never reverses them.
- **Anything the presenter can reverse mid-way** (a figure state, a highlight, a toggle) uses **transitions**, so a step
  back mid-change turns around from where it is. Do **not** `finish()` these before a step: finishing snaps the shape to
  its end and then animates it back. Settle them only when skimming.

```js
const SKIM_MS = 400;
let lastInput = -Infinity;

// kind: 'entrances' (keyframes: arrival, builds), 'states' (transitions: figure states) or 'all'
function settle(slide, kind = 'all') {
  for (const a of slide.getAnimations({subtree: true})) {
    const isState = a instanceof CSSTransition;
    if ((kind === 'entrances' && isState) || (kind === 'states' && !isState)) continue;
    try { a.finish(); } catch {} // infinite animations cannot finish; a deck should have none
  }
}

function step(direction) {
  const now = performance.now(), skimming = now - lastInput < SKIM_MS;
  lastInput = now;
  settle(currentSlide(), 'entrances');   // order holds; nothing stays half-visible
  applyStep(direction, skimming);        // classes change now. A new slide gets data-arrival =
                                         // skimming ? 'instant' : (direction > 0 ? 'forward' : 'back'),
                                         // and going back marks every step built.
  if (skimming) settle(currentSlide());  // moving fast: land on every end state
}
// After making a slide current and setting its build classes: settle(slide, 'states').
```

## 9. Reduced motion

`prefers-reduced-motion: reduce`, or `html[data-motion=reduce]` for a presenter's own toggle, means **fewer and
gentler, not zero**: keep what tells the room something changed and remove every movement. *(Emil)*

| Kept | Removed |
| --- | --- |
| arrival: one 200 ms opacity fade of all parts together | the lift, the stagger |
| build: 200 ms opacity fade | the lift |
| figure text swaps and opacity crossfades | geometry transitions: bars, positions and scales jump |
| colour changes on hover | press scale, the going-back fade, the progress-bar slide |

`motion.css` implements this as one set of switches on `:root` (`--arrive`, `--build`, `--back`, `--stagger`,
`--morph-props`, `--press`, `--progress-dur`), flipped by the media query or by the attribute. Rules read the
switches, so no selector is duplicated. "Fade only, or nothing" are both acceptable for a deck. Shortening the
durations while keeping the movement is not.

## 10. Performance

A deck runs on the presenter's laptop, often on battery, mirrored to a projector at another resolution, sometimes
while a video or figure is decoding. Design against an 8 ms frame (120 Hz), not a fast desktop. *(Emil)*

- **Animate `transform` and `opacity` only**, using the individual `translate`, `scale` and `rotate` properties so the
  canvas's own `transform: scale()` fit is left alone. `clip-path` reveals are acceptable but must be tested.
- **No `transition: all`.** Name the properties.
- **CSS keyframes and transitions, not `requestAnimationFrame` loops.** CSS motion can run off the main thread, so
  it stays smooth while the page is busy. *(Emil: CSS beats JS under load.)*
- **Write CSS variables only on resize**, never per frame. A variable changed on a parent restyles every
  descendant. *(Emil)* The fit `--scale` is fine because it changes only on resize.
- **`will-change`: none by default.** Browsers already promote elements that animate `transform` or `opacity`.
  **Never put it on the scaled canvas or its container**: a promoted layer may be rasterised once and then scaled,
  which can leave text soft on a projector. Add it to one element only after you see a 1 px shift or measure dropped frames. *(Emil: last step, not first.)*
- **No animated shadows, blur, `backdrop-filter`, gradients or `background-position`**: they repaint every frame,
  and a full-slide blur at 4K is heavy. Emil keeps any animated blur under 20 px; on a slide-sized area, avoid it.
- **Do not nest animated opacity** (a canvas fading while its parts fade). It compounds and doubles the layers.
- **About 10 elements animating at once** at most. That is one arrival, and pending steps are skipped.
- **Check on the presenting machine**: full screen at the projector's resolution, on battery, with the DevTools Performance panel recording.

## 11. Contract and the "no to-frame" trick

`motion.css` expects these hooks (`demo.html` uses all of them):

| Hook | Meaning | Set by |
| --- | --- | --- |
| `html.deck-presenting` | one slide at a time on a screen. Never set for the stacked (phone) view | deck script |
| `.slide.is-current` | the slide on screen | deck script |
| `.slide[data-arrival]` | `forward`, `back` or `instant`; removed when the slide is left | deck script |
| `[data-part="0".."6"]` | a content block in the arrival, in that order. Parts never nest | layout/markup |
| `.build-pending` | a step not shown yet: opacity 0, space kept, clicks pass through | deck script |
| `.build-shown` | a step revealed by an advance; removed only when it is un-built | deck script |
| `.state-change` (+ `.is-explained` for 450 ms) | an element whose state a step flips | layout/markup |
| `.deck-control`, `.deck-progress-fill` | presenter controls and the progress bar | layout/markup |
| `html[data-motion=reduce]` | forces reduced motion | presenter toggle |

- Everything that moves sits inside `@media screen` and under `.deck-presenting`. **Print and the stacked view show
  the finished slide without any extra rule**, and `motion.css` adds `animation: none; transition: none` in print as a safety net.
- **Write the built state as the default.** The pre-step look (pending steps, the "before" state of a figure) exists
  only under `.deck-presenting` inside `@media screen`. If you forget the media query, print shows the unbuilt figure (caught by the checks).
- **The no-to-frame trick.** The keyframes give only a `from` frame: `@keyframes deck-rise { from { opacity: 0; translate: 0 var(--rise) } }`.
  The end is the element's own computed value, so a part dimmed to opacity 0.85 lands at 0.85, and a pending step
  (opacity 0) stays invisible even if an arrival rule reaches it. A `to { opacity: 1 }` with `fill-mode: both` would
  show every pending step as soon as the arrival ended. Keep the trick. It also means the end state follows a class
  change made mid-animation.
- **Restarting an entrance** requires the animation name to change or the rule to stop matching. Leaving a slide removes
  `.is-current` and `data-arrival`; a build swaps `deck-rise` for `deck-build`. Never remove and re-add a class in the
  same frame to replay something.
- Keep `.build-shown` on every revealed step until it is un-built. Removing it from earlier steps makes the arrival
  rule match them again, so they re-run `deck-rise` and blink.

## 12. Review checklist for a finished deck

Run `demo.html` alongside, then go through the real deck once at normal speed and once with `--motion-scale: 4`.

- [ ] Every motion has a named purpose (Direct, Explain, Mark, Orient); nothing moves "to look nice".
- [ ] The canvas and its chrome never move; only content parts enter.
- [ ] Arrival: ≤ 7 steps, 50 ms stagger, last part landed by 600 ms. Builds 200 ms, no delay.
- [ ] Easing: `--ease-out` for entering, `--ease-in-out` for changing; no `ease-in`, no `linear`, no bounce.
- [ ] Lifts ≤ 24 px, upwards only; no `scale(0)`; no horizontal content entrances.
- [ ] Click three times fast: the end state is there at once, in order, and nothing is half-visible.
- [ ] Click once during an arrival: step 1 is fully visible before step 2 appears.
- [ ] Back across a slide: fully built, one 120 ms fade or nothing, no replayed stagger or morph.
- [ ] Step back during a figure change: it turns around from where it is.
- [ ] No text overlaps another text during a change.
- [ ] Held keys do not run through the deck; one wheel gesture is one step.
- [ ] Reduced motion (OS setting and toggle): no transform animates, short fades remain, no stagger.
- [ ] Print preview and a phone-width window: every step and the final figure state are shown, and nothing moves.
- [ ] Only `transform`/`translate`/`scale`/`opacity` animate; no `transition: all`; no `will-change` on the canvas.
- [ ] Nothing loops; nothing moves while a slide is simply being talked over.
- [ ] Watched once more the next day, with fresh eyes. *(Emil)*

In the console, `document.getAnimations().filter(a => a.playState === 'running')` should be empty shortly after a
burst of clicks, and every keyframe in `a.effect.getKeyframes()` under reduced motion should contain only `opacity`.

## 13. Anti-patterns

- A slide transition (push, cube, zoom, dissolve) on every slide.
- Fading the whole canvas from 0, which flashes the projector between slides.
- Animating the slide number, footer, logo or progress on every slide.
- An arrival that is still moving after a second; a build that takes longer than the click that caused it.
- Replaying the full staggered entrance when going back.
- Revealing steps with timers, or waiting for `animationend` before accepting the next click.
- Fly-ins from off the canvas, spins, bounces, `scale(0)` pop-ins, typewriter or letter-by-letter text.
- Two texts crossfading in place.
- Charts drawing themselves in when nobody is narrating the change.
- Pending steps hidden with `display: none`, which shifts the layout on every click.
- "Reduced motion" that only shortens durations; or reduced motion that leaves a `width` transition running.
- `will-change` sprinkled everywhere, especially on the scaled canvas.

## 14. Worked review: the Distill lecture deck (October 2026)

Reviewed `distill/reader_assets/lecture.css` and `lecture.js` against these rules, and measured in Chromium with
Playwright on a three-slide reproduction. *(Format: Emil's Before | After | Why table.)*

| Before | After | Why |
| --- | --- | --- |
| `.slide-box` fades from opacity 0 (`deck-enter .45s`, 10 px) while its children also fade | the canvas cuts in; only content parts animate | a canvas fade from 0 flashes the room's screen; nested opacity compounds and doubles the layers |
| `.slide-head` (i=0) and `.slide-foot` (i=6) are in the rise list | remove them; the chrome is static | motion on every element; the chrome is the eye's reference |
| `deck-rise .62s`, delay `60ms + i*70ms`, i up to 7: the last part lands at **1170 ms** (measured, 11 animations) | 300 ms, `i*50ms`, i ≤ 6: done by 600 ms | arrival is decoration; the room should see the whole slide quickly |
| `deck-build .45s`, 14 px | 200 ms, 8 px | a build answers a click, so it gets the feedback budget |
| rise 18 px / enter 10 px / build 14 px | 12 px / none / 8 px | about a third of a line is enough to read as a lift |
| `advance()` during the arrival: item 2 at opacity **0.53 while item 1 was still 0** (measured, 100 ms after arriving) | `finish()` the slide's CSS animations before each step | the room saw step 2 before step 1 |
| `show(i - 1, true)` replays the full entrance going back: **9 animations, 1100 ms** (measured) | `data-arrival=back`: one 120 ms fade, no stagger | the room has seen the slide; the presenter is looking for something |
| no skimming rule | input within 400 ms lands on end states | a fast presenter never waits |
| reduced motion removes all content motion, but `#progress-bar` still transitions `width` (the only animation left, measured) | 200 ms opacity fades; progress set instantly | gentler, not zero, and the one remaining motion was a layout property |
| `#progress-bar { transition: width .2s }` | `transform: scaleX()`, 200 ms `--ease-out` | `width` relays out on every frame |
| `--ease: cubic-bezier(.16,1,.3,1)` (expo-out), one token for every role | `--ease-out` (Emil's value) and `--ease-in-out` | name the curve by its role; the expo tail keeps text on a moving layer for most of a 620 ms run |
| pending items also run `deck-rise`, invisibly | skip `.build-pending` in the arrival rule | it does no work |
| deck buttons have no `:active` feedback | `scale(0.97)`, 120 ms | presses feel heard |

**Keep:** keyframes with no `to` frame, the individual `translate` property, motion scoped to
`@media screen and (min-width: 761px)` under `.js-deck`, pending steps kept as opacity 0 with their space,
the instant blank screen, ignored key repeat, and the 250 ms wheel rest.

---

## License

Material adapted from emilkowalski/skills is used under the MIT License:

```
MIT License

Copyright (c) 2026 Emil Kowalski

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
