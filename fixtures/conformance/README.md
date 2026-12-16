# Conformance references

Frames recorded by the iOS Simulator harness (`conformance/`, ADR-0016), one file per device:
`iphone-16-pro.json`, `iphone-16e.json`, `iphone-se-3.json` (format `swiftpeek-conformance/1`; iOS 18.6,
recorded in Stage 13b with landscape, Dynamic Type, chrome views and the control gallery). Download them from
the `conformance` artifact of the macOS workflow (or run `cargo xtask conformance run` on a
Mac) and commit them here. The test `recorded_reference_reports` of `swiftpeek-conformance`
keeps each one's drift report as a reviewed snapshot.

Only numbers recorded by the harness belong here — never Apple images, fonts or device files.
The SF Symbol table of `iphone-16-pro.json` also feeds `crates/symbols/data/metrics.txt`: run
`cargo xtask symbols` after committing a new reference (ADR-0019).
