# Adding a device

A device is a handful of numbers: screen, scale, safe areas, bars, corners and cutout. The hard part
is knowing where each number comes from. Existing profiles and their sources:
[Device profiles](../devices.md).

## 1. Collect the numbers
Every value has a confidence level: **official** (published by Apple), **measured** (read from a
device or the iOS Simulator, reported consistently) or **estimated** (derived from a related device).
An honest *estimated* is welcome; a number without a source is not.

| Value | Where to find it |
|---|---|
| Pixels | Apple's technical specifications |
| Points and scale | pixels ÷ scale, confirmed by a screen-size table |
| Safe areas, both orientations | `safeAreaInsets` in the Simulator, or a published table |
| Status bar height, navigation bar top | the Simulator; else the closest device of the same design |
| Corner radius, cutout, home indicator | not published by Apple: measured or estimated |
| `ios` | the iOS major the device shipped with: it picks the iOS 18 or iOS 26 look |

Do not use Apple's bezel images, simulator device files or screenshots, and do not commit them: the
frame is drawn from these numbers.

## 2. Write the profile
In [`crates/devices/src/lib.rs`](../../crates/devices/src/lib.rs):
1. Add a `pub const` `DeviceProfile` with its `sources`. Copy the closest one: `IPHONE_16E` for a
   notch, `IPHONE_SE_3` for a home button. The `island_phone` constructor fits the 2025 Dynamic
   Island phones (54 pt status bar, 62 pt corners, iOS 26).
2. Append it to `ALL_PORTRAIT` (and its length), and its `landscape(…)` to `ALL_LANDSCAPE` at the
   same position. The first entry stays the default device.

The id is the device's name in kebab case (`iphone-17-pro`). It is public: agents, scripts and
saved commands use it, so it never changes afterwards.

## 3. Declare it elsewhere
- `DEVICES` in [`crates/conformance/src/lib.rs`](../../crates/conformance/src/lib.rs): id, simulator
  device type name, and the first iOS major whose simulator has it.
- The device lists of the `set_environment` schema
  ([`crates/protocol/src/tools.rs`](../../crates/protocol/src/tools.rs)) and of `swiftpeek --help`
  ([`crates/swiftpeek/src/main.rs`](../../crates/swiftpeek/src/main.rs)).
- A section with the values, confidence and sources in [`docs/devices.md`](../devices.md).

Then `cargo xtask docs` updates the generated pages. The window's device menu and `capabilities` read
the profiles: nothing to do there.

## 4. Test
```text
cargo test -p swiftpeek-devices -p swiftpeek-conformance -p xtask
cargo run -p swiftpeek -- render fixtures/layout/L12_SafeArea.swift --device <id> -o portrait.png
cargo run -p swiftpeek -- render fixtures/layout/L12_SafeArea.swift --device <id> --landscape -o landscape.png
```
The tests check that pixels = points × scale, that the cutout and the home indicator are centred and
inside the safe areas, that the landscape profile turns the portrait one, and that the id is declared
in every place above. Look at the two pictures: nothing may touch the cutout or the rounded corners.

## 5. Record it against iOS (maintainers)
The [conformance harness](../../conformance/README.md) measures the real safe areas, bars and corner
radius in the iOS Simulator, on macOS:
```text
gh workflow run conformance.yml -f ios=26 -f devices=<id>
```
Replace estimated values with the recorded ones, and commit the JSON (never the pictures) to
`fixtures/conformance/`. A pull request does not need this step: say in it which values are
estimated.
