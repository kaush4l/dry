Every value the app lets the person change: how it looks, a row for each,
then the themes they make, then every colour and size it is drawn with.
What is changed here is the person's own, kept in the preferences on top
of the picked theme, which sits on top of what is built in. The page shown is set by the list of
pages; the app opens on the dashboard at every start. The right column shows what the app shows
now, the way to the chat's model, the way to the keys in force (the keys page), and the way to
everything it keeps (the state page): those pages change nothing, so they
are not cards here.

## content
- page-title
- label: A change shows at once, and is kept
- label.heading: Look
- card
  - setting: Theme
    - about: Its colours, sizes and picture
    - change: preferences.theme
  - separator
  - setting: Variation
    - about: Light, dark, or one of the theme's own
    - change: preferences.variation
  - separator
  - setting: Font
    - about: One installed here, or Amarante; Enter sets it
    - change: preferences.font
  - separator
  - setting: Language
    - about: The chat's words; the pages' own are in English
    - change: preferences.language
- label.heading: Wallpaper
- card
  - wallpaper
- label.heading: Company
- card
  - setting: Pet
    - about: The cat walks behind the page; the journey has its own lane
    - change: preferences.pet
  - separator
  - setting: Reactions
    - about: To all that happens in the app, to few things (the agent waits, answered or failed), or to none
    - change: preferences.reactions
- label.heading: Themes of your own
- card: A new theme
  - form: themes
    - button: Make
- card: Values
  - label: Each is the theme's until you change it; yours stays on top of any theme. Empty a box to give it back.
  - token-row: tokens

## right
- app-card: app
- card: The chat's model
  - label: Which model the agents think with, at which server and with which key. It is under Model and server, on the chat's page
  - button.quiet: Open the chat
    - call: set-preferences
      - page: chat
- card: Models
  - label: The models an instance may ask, by address or by command
  - button.quiet: Open the models
    - call: set-preferences
      - page: settings/models
- card: Pairing
  - label: Use this app from a phone, or another computer from here
  - button.quiet: Open pairing
    - call: set-preferences
      - page: settings/pairing
- card: Keys
  - label: Which keys do what, and which file says so
  - button.quiet: Open the keys
    - call: set-preferences
      - page: settings/keys
- card: State
  - label: Every document and file the app keeps, by name
  - button.quiet: Open the state
    - call: set-preferences
      - page: settings/state
