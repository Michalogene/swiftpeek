# ADR-0001 — Interpret SwiftUI in a native Rust engine

- Status: accepted (Stage 0)
- Date: 2026-12-10

## Context
SwiftPeek must preview SwiftUI screens on Windows with no Mac, no WSL2, no cloud and no heavy
installation; start in under a second; never fail on code it does not fully understand; and give
AI agents deterministic screenshots, UI trees and interactions.

## Options
1. Swift toolchain for Windows + a SwiftUI re-implementation, compiled per change.
2. Remote macOS / cloud simulator.
3. Transpile to HTML/JS rendered in WebView2.
4. Native engine: tolerant Swift parser → interpreter of the UI-relevant Swift subset →
   re-implemented SwiftUI runtime and layout → deterministic CPU rendering.

## Decision
Option 4, written in Rust, shipped as one static `swiftpeek.exe`.

## Consequences
- + Zero install, fast start, small footprint, deterministic output, graceful degradation
  (unknown constructs become placeholders instead of compile errors).
- + The engine is platform-independent: tested on Linux, compared with real SwiftUI on macOS CI.
- − We own the fidelity problem: Swift semantics and SwiftUI layout must be re-implemented and
  continuously checked (corpus metrics, golden images, differential tests — Stage 11).
- − Some APIs will never be supported (UIKit, MapKit rendering…); they degrade to placeholders
  with explicit diagnostics.
