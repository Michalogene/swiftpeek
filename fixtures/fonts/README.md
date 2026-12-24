# Fonts of the tests

Tests and golden images never read the fonts of the system (ADR-0036). These small fonts stand in for the
ones of Windows: colored shapes for a few emoji and their sequences, and one frame per language, with a
line (Japanese), a cross (simplified Chinese), two lines (traditional Chinese) or a disc (Korean) in it, so that
a picture shows which font drew a character.

They are drawn by [`make-test-fonts.py`](make-test-fonts.py) (fontTools) for SwiftPeek, contain nobody else's
design, and are under the [SIL Open Font License 1.1](https://openfontlicense.org). They are not in `swiftpeek.exe`.
