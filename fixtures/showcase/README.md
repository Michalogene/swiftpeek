# Showcase

Demo apps made to show what SwiftPeek draws, not to test it. They are ordinary SwiftPM packages: open the main
file with `swiftpeek`, or the package in Xcode.

## Evenfall
```text
swiftpeek fixtures/showcase/Evenfall/Sources/Evenfall/BloomView.swift
```
An app for flowers that open for a single night. Drag anywhere to move through the hours, from 19:00 to 05:00: the
flower opens and closes, the sky changes color, and the clock, the text, the ruler and the pollen follow. Tap the button to set
the alarm for the hour shown, and the leaf for the field notes. In `BloomView`, change `NightSky.cobalt` to `.fern` or
`.garnet` and save: the hour and the alarm are kept.

- **Drawn live from SwiftUI**: everything but the flower. Sky (gradients), pollen and ruler (`Canvas`), clock, texts,
  notes, buttons, and the mask that cuts the flower out.
- **Pre-rendered**: the flower, 121 pictures (one every five minutes) that the drag goes through. SwiftPeek does no 3D.
  The model is original, made in Blender for this demo by `tools/flower.py`, and is under the license of this repository.
- **HIG checks**: the ones of overlap, offscreen and contrast on the clock are intended (the flower passes in front of
  the digits and out of the screen). The other diagnostics are empty.
- **Not verified**: the package was never built with Xcode or compared with an iPhone.

`tools/flower.py` renders the pictures and `tools/assets.py` turns them into the asset catalog; both say how to run them.
Neither is needed to use the demo.
