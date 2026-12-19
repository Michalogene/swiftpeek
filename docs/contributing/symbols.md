# Adding SF Symbols

SwiftPeek never ships Apple's symbols. Each SF Symbol **name** is drawn with a glyph of an
open-source icon set: [Phosphor](https://phosphoricons.com) 2.1.1 (MIT) or
[Lucide](https://lucide.dev) 1.91.0 (ISC). Adding a symbol means choosing the glyph that says the
same thing. No Rust is needed; the decision behind the format is
[ADR-0009](../adr/0009-symbols-theme-controls-and-scrolling.md).

## 1. Check what happens today
Look the name up in [SF Symbols coverage](../symbols.md). When it is missing, SwiftPeek draws the
closest mapped name (diagnostic `symbol.approximated`) or a neutral glyph (`symbol.unmapped`).

## 2. Choose a glyph
- Prefer Phosphor: it has the outline, bold and filled weights that SF Symbols need. Use Lucide
  when Phosphor has nothing close; it has no filled weight.
- Choose the meaning before the shape. A wrong metaphor is worse than no mapping.
- Never trace, convert or describe Apple's artwork, and do not add icons from other sets: a new
  set needs a license review and an ADR.

## 3. Add the line
In [`crates/symbols/mapping.txt`](../../crates/symbols/mapping.txt), next to related names:
```text
# <sf-name>                         <set> <icon> [fill]
bell.badge                          ph bell-ringing
xmark.octagon                       lu octagon-x
```
`ph` is Phosphor, `lu` Lucide. `fill` picks Phosphor's filled weight for a name whose plain form is
already solid.

Do not list the variants of a Phosphor entry: `N.fill` is derived, and so are `N.circle`,
`N.square`, `N.slash` and their `.fill` when Phosphor has the matching icon (`icon-circle`…). Add an
explicit line only to correct a derived one.

## 4. Compile
```text
cargo xtask symbols      # crates/symbols/data/symbols.bin and docs/symbols.md
cargo xtask docs         # the symbol count in docs/compatibility.md
```
If it stops with "run `cargo xtask symbols --import …`", the repository does not have that SVG yet
(only the glyphs in use are committed). Unpack the two npm packages outside the repository and
import from them; this copies every needed file, at the same versions:
```text
npm pack @phosphor-icons/core@2.1.1 lucide-static@1.91.0
mkdir phosphor lucide
tar -xf phosphor-icons-core-2.1.1.tgz -C phosphor --strip-components=1
tar -xf lucide-static-1.91.0.tgz -C lucide --strip-components=1
cargo xtask symbols --import <folder>/phosphor <folder>/lucide
```
The import rewrites `assets/symbols/`: `git status` should show only the SVG files you added.

## 5. Look at it, then test
```swift
import SwiftUI

#Preview {
    HStack(spacing: 24) {
        Image(systemName: "bell.badge")
        Image(systemName: "bell.badge").bold()
        Image(systemName: "bell.badge.fill").foregroundStyle(.red)
    }
    .font(.largeTitle)
}
```
```text
cargo run -p swiftpeek -- render Symbol.swift -o symbol.png
cargo test -p swiftpeek-symbols -p xtask
cargo test -p swiftpeek-runtime      # goldens: only screens that use the symbol may change
```
Attach the rendered picture to the pull request, not a picture of Apple's symbol.

## Size and position
Symbols take the width, height and baseline measured in the iOS Simulator when the conformance
harness knows the name (`crates/symbols/data/metrics.txt`, numbers only,
[ADR-0019](../adr/0019-recorded-scroll-rule-and-symbol-metrics.md)). Others use an average box. That
file is generated: do not edit it. Measuring more names needs a macOS run of the
[harness](../../conformance/README.md); say so in the pull request and a maintainer can start one.
