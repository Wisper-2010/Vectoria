# Vectoria — roadmap

## Done
- [x] Problem → notebook-style solution: Given | SI, Find, Solution, Answer, graph, checked by simulation
- [x] 3D model of the object from the problem (scooter, car, ball, stone, puck, block, sled)
- [x] Problem mode shows only the quantities, forces and graphs that matter
- [x] AI of your choice (DeepSeek, Gemini, Grok, OpenRouter, local Ollama, custom endpoint)
      parses the text into the same quantities; formulas solve, the simulation checks;
      no key / no connection — rule-based parser. Settings → "AI for problems".
- [x] Inclined plane problems: a = g(sin α − μ cos α)
- [x] Collision problems (elastic / inelastic): conservation of momentum
- [x] **Learn** tab (L): 12 lessons (theory, formula, "Try it" builds a scene);
      author videos as a file or a link in `lessons/` (see `lessons/README.md`)
- [x] Launching bodies in any direction (R, body card), F3 debug screen
- [x] Formula calculator (K) and an instant answer while typing a problem
- [x] Release build: `package.bat` → zip for Windows
- [x] Drag a graph with LMB to move through time (up to a minute back)
- [x] Properties and graphs of a body before it broke, one button to make it whole
- [x] Fast startup, smooth graphs, shader floor grid, bevelled cubes, striped balls
- [x] **Video lessons** tab (Y): the YouTube channel, updated automatically
- [x] Seven interface languages with flags; graph rewind speed and switch; app icon
- [x] Infinite procedurally generated world, preset planets

## Next
- [ ] **UI:** polish — consistent spacing, appear animations, tidy cards, readable fonts, light theme.
- [ ] Built-in problem parser for French, Japanese, Korean, Chinese and Armenian.
- [ ] **Learn:** built-in video player instead of an external one.
- [ ] More problem types: pulleys, work and energy, circular motion.
- [ ] AI: drawing arbitrary objects from the problem.
- [ ] Spherical planet with radial gravity.
