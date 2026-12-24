Every value the app lets the person change: how it looks, a row for each,
how it hears and speaks, then the themes they make, then every colour and size it is drawn with.
What is changed here is the person's own, kept in the preferences on top
of the picked theme, which sits on top of what is built in. The page shown is set by the list of
pages; the app opens on the dashboard at every start. The right column shows what the app shows
now, the way to the chat's model, the way to the keys in force (the keys page), the way to all the app is
made of (Every part), and the way to everything it keeps (the state page). Where the agents work and when they ask is
on the page Permissions, with all else the person allows.

## content
- page-title
- label: {settings.kept-at-once}
- label.heading: {settings.look}
- card
  - setting: {settings.theme}
    - about: {settings.about-theme}
    - change: preferences.theme
  - separator
  - setting: {settings.variation}
    - about: {settings.about-variation}
    - change: preferences.variation
  - separator
  - setting: {settings.font}
    - about: {settings.about-font}
    - change: preferences.font
  - separator
  - setting: {settings.language}
    - about: {settings.about-language}
    - change: preferences.language
- label.heading: {settings.wallpaper}
- card
  - wallpaper
- label.heading: {settings.company}
- card
  - setting: {settings.pet}
    - about: {settings.about-pet}
    - change: preferences.pet
  - separator
  - setting: {settings.reactions}
    - about: {settings.about-reactions}
    - change: preferences.reactions
  - separator
  - setting: {settings.low-power}
    - about: {settings.about-low-power}
    - change: preferences.saving
- label.heading: {settings.senses}
- card
  - models
- label.heading: {settings.voice}
- card
  - setting: {settings.spoken-language}
    - about: {settings.about-spoken-language}
    - change: voice.language
  - separator
  - setting: {settings.wake-word}
    - about: {settings.about-wake-word}
    - change: voice.wake-word
  - separator
  - setting: {settings.silence}
    - about: {settings.about-silence}
    - change: voice.silence
  - separator
  - setting: {settings.mending}
    - about: {settings.about-mending}
    - change: voice.mending
- label.heading: {settings.own-themes}
- card: {settings.new-theme}
  - form: themes
    - field: {settings.name}
    - button: {settings.make}
- card: {settings.values}
  - label: {settings.about-values}
  - token-row: tokens

## right
- app-card: app
- card: {settings.chats-model}
  - label: {settings.about-chats-model}
  - button.quiet: {settings.open-chat}
    - call: set-preferences
      - page: chat
- card: {settings.permissions}
  - label: {settings.about-permissions}
  - button.quiet: {settings.open-permissions}
    - call: set-preferences
      - page: settings/permissions
- card: {settings.models}
  - label: {settings.about-models}
  - button.quiet: {settings.open-models}
    - call: set-preferences
      - page: settings/models
- card: {settings.pairing}
  - label: {settings.about-pairing}
  - button.quiet: {settings.open-pairing}
    - call: set-preferences
      - page: settings/pairing
- card: {settings.keys}
  - label: {settings.about-keys}
  - button.quiet: {settings.open-keys}
    - call: set-preferences
      - page: settings/keys
- card: {settings.every-part}
  - label: {settings.about-every-part}
  - button.quiet: {settings.open-every-part}
    - call: set-preferences
      - page: settings/every-part
- card: {settings.state}
  - label: {settings.about-state}
  - button.quiet: {settings.open-state}
    - call: set-preferences
      - page: settings/state
