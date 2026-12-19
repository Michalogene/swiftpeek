# Conformance references

Frames recorded by the iOS Simulator harness (`conformance/`, ADR-0016), one file per device
(format `swiftpeek-conformance/1`): `iphone-16-pro.json`, `iphone-16e.json`, `iphone-se-3.json`
(iOS 18.6, Xcode 16.4, CI run 50475789815, Stage 16: landscape, Dynamic Type, right to left, chrome
views and the control gallery) and `iphone-17-pro.json`, `iphone-17-pro-max.json`, `iphone-air.json` (iOS 26.2,
Xcode 26.3, CI run 49892977594, Stage 13d: the Liquid Glass chrome, compared under the
`IOS26` theme). Each device keeps the iOS version it ships with. Download them from
the `conformance` artifact of the macOS workflow (or run `cargo xtask conformance run` on a
Mac) and commit them here. The test `recorded_reference_reports` of `swiftpeek-conformance`
keeps each one's drift report as a reviewed snapshot. The known differences that are not fixed are
listed with their reason in `accepted.txt`.

Only numbers recorded by the harness belong here — never Apple images, fonts or device files.
The SF Symbol table of `iphone-16-pro.json` also feeds `crates/symbols/data/metrics.txt`: run
`cargo xtask symbols` after committing a new reference (ADR-0019).
