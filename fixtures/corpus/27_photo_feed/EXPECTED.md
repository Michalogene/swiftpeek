# Corpus 27 — Photo feed

## Look
- Inline title "Feed"; a scrolling column of posts: an avatar circle tinted by the post's hue
  with the author's initial, author name (semibold) and "@handle" (caption, secondary), an
  `ellipsis`; a full-width 4:3 gradient "photo" with a `photo` symbol at its bottom-right;
  a row of heart, bubble, paperplane and (right) bookmark symbols; "128 likes" (bold); the
  author in bold followed by the caption, at most two lines.

## Behaviour
- The heart toggles red `heart.fill` and adds / removes one like; the bookmark toggles
  `bookmark.fill`. State lives in the parent through `@Binding`.

## APIs
`@Binding` child views fed by `ForEach($posts)`, `Color(hue:saturation:brightness:)`,
`overlay { }` and `overlay(alignment:) { }`, `String(prefix(1))`, `aspectRatio(_:contentMode:)`,
`LazyVStack`, `Text + Text` with `bold()`, `lineLimit`, `.buttonStyle(.plain)` on a container,
`navigationBarTitleDisplayMode(.inline)`.
