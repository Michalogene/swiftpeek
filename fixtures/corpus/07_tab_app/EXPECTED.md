# Corpus 07 — Tab app (iOS 18 `Tab` API)

## Look
- Bottom tab bar with four items: Home (`house`, selected, tint color), Search, Inbox (`tray`,
  red badge "3"), Profile; unselected items in gray.
- Home tab: large title "Home" and a plain-inset list "Story 1" … "Story 20" scrolling under the
  navigation bar and above the tab bar.

## Behaviour
- Tapping a tab switches content; each tab keeps its own navigation state.
- Inbox: "3 unread messages" + "Mark all as read" → "0 unread messages", the badge disappears
  (`badge(0)` hides it) and the button is disabled.

## APIs
`TabView(selection:)`, `Tab(_:systemImage:value:content:)`, `.badge(Int)`, `List(range,
id: \.self)`, nested `NavigationStack` per tab, closed range literals.
